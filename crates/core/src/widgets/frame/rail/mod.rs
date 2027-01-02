//! Rail (sokkel-design `parts/rail`): the places of the app, at the start edge of the window. It is wide, or has only
//! icons, or is a strip of icons above short labels.

mod rows;
mod strip;
mod tabs;

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Entity, Hsla, Pixels, Point, Role, SharedString, Window, div, point,
    prelude::*, px, transparent_black,
};

use super::{
    GroupLabel, ResizeEdge, drags_window, held_size, pressable,
    sidebar_button::{SIDEBAR, sidebar_button},
};
use crate::{
    DragData, Icon, MenuItem, Moved, PaintExt, Side, TextExt, TextRole, Tokens, col, eased, focus_outline, icons, ring,
    row, scroll_area, tokens, tracked,
    widgets::{button::Click, dialog::Act, values::Change},
    word,
};

pub(super) use rows::Rows;
pub(super) use tabs::place_tabs;

/// Where an entry leads, or what it presses.
#[derive(Clone)]
enum Go {
    Place(Click),
    Press(Click),
}

/// How a count looks over an icon, in a collapsed rail and a strip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CountTone {
    /// Gray, for a total and for things that wait.
    #[default]
    Quiet,
    /// In the critical color, for something wrong that a person must look at, such as open alerts.
    Critical,
}

/// One line of the rail: a place, a button, or a parent that folds its own entries.
#[derive(Clone)]
pub struct RailEntry {
    pub(crate) id: SharedString,
    pub(crate) label: SharedString,
    pub(crate) description: Option<SharedString>,
    pub(crate) icon: Option<Icon>,
    open_icon: Option<Icon>,
    dot: Option<Hsla>,
    count: usize,
    count_tone: CountTone,
    value: Option<SharedString>,
    unread: bool,
    active: bool,
    go: Option<Go>,
    pub(crate) keywords: Vec<SharedString>,
    pub(crate) entries: Vec<RailEntry>,
    drop: Option<Takes>,
    tour: Option<SharedString>,
}

/// Which things an entry takes, and what it does with one let go on it.
#[derive(Clone)]
struct Takes {
    accepts: Rc<dyn Fn(&DragData) -> bool>,
    act: rows::Dropped,
}

impl RailEntry {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            icon: None,
            open_icon: None,
            dot: None,
            count: 0,
            count_tone: CountTone::default(),
            value: None,
            unread: false,
            active: false,
            go: None,
            keywords: Vec::new(),
            entries: Vec::new(),
            drop: None,
            tour: None,
        }
    }

    /// Makes the entry a place that the user can go to.
    pub fn on_go(mut self, go: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.go = Some(Go::Place(Rc::new(go)));
        self
    }

    /// Makes the entry a button that stays on this page, such as one that shows a column. It is on while it is active.
    pub fn on_press(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.go = Some(Go::Press(Rc::new(press)));
        self
    }

    /// What the entry leads to, on a muted line below the label.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The icon of a parent while it is open, such as an open folder, in place of its chevron.
    pub fn open_icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.open_icon = icon.into();
        self
    }

    /// A color for the mark of the entry, in place of an icon.
    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot = Some(color);
        self
    }

    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// How the count looks over the icon. The default is gray.
    pub fn count_tone(mut self, tone: CountTone) -> Self {
        self.count_tone = tone;
        self
    }

    /// A short reading of the place at the end of its row, such as 75%. The app writes it as text. An entry that has a
    /// count shows the count. A collapsed rail and a strip leave the value out.
    pub fn value(mut self, text: impl Into<SharedString>) -> Self {
        self.value = Some(text.into());
        self
    }

    /// Marks that there is something new, without a count.
    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }

    /// The entry is the current place, or a button that is on.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// More words for the search in the command palette.
    pub fn keywords<S: Into<SharedString>>(mut self, words: impl IntoIterator<Item = S>) -> Self {
        self.keywords = words.into_iter().map(Into::into).collect();
        self
    }

    /// The name that a step of a [`crate::Tour`] uses to point at the entry, as with [`crate::tour_target`].
    pub fn tour_target(mut self, name: impl Into<SharedString>) -> Self {
        self.tour = Some(name.into());
        self
    }

    /// The entry's own entries, folded below it.
    pub fn entries(mut self, entries: impl IntoIterator<Item = RailEntry>) -> Self {
        self.entries = entries.into_iter().collect();
        self
    }

    /// Lets the entry be a drop place for things from the page that it `accepts`, such as a job for a project.
    pub fn on_drop(
        mut self,
        accepts: impl Fn(&DragData) -> bool + 'static,
        act: impl Fn(&DragData, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drop = Some(Takes {
            accepts: Rc::new(accepts),
            act: Rc::new(act),
        });
        self
    }

    pub fn id(&self) -> &SharedString {
        &self.id
    }

    fn presses(&self) -> bool {
        matches!(self.go, Some(Go::Press(_)))
    }

    fn holds_active(&self) -> bool {
        self.entries.iter().any(|entry| entry.active)
    }

    /// The place shown itself, and not a press that is on.
    fn is_place_shown(&self) -> bool {
        self.active && !self.presses()
    }

    /// The place shown, or a parent holding it.
    fn shown(&self) -> bool {
        self.active || self.holds_active()
    }

    pub(crate) fn click(&self) -> Option<Click> {
        match &self.go {
            Some(Go::Place(go) | Go::Press(go)) => Some(go.clone()),
            None => None,
        }
    }
}

type Moves = Change<Moved>;

#[derive(Clone)]
pub struct RailGroup {
    id: SharedString,
    pub(crate) title: Option<SharedString>,
    sentence: bool,
    pub(crate) entries: Vec<RailEntry>,
    moves: Option<Moves>,
}

impl RailGroup {
    /// Entries without a title, as at the top of the rail.
    pub fn new(id: impl Into<SharedString>, entries: impl IntoIterator<Item = RailEntry>) -> Self {
        Self {
            id: id.into(),
            title: None,
            sentence: false,
            entries: entries.into_iter().collect(),
            moves: None,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Shows the title as written, not in capitals, for the user's own things.
    pub fn sentence(mut self) -> Self {
        self.sentence = true;
        self
    }

    pub(super) fn id(&self) -> &SharedString {
        &self.id
    }

    /// Lets the user put the entries in order, with a drag or with Alt and an arrow.
    pub fn on_move(mut self, moves: impl Fn(&Moved, &mut Window, &mut App) + 'static) -> Self {
        self.moves = Some(Rc::new(moves));
        self
    }
}

/// The app's own content in the area of the places, such as a tree with its search.
pub struct RailBody {
    title: Option<SharedString>,
    search: Option<AnyElement>,
    content: AnyElement,
    above: bool,
}

impl RailBody {
    pub fn new(content: impl IntoElement) -> Self {
        Self {
            title: None,
            search: None,
            content: content.into_any_element(),
            above: false,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn search(mut self, search: impl IntoElement) -> Self {
        self.search = Some(search.into_any_element());
        self
    }

    /// The places stay visible above the content. Without it, a row leads back to them.
    pub fn under_places(mut self) -> Self {
        self.above = true;
        self
    }
}

/// The space for the foot: the full cell, or the width of an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailFoot {
    Full,
    /// Collapsed: a cell as narrow as the icons.
    Icon,
    /// In a strip, one of the elements in the stack at its bottom. `labels` is true if the places above it have their
    /// words below them.
    Strip {
        labels: bool,
    },
}

type Foot = Box<dyn FnOnce(RailFoot, &mut Window, &mut App) -> AnyElement>;

/// What the rail keeps itself.
struct RailState {
    collapsed: bool,
    /// The reader has widened a rail the shell narrows.
    widened: bool,
    was_narrowed: bool,
    was_collapsed: bool,
    had_body: bool,
    /// The places stand in a body's room.
    places: bool,
    unfolded: Vec<SharedString>,
    reached: Vec<SharedString>,
    /// The entry under the pointer.
    over: Option<ElementId>,
    /// The entry the keyboard last brought into view.
    revealed: Option<ElementId>,
    /// The place shown, by its group, its parent and itself.
    place: Option<[SharedString; 3]>,
    seek: Seek,
}

/// What of the place shown is still to come into view.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seek {
    /// Its row, or the row of its folded parent.
    Place,
    /// Its row, if the app unfolds the parent for it.
    Unfolding,
    Done,
}

/// The unfolded parents once the shown place has moved: each reached now and not before is added.
fn unfold_reached(unfolded: &mut Vec<SharedString>, before: &[SharedString], now: &[SharedString]) -> bool {
    let added: Vec<_> = now
        .iter()
        .filter(|id| !before.contains(id) && !unfolded.contains(id))
        .cloned()
        .collect();
    unfolded.extend(added.iter().cloned());
    !added.is_empty()
}

#[derive(IntoElement)]
pub struct Rail {
    id: ElementId,
    mark: Option<AnyElement>,
    name: SharedString,
    home: Option<Click>,
    pub(crate) groups: Vec<RailGroup>,
    strip: Option<bool>,
    collapsed: Option<bool>,
    default_collapsed: bool,
    collapse: Option<Change<bool>>,
    foot: Option<Foot>,
    size: Option<Pixels>,
    sized: Option<Change<Pixels>>,
    default_size: Option<Pixels>,
    limits: (Pixels, Pixels),
    resizable: bool,
    unfolded: Option<Vec<SharedString>>,
    default_unfolded: Vec<SharedString>,
    unfold: Option<Change<[SharedString]>>,
    flyout: Option<SharedString>,
    body: Option<RailBody>,
    places: Option<bool>,
    shows: Option<Change<bool>>,
    wash: bool,
    ribbon: bool,
    actions: Option<Rc<dyn Fn(&RailEntry) -> Vec<MenuItem>>>,
    /// The shell narrows it to its icons whatever the app holds.
    pub(super) narrowed: bool,
    /// The shell's drawer: how to close it.
    pub(super) drawer: Option<Act>,
    /// The foot cell stands in the shell's foot row.
    pub(super) docked: bool,
    /// The window's own buttons stand over the head.
    pub(super) lights: bool,
    /// The window has its buttons over the rail when it is not in full screen.
    pub(super) windowed: bool,
    /// The bar that is beside the head, where there is one: its ground and its rule.
    pub(super) beside: Option<(Hsla, Hsla)>,
}

impl Rail {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        groups: impl IntoIterator<Item = RailGroup>,
    ) -> Self {
        Self {
            id: id.into(),
            mark: None,
            name: name.into(),
            home: None,
            groups: groups.into_iter().collect(),
            strip: None,
            collapsed: None,
            default_collapsed: false,
            collapse: None,
            foot: None,
            size: None,
            sized: None,
            default_size: None,
            limits: (px(200.0), px(360.0)),
            resizable: true,
            unfolded: None,
            default_unfolded: Vec::new(),
            unfold: None,
            flyout: None,
            body: None,
            places: None,
            shows: None,
            wash: false,
            ribbon: false,
            actions: None,
            narrowed: false,
            drawer: None,
            docked: false,
            lights: false,
            windowed: false,
            beside: None,
        }
    }

    /// The mark of the app or the workspace, on the tile of a strip. A wide rail does not show it: its head has the
    /// sidebar button and the name.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    /// The action of a press on the name, or on the tile of a strip.
    pub fn on_home(mut self, home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.home = Some(Rc::new(home));
        self
    }

    /// A narrow column of icons above short labels. The user cannot collapse or resize it.
    pub fn strip(mut self) -> Self {
        self.strip = Some(true);
        self
    }

    /// A strip with only icons, for a place beside a sidebar of the app's own.
    pub fn icon_strip(mut self) -> Self {
        self.strip = Some(false);
        self
    }

    /// Whether the rail shows only its icons, each with its name in a tooltip, when the app controls this. Without it,
    /// the rail controls this itself.
    pub fn collapsed(mut self, collapsed: impl Into<Option<bool>>) -> Self {
        self.collapsed = collapsed.into();
        self
    }

    pub fn default_collapsed(mut self, collapsed: bool) -> Self {
        self.default_collapsed = collapsed;
        self
    }

    /// Adds the sidebar button, which collapses and expands the rail. It is first in the head, at the same place in both
    /// states, and Mod+B presses it. A shortcut of the app for these keys replaces that. Give this to every rail that
    /// is not a strip, so that a person finds the button at the same place in each app.
    pub fn on_collapsed_change(mut self, collapse: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.collapse = Some(Rc::new(collapse));
        self
    }

    /// The content at the bottom, such as the account. The function gets the space for it.
    pub fn foot<E: IntoElement>(mut self, foot: impl FnOnce(RailFoot, &mut Window, &mut App) -> E + 'static) -> Self {
        self.foot = Some(Box::new(|room, window, cx| foot(room, window, cx).into_any_element()));
        self
    }

    /// The width, when the app controls it. Without it, the rail controls its width itself.
    pub fn size(mut self, size: impl Into<Option<Pixels>>) -> Self {
        self.size = size.into();
        self
    }

    pub fn on_size(mut self, sized: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.sized = Some(Rc::new(sized));
        self
    }

    /// Its width at the start. Without it, that is 240, or 264 in a window whose buttons stand over the rail.
    pub fn default_size(mut self, size: impl Into<Pixels>) -> Self {
        self.default_size = Some(size.into());
        self
    }

    pub fn limits(mut self, least: impl Into<Pixels>, most: impl Into<Pixels>) -> Self {
        self.limits = (least.into(), most.into());
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// The ids of the open parents, when the app controls them. Without it, the rail controls them itself.
    pub fn unfolded(mut self, ids: impl IntoIterator<Item = SharedString>) -> Self {
        self.unfolded = Some(ids.into_iter().collect());
        self
    }

    pub fn default_unfolded<S: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = S>) -> Self {
        self.default_unfolded = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn on_unfolded_change(mut self, unfold: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.unfold = Some(Rc::new(unfold));
        self
    }

    /// The collapsed parent whose flyout is open at the start.
    pub fn default_flyout(mut self, id: impl Into<SharedString>) -> Self {
        self.flyout = Some(id.into());
        self
    }

    pub fn body(mut self, body: RailBody) -> Self {
        self.body = Some(body);
        self
    }

    /// Whether the places show in the area of the body, when the app controls this. Without it, the row that leads back
    /// to the places shows them until the user goes to one.
    pub fn places_shown(mut self, shown: impl Into<Option<bool>>) -> Self {
        self.places = shown.into();
        self
    }

    pub fn on_places_shown_change(mut self, shows: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.shows = Some(Rc::new(shows));
        self
    }

    /// Marks the current place with only its light tint, without a bar.
    pub fn wash(mut self) -> Self {
        self.wash = true;
        self
    }

    /// Makes the rail the ribbon of an editor. The buttons show the selection, and no place has a mark.
    pub fn ribbon(mut self) -> Self {
        self.ribbon = true;
        self
    }

    /// The menu of an entry, from its more button and a right-click.
    pub fn actions(mut self, actions: impl Fn(&RailEntry) -> Vec<MenuItem> + 'static) -> Self {
        self.actions = Some(Rc::new(actions));
        self
    }

    fn place_shown(&self) -> Option<[SharedString; 3]> {
        let mut rows = self.groups.iter().flat_map(|group| {
            group.entries.iter().flat_map(move |entry| {
                let under = entry.entries.iter().map(move |child| (group, Some(entry), child));
                under.chain([(group, None, entry)])
            })
        });
        let (group, parent, entry) = rows.find(|(_, _, entry)| entry.is_place_shown())?;
        let parent = parent.map(|parent| parent.id.clone()).unwrap_or_default();
        Some([group.id.clone(), parent, entry.id.clone()])
    }

    fn state(&self, window: &mut Window, cx: &mut App) -> Entity<RailState> {
        let reached: Vec<_> = self
            .groups
            .iter()
            .flat_map(|group| &group.entries)
            .filter(|entry| !entry.entries.is_empty() && entry.shown())
            .map(|entry| entry.id.clone())
            .collect();
        let state = window.use_keyed_state((self.id.clone(), "rail"), cx, |_, _| RailState {
            collapsed: self.default_collapsed,
            widened: false,
            was_narrowed: false,
            was_collapsed: false,
            had_body: false,
            places: false,
            unfolded: self.default_unfolded.clone(),
            reached: Vec::new(),
            over: None,
            revealed: None,
            place: None,
            seek: Seek::Done,
        });
        let told = state.update(cx, |state, _| {
            if state.was_narrowed != self.narrowed {
                state.was_narrowed = self.narrowed;
                state.widened = false;
            }
            if self.body.is_some() && !state.had_body {
                state.places = false;
            }
            state.had_body = self.body.is_some();
            let place = self.place_shown();
            if state.place != place {
                state.seek = if place.is_some() { Seek::Place } else { Seek::Done };
                state.place = place;
            }
            if state.reached == reached {
                return None;
            }
            let before = std::mem::replace(&mut state.reached, reached);
            if let Some(held) = &self.unfolded {
                state.unfolded = held.clone();
            }
            unfold_reached(&mut state.unfolded, &before, &state.reached).then(|| state.unfolded.clone())
        });
        if let (Some(told), Some(unfold)) = (told, self.unfold.clone()) {
            window.defer(cx, move |window, cx| unfold(&told, window, cx));
        }
        let narrow = self.narrow(&state, cx);
        state.update(cx, |state, _| {
            if narrow && !state.was_collapsed {
                state.places = false;
            }
            state.was_collapsed = narrow;
        });
        state
    }

    /// Whether it draws its icons alone.
    fn narrow(&self, state: &Entity<RailState>, cx: &App) -> bool {
        if self.strip.is_some() || self.drawer.is_some() {
            return false;
        }
        if self.narrowed {
            !state.read(cx).widened
        } else {
            self.collapsed.unwrap_or(state.read(cx).collapsed)
        }
    }

    /// How wide it stands now, easing as it collapses. Asked once a frame, by whoever lays it out.
    pub(super) fn width(&self, window: &mut Window, cx: &mut App) -> Pixels {
        match self.strip {
            Some(true) => return px(72.0),
            Some(false) => return ICONS,
            None => {}
        }
        let state = self.state(window, cx);
        let share = eased(
            ElementId::from((self.id.clone(), "width")),
            if self.narrow(&state, cx) { 0.0 } else { 1.0 },
            window,
            cx,
        );
        let folded = self.folded();
        folded + (self.held(window, cx).0 - folded) * share
    }

    /// It has the sidebar button.
    fn folds(&self) -> bool {
        (self.collapse.is_some() || self.narrowed) && self.strip.is_none() && self.drawer.is_none()
    }

    /// It folds under the window's buttons, and its icons are centered under them in both states.
    fn under_buttons(&self) -> bool {
        self.lights && self.folds()
    }

    /// Where the sidebar button is from the corner of the rail, folded or not.
    fn button_at(&self, t: &Tokens) -> Point<Pixels> {
        let head = t.length("spacing-shell-top");
        if !self.lights {
            point(px(12.0), (head - SIDEBAR) / 2.0)
        } else if self.beside.is_some() {
            point(t.length("spacing-traffic-lights"), (head - SIDEBAR) / 2.0)
        } else {
            point(px(12.0) + UNDER, head + (UNDER_HEAD - SIDEBAR) / 2.0)
        }
    }

    /// How much of the bar beside it the sidebar button takes, with the space after it, when the rail is `width` wide.
    /// The bar leaves that part out, and the rail draws it below its button. Thus the button is one element in both
    /// states and the first stop of Tab.
    pub(super) fn reach(&self, width: Pixels, t: &Tokens) -> Pixels {
        if !self.under_buttons() || self.beside.is_none() {
            return px(0.0);
        }
        (self.button_at(t).x + SIDEBAR + AFTER - width).max(px(0.0))
    }

    /// How wide it is folded: its icons, or the window's buttons over them.
    fn folded(&self) -> Pixels {
        if self.under_buttons() {
            ICONS + UNDER * 2.0
        } else {
            ICONS
        }
    }

    /// Its size before a person changes it. The window's buttons and the sidebar button come before the name.
    fn rest(&self) -> Pixels {
        self.default_size
            .unwrap_or(px(if self.windowed { 264.0 } else { 240.0 }))
    }

    /// Its size unfolded, and what sets it.
    fn held(&self, window: &mut Window, cx: &mut App) -> (Pixels, Change<Pixels>) {
        let id = self.id.clone();
        held_size(id, self.size, self.rest(), self.limits, self.sized.clone(), window, cx)
    }

    /// Keeps what it holds while the shell does not draw it.
    pub(super) fn keep(&self, window: &mut Window, cx: &mut App) {
        self.state(window, cx);
        self.held(window, cx);
    }

    /// The foot cell for the shell's foot row, on the foot's ground.
    pub(super) fn take_foot(&mut self, width: Pixels, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        if self.strip.is_some() {
            return None;
        }
        let state = self.state(window, cx);
        let narrow = self.narrow(&state, cx);
        let t = tokens(window, cx);
        let paint = t.paint("rail.base.docked.footCell");
        let narrow = narrow && width <= self.folded();
        let start = if self.under_buttons() { UNDER } else { px(0.0) };
        let inside = if narrow { ICONS } else { self.held(window, cx).0 - start } - px(1.0);
        let foot = (self.foot.take()?)(if narrow { RailFoot::Icon } else { RailFoot::Full }, window, cx);
        Some(
            div()
                .flex()
                .items_stretch()
                .flex_none()
                .w(width)
                .h(t.length("spacing-shell-foot"))
                .border_t_1()
                .border_r_1()
                .overflow_hidden()
                .paint(paint)
                .border_color(t.color("border-strong"))
                .text_role(&t, TextRole::Body)
                .child(div().flex().flex_none().items_stretch().ml(start).w(inside).child(foot))
                .into_any_element(),
        )
    }
}

/// A collapsed rail's width: its icons' column and its edge.
pub(super) const ICONS: Pixels = px(57.0);

/// How far in it holds things under the window's buttons, so its icons stand centered under them.
const UNDER: Pixels = px(12.0);

/// The row of the sidebar button and the name below the window's buttons, where no bar is beside the head.
const UNDER_HEAD: Pixels = px(40.0);

/// The space between the sidebar button and what follows it.
const AFTER: Pixels = px(8.0);

impl RenderOnce for Rail {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let width = self.width(window, cx);
        self.standing(width, window, cx)
    }
}

impl Rail {
    /// Drawn `width` wide, which the shell has asked for already.
    pub(super) fn standing(self, width: Pixels, window: &mut Window, cx: &mut App) -> AnyElement {
        let state = self.state(window, cx);
        let size = self.held(window, cx);
        window.with_id(self.id.clone(), |window| self.draw(state, size, width, window, cx))
    }

    fn draw(
        mut self,
        state: Entity<RailState>,
        (size, set): (Pixels, Change<Pixels>),
        width: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = tokens(window, cx);
        let rows = Rows::new(&self, state.clone(), &t, window, cx);
        if self.strip.is_some() {
            return self.draw_strip(rows, width, window, cx).into_any_element();
        }
        let narrow = self.narrow(&state, cx) && width <= self.folded();
        let start = if self.under_buttons() { UNDER } else { px(0.0) };
        // its edge moves over what it holds, which stands still at the width it settles at
        let inside = if narrow { self.folded() } else { size } - px(if self.drawer.is_none() { 1.0 } else { 0.0 });
        let folding = !narrow && width != size;
        // the body, or the places' icons or rows, or the places over the body
        let body = self.body.take().filter(|_| !narrow);
        let above = body.as_ref().is_some_and(|b| b.above);
        let body = body.filter(|_| above || !self.places.unwrap_or(state.read(cx).places));
        let has_places = body.is_none() || above;
        let foot = self.foot.take().filter(|_| !self.docked).map(|foot| {
            let foot = foot(if narrow { RailFoot::Icon } else { RailFoot::Full }, window, cx);
            div()
                .flex()
                .items_stretch()
                .flex_none()
                .h(t.length("spacing-shell-foot"))
                .border_t_1()
                .border_color(t.color("border-strong"))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_stretch()
                        .mx(if narrow { start } else { px(0.0) })
                        .ml(start)
                        .child(foot),
                )
        });
        let collapsible = self.folds();
        let changes = self.resizable && (self.size.is_none() || self.sized.is_some());
        let edge = (changes && self.drawer.is_none() && (!narrow || collapsible)).then(|| {
            let name = word(cx, if narrow { "rail.expand" } else { "rail.resize" });
            let edge = ResizeEdge::new((self.id.clone(), "edge"), name, size)
                .side(Side::Right)
                .limits(self.limits.0, self.limits.1)
                .reset(self.rest())
                .on_change(move |size, window, cx| set(size, window, cx));
            if narrow {
                let widen = self.collapse_to(&state, false);
                edge.collapsed(true)
                    .on_collapsed_change(move |_, window, cx| widen(window, cx))
            } else {
                edge
            }
        });
        let tall = t.length("spacing-shell-top");
        let reach = self.reach(width, &t);
        let bar = self.lights.then(|| {
            let bar = div().absolute().top_0().left_0().h(tall).w(width + reach);
            let ground = self.beside.filter(|_| reach > px(0.0)).map(|(ground, rule)| {
                let piece = div().absolute().top_0().bottom_0().left(width).w(reach);
                piece.bg(ground).border_b_1().border_color(rule)
            });
            drags_window(bar, window, cx).children(ground)
        });
        let button = self.folds().then(|| {
            // while it still folds, a press turns it back
            let folds = self.narrow(&state, cx);
            let name = word(cx, if folds { "rail.expand" } else { "rail.collapse" });
            let at = self.button_at(&t);
            let button = sidebar_button(!folds, name, self.collapse_to(&state, !folds), window, cx);
            div().absolute().left(at.x).top(at.y).child(button)
        });
        // beside a narrow rail the button is over the edge, which then starts below it
        let edge = edge.map(|edge| {
            let from = if reach > px(0.0) { tall } else { px(0.0) };
            div().absolute().top(from).left_0().right_0().bottom_0().child(edge)
        });
        let head = self.head(narrow, &t, window, cx);
        let body = body.map(|body| self.body_view(body, &rows, window, cx));
        let places = has_places.then(|| {
            let list: Vec<AnyElement> = std::mem::take(&mut self.groups)
                .into_iter()
                .enumerate()
                .map(|(i, group)| rows.group(i, group, &self.name, narrow, window, cx))
                .collect();
            if narrow {
                // as wide folded as without the buttons, so centered under them
                strip::fading("places", list, window, cx).mx(start)
            } else {
                scroll_area("places", window, cx, |area| {
                    area.pb(px(if above { 4.0 } else { 12.0 })).children(list)
                })
                .map(|l| {
                    if above {
                        l.flex_none().max_h(gpui::relative(0.5))
                    } else {
                        l.flex_1()
                    }
                })
                .ml(start)
            }
        });
        let frame = t.paint("rail.base.rest.frame");
        col()
            .id(self.id.clone())
            .role(Role::Complementary)
            .aria_label(self.name.clone())
            .relative()
            .flex_none()
            .h_full()
            .w(width)
            .when(self.drawer.is_none(), |r| r.border_r_1())
            .paint(frame)
            .when(
                self.lights && self.drawer.is_none() && width < t.length("spacing-traffic-lights"),
                |r| r.border_color(transparent_black()).child(edge_under_buttons(&t)),
            )
            .text_role(&t, TextRole::Body)
            .children(bar)
            .children(button)
            .child(
                div().size_full().when(folding, |c| c.overflow_hidden()).child(
                    col()
                        .h_full()
                        .w(inside)
                        .child(head)
                        .children(places)
                        .children(body)
                        .children(foot),
                ),
            )
            .children(edge)
            .into_any_element()
    }

    fn collapse_to(&self, state: &Entity<RailState>, narrow: bool) -> Act {
        let (state, collapse, asked) = (state.clone(), self.collapse.clone(), self.narrowed);
        let held = self.collapsed.is_some();
        Rc::new(move |window, cx| {
            if asked {
                state.update(cx, |state, cx| {
                    state.widened = !narrow;
                    cx.notify();
                });
                return;
            }
            if !held {
                state.update(cx, |state, cx| {
                    state.collapsed = narrow;
                    cx.notify();
                });
            }
            if let Some(collapse) = &collapse {
                collapse(&narrow, window, cx);
            }
        })
    }

    /// The name after the place of the sidebar button, or the name and the control that closes the drawer. The button
    /// itself is beside this, outside the box that clips.
    fn head(&mut self, narrow: bool, t: &Rc<Tokens>, window: &mut Window, cx: &mut App) -> AnyElement {
        let paint = |state: &str, piece: &str| t.paint(&format!("rail.base.{state}.{piece}"));
        let radius = t.length("radius-md");
        let lit = self.lights;
        let brand = (!narrow).then(|| {
            let title = self.title(t);
            match self.home.clone() {
                Some(home) => {
                    let (link, focus) = pressable("home", self.name.clone(), window, cx);
                    link.role(Role::Link)
                        .min_w_0()
                        .pr(px(6.0))
                        .rounded(radius)
                        .when(lit, |l| l.occlude())
                        .child(title)
                        .on_click(move |event, window, cx| home(event, window, cx))
                        .when(focus.visible, |l| l.child(ring(focus_outline(t), radius, px(0.0))))
                        .into_any_element()
                }
                None => title.into_any_element(),
            }
        });
        let end = self.drawer.clone().map(|close| {
            let (face, focus) = pressable("end", word(cx, "shell.close"), window, cx);
            face.flex()
                .items_center()
                .justify_center()
                .flex_none()
                .ml_auto()
                .when(lit, |b| b.occlude())
                .size(SIDEBAR)
                .rounded(radius)
                .paint(paint("rest", "collapse"))
                .hover(|b| b.paint(paint("hover", "collapse")))
                .child(icons::X.size(px(16.0)))
                .when(focus.visible, |b| b.child(ring(focus_outline(t), radius, px(0.0))))
                .on_click(move |_, window, cx| close(window, cx))
        });
        let start = if self.folds() {
            self.button_at(t).x + SIDEBAR + AFTER
        } else if lit {
            t.length("spacing-traffic-lights")
        } else {
            // level with the icons of the entries
            px(20.0)
        };
        let tall = t.length("spacing-shell-top");
        let line = |tall: Pixels| row().flex_none().h(tall).pl(start).pr(px(12.0)).gap(AFTER);
        if self.under_buttons() && self.beside.is_none() {
            let named = line(UNDER_HEAD).children(brand);
            return col().flex_none().pt(tall).child(named).into_any_element();
        }
        line(tall).children(brand).children(end).into_any_element()
    }

    fn title(&self, t: &Tokens) -> impl IntoElement + use<> {
        div()
            .min_w_0()
            .truncate()
            .text_role(t, TextRole::DetailTitle)
            .paint(t.paint("rail.base.rest.name"))
            .child(tracked(self.name.clone(), -0.025))
    }

    fn body_view(&self, body: RailBody, rows: &Rows, window: &mut Window, cx: &mut App) -> AnyElement {
        let back = (!body.above).then(|| {
            let show = rows.show_places();
            let words = word(cx, "rail.places");
            rows.bare("places-back", words.clone(), window, cx)
                .child(icons::CHEVRON_LEFT.size(px(16.0)))
                .child(div().min_w_0().truncate().child(words))
                .on_click(move |_, window, cx| show(&true, window, cx))
        });
        col()
            .min_h_0()
            .flex_1()
            .child(
                col()
                    .flex_none()
                    .px(px(8.0))
                    .pb(px(8.0))
                    .children(back)
                    .children(body.title.map(|title| {
                        div()
                            .px(px(8.0))
                            .pt(px(16.0))
                            .pb(px(6.0))
                            .child(GroupLabel::new(title).heading(2))
                    }))
                    .children(body.search.map(|search| div().pt(px(4.0)).child(search))),
            )
            .child(
                scroll_area("body", window, cx, |area| {
                    area.px(px(8.0)).pb(px(12.0)).child(body.content)
                })
                .flex_1(),
            )
            .into_any_element()
    }
}

/// A rail's edge from its head down: the window's buttons are wider than a narrow rail and stand
/// across the edge beside the head.
fn edge_under_buttons(t: &Tokens) -> Div {
    let edge = t.paint("rail.base.rest.frame").edge.unwrap_or_default();
    div()
        .absolute()
        .top(t.length("spacing-shell-top"))
        .bottom_0()
        .right(px(-1.0))
        .w(px(1.0))
        .bg(edge)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parent_the_shown_place_moves_into_unfolds_and_the_rest_stay() {
        let ids = |ids: &[&'static str]| ids.iter().map(|id| SharedString::from(*id)).collect::<Vec<_>>();
        let mut unfolded = ids(&["jobs"]);
        assert!(!unfold_reached(&mut unfolded, &ids(&["runs"]), &ids(&["runs"])));
        assert!(unfold_reached(&mut unfolded, &ids(&["runs"]), &ids(&["alerts"])));
        assert_eq!(unfolded, ids(&["jobs", "alerts"]));
        assert!(!unfold_reached(&mut unfolded, &[], &ids(&["jobs"])));
    }
}
