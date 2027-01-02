//! The entries of the rail: wide rows, a parent with its children, and icons with their flyouts.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, Entity, FocusHandle, KeyDownEvent, Pixels, Role, ScrollHandle,
    SharedString, Stateful, Window, div, prelude::*, px,
};

use super::{Act, CountTone, Go, Moves, Rail, RailEntry, RailGroup, RailState, Seek, Takes};
use crate::{
    Align, ControlSize, DragData, DragPreview, GroupLabel, Icon, IconButton, Menu, MenuItem, Moved, PaintExt, Place,
    Popover, Side, TextExt, TextRole, Tokens, Tooltip, Weight, col, context_menu, dot, drop_place, focus_outline,
    icons, phrase, popover_state, popup_surface, ring, row, scroll_state, tokens, tour_target,
    widgets::{dialog::first_stop, frame::pressable, values::Change},
    word,
};

/// How an entry is marked: the place shown, a press that is on, or a parent unfolded over the
/// place shown.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    Rest,
    Active,
    Pressed,
    Holding,
}

impl Look {
    pub fn key(self) -> &'static str {
        match self {
            Self::Rest => "rest",
            Self::Active => "active",
            Self::Pressed => "pressed",
            Self::Holding => "holding",
        }
    }
}

/// What every row reads.
#[derive(Clone)]
pub(in crate::widgets::frame) struct Rows {
    state: Entity<RailState>,
    /// The group and the parent it draws in, for the same id may stand in two of them.
    scope: SharedString,
    t: Rc<Tokens>,
    pub(super) wash: bool,
    pub(super) ribbon: bool,
    flyout: Option<SharedString>,
    held: bool,
    unfold: Option<Change<[SharedString]>>,
    unfolded: Vec<SharedString>,
    actions: Option<Rc<dyn Fn(&RailEntry) -> Vec<MenuItem>>>,
    /// After a place is gone to: the drawer closes and a page's body comes back.
    chosen: Vec<Act>,
    shows: Change<bool>,
    /// The scroll of the places.
    scroll: ScrollHandle,
}

/// Scrolls the places as little as possible to show what stands at `bounds`, clear of the fades.
fn bring(scroll: &ScrollHandle, bounds: Bounds<Pixels>, window: &mut Window) {
    let view = scroll.bounds();
    let clear = (view.size.height * 0.12).min(px(40.0));
    let up = (view.top() + clear - bounds.top()).max(px(0.0));
    let down = (bounds.bottom() + clear - view.bottom()).max(px(0.0));
    let at = scroll.offset();
    let to = (at.y + up - down).clamp(-scroll.max_offset().y, px(0.0));
    if to != at.y {
        scroll.set_offset(gpui::point(at.x, to));
        window.refresh();
    }
}

impl Rows {
    pub(super) fn new(
        rail: &Rail,
        state: Entity<RailState>,
        t: &Rc<Tokens>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let unfolded = rail.unfolded.clone().unwrap_or_else(|| state.read(cx).unfolded.clone());
        let shown = rail.places.unwrap_or(state.read(cx).places);
        let shows: Change<bool> = {
            let (state, held, shows) = (state.clone(), rail.places.is_some(), rail.shows.clone());
            Rc::new(move |to, window, cx| {
                if !held {
                    state.update(cx, |state, cx| {
                        state.places = *to;
                        cx.notify();
                    });
                }
                if let Some(shows) = &shows {
                    shows(to, window, cx);
                }
            })
        };
        let back = shown.then(|| -> Act {
            let shows = shows.clone();
            Rc::new(move |window, cx| shows(&false, window, cx))
        });
        Self {
            state,
            scope: SharedString::default(),
            t: t.clone(),
            wash: rail.wash,
            ribbon: rail.ribbon,
            flyout: rail.flyout.clone(),
            held: rail.unfolded.is_some(),
            unfold: rail.unfold.clone(),
            unfolded,
            actions: rail.actions.clone(),
            chosen: rail.drawer.clone().into_iter().chain(back).collect(),
            shows,
            scroll: scroll_state("places", window, cx),
        }
    }

    /// The rows of a group, or under a parent.
    pub(super) fn under(&self, id: &SharedString) -> Self {
        Self {
            scope: format!("{}/{id}", self.scope).into(),
            ..self.clone()
        }
    }

    /// What tells an entry from every other of the rail.
    pub(super) fn key(&self, entry: &RailEntry) -> ElementId {
        SharedString::from(format!("{}/{}", self.scope, entry.id)).into()
    }

    /// Shows the places in a body's room, or the body again.
    pub(super) fn show_places(&self) -> Change<bool> {
        self.shows.clone()
    }

    /// Brings the entry `id`, which the keyboard has just reached, into view and clear of the fades.
    pub(super) fn reveal<I: Into<ElementId>>(&self, id: I) -> impl IntoElement + use<I> {
        let (state, scroll) = (self.state.clone(), self.scroll.clone());
        let id = id.into();
        gpui::canvas(
            move |bounds, window, cx| {
                if state.read(cx).revealed.as_ref() == Some(&id) {
                    return;
                }
                state.update(cx, |state, _| state.revealed = Some(id));
                bring(&scroll, bounds, window);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Brings the row of `entry` into view if it is the place shown, or a folded parent of it (`folded`). It does this
    /// one time for each place: after that, the places stay where a person scrolls them. A row in view does not move.
    pub(super) fn follow(&self, entry: &RailEntry, folded: bool, cx: &App) -> Option<impl IntoElement + use<>> {
        let own = entry.is_place_shown();
        let holds = folded && entry.entries.iter().any(RailEntry::is_place_shown);
        let wanted = match self.state.read(cx).seek {
            Seek::Place => own || holds,
            Seek::Unfolding => own,
            Seek::Done => false,
        };
        let (state, scroll) = (self.state.clone(), self.scroll.clone());
        wanted.then(|| {
            gpui::canvas(
                move |bounds, window, cx| {
                    let view = scroll.bounds();
                    if view.size.height <= px(0.0) {
                        return;
                    }
                    let seek = if own { Seek::Done } else { Seek::Unfolding };
                    state.update(cx, |state, _| state.seek = seek);
                    if bounds.top() < view.top() || bounds.bottom() > view.bottom() {
                        bring(&scroll, bounds, window);
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        })
    }

    pub(super) fn paint(&self, state: &str, piece: &str) -> crate::Paint {
        self.t.paint(&format!("rail.base.{state}.{piece}"))
    }

    pub(super) fn look(&self, entry: &RailEntry) -> Look {
        match (entry.active, entry.presses(), self.ribbon) {
            (true, true, false) => Look::Pressed,
            (true, true, true) | (true, false, false) => Look::Active,
            _ => Look::Rest,
        }
    }

    /// A parent is marked for the place it is or holds; never in a ribbon.
    pub(super) fn parent_look(&self, entry: &RailEntry) -> Look {
        if !self.ribbon && entry.shown() {
            Look::Active
        } else {
            Look::Rest
        }
    }

    /// What pressing it does: a place gone to closes what it was chosen from.
    pub(super) fn go(
        &self,
        entry: &RailEntry,
        then: Option<Act>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
        let click = entry.click();
        let place = matches!(entry.go, Some(Go::Place(_)));
        let chosen = if place { self.chosen.clone() } else { Vec::new() };
        move |event, window, cx| {
            if let Some(click) = &click {
                click(event, window, cx);
            }
            for act in chosen.iter().chain(&then) {
                act(window, cx);
            }
        }
    }

    pub(super) fn mark(&self, entry: &RailEntry, icon: Option<Icon>, initial: bool, side: f32) -> Option<Div> {
        let hold = || row().flex_none().justify_center().size(px(side));
        if let Some(color) = entry.dot {
            return Some(hold().child(dot(px(10.0), color)));
        }
        if let Some(icon) = icon.or(entry.icon) {
            return Some(hold().child(icon.size(px(side))));
        }
        let letter = entry.label.chars().next().filter(|_| initial)?;
        Some(
            hold()
                .text_role(&self.t, TextRole::Xs)
                .weight(&self.t, Weight::Semibold)
                .child(letter.to_string()),
        )
    }

    /// A quiet row with nothing in it.
    pub(super) fn bare(
        &self,
        id: impl Into<ElementId>,
        name: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.shell(id.into(), name, Look::Rest, 10.0, false, window, cx)
    }

    /// A row's box: its ground, its bar, its height and its ring.
    #[allow(clippy::too_many_arguments)]
    fn shell(
        &self,
        id: ElementId,
        name: SharedString,
        look: Look,
        start: f32,
        described: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let t = &self.t;
        let piece = if self.wash { "washEntry" } else { "entry" };
        let hover = match look {
            Look::Active => "active+hover",
            Look::Holding | Look::Pressed => "holding+hover",
            Look::Rest => "hover",
        };
        let hover = self.paint(hover, piece);
        let (near, far) = (
            t.length(if self.wash { "radius-md" } else { "radius-sm" }),
            t.length("radius-md"),
        );
        let height = t.target(t.density("row"));
        let (face, focus) = pressable(id.clone(), name, window, cx);
        face.flex()
            .w_full()
            .min_w_0()
            .gap(px(12.0))
            .border_l_2()
            .pl(px(start))
            .pr(px(12.0))
            .rounded_l(near)
            .rounded_r(far)
            .text_role(t, TextRole::Body)
            .when(look != Look::Rest, |r| r.weight(t, Weight::Medium))
            .map(|r| {
                if described {
                    r.min_h(height).items_start().py(px(6.0))
                } else {
                    r.h(height).items_center()
                }
            })
            .paint(self.paint(look.key(), piece))
            .hover(|r| r.paint(hover))
            .when(focus.visible, |r| {
                r.child(ring(focus_outline(t), far, px(0.0)).left(px(-6.0)))
                    .child(self.reveal(id))
            })
    }

    fn words(&self, entry: &RailEntry, active: bool) -> Div {
        let t = &self.t;
        let label = div().truncate().child(entry.label.clone());
        let Some(description) = entry.description.clone() else {
            return div().min_w_0().flex_1().child(label);
        };
        let quiet = self.paint(if active { "active" } else { "rest" }, "description");
        col().min_w_0().flex_1().child(label).child(
            div()
                .text_role(t, TextRole::Help)
                .weight(t, Weight::Regular)
                .paint(quiet)
                .child(description),
        )
    }

    /// The count, the value or the dot at a row's end.
    fn end(&self, entry: &RailEntry, cx: &App) -> Option<Stateful<Div>> {
        let t = &self.t;
        let down = |end: Stateful<Div>, by: f32| end.when(entry.description.is_some(), |e| e.mt(px(by)));
        let figure = |piece: &'static str, weight: Weight, text: SharedString| {
            let figure = div()
                .id(piece)
                .flex_none()
                .text_role(t, TextRole::Xs)
                .weight(t, weight)
                .tabular()
                .paint(self.paint("rest", piece));
            down(figure.child(text), 1.0)
        };
        if entry.count > 0 {
            return Some(figure("count", Weight::Semibold, entry.count.to_string().into()));
        }
        if let Some(value) = entry.value.clone().filter(|value| !value.is_empty()) {
            return Some(figure("value", Weight::Regular, value));
        }
        entry.unread.then(|| down(self.unread(cx), 7.0))
    }

    fn unread(&self, cx: &App) -> Stateful<Div> {
        div()
            .id("unread")
            .role(Role::Image)
            .aria_label(word(cx, "rail.unread"))
            .flex_none()
            .size(px(8.0))
            .rounded(px(4.0))
            .paint(self.paint("rest", "unreadDot"))
    }

    /// What stands at an icon's corner: its count, or else its dot, each cut out of the ground.
    pub(super) fn corner(&self, entry: &RailEntry, inset: (f32, f32), cx: &App) -> Option<AnyElement> {
        let piece = match entry.count_tone {
            CountTone::Quiet => "cornerCount",
            CountTone::Critical => "alertCount",
        };
        let paint = self.paint("rest", piece);
        let ground = paint.ring.map(|(color, _)| color);
        if entry.count > 0 {
            return Some(
                div()
                    .absolute()
                    .top(px(-6.0))
                    .right(px(-8.0))
                    .p(px(2.0))
                    .rounded(px(10.0))
                    .when_some(ground, |b, ground| b.bg(ground))
                    .child(crate::widgets::frame::count_badge(entry.count, paint, &self.t))
                    .into_any_element(),
            );
        }
        entry.unread.then(|| {
            div()
                .absolute()
                .top(px(inset.0 - 2.0))
                .right(px(inset.1 - 2.0))
                .p(px(2.0))
                .rounded(px(6.0))
                .when_some(ground, |b, ground| b.bg(ground))
                .child(self.unread(cx))
                .into_any_element()
        })
    }

    pub(super) fn group(
        &self,
        i: usize,
        group: RailGroup,
        name: &SharedString,
        narrow: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = &self.t;
        let rows = self.under(&group.id);
        let title = group.title.clone().map(|title| {
            let line = px(t.role(TextRole::Xs).line_height);
            let head = div().pt(px(16.0)).pb(px(6.0));
            if narrow {
                self.rule(line).into_any_element()
            } else if group.sentence {
                head.px(px(12.0))
                    .truncate()
                    .text_role(t, TextRole::Label)
                    .paint(self.paint("rest", "sentenceTitle"))
                    .child(title)
                    .into_any_element()
            } else {
                head.px(px(8.0)).child(GroupLabel::new(title)).into_any_element()
            }
        });
        let ids: Rc<[SharedString]> = group.entries.iter().map(|entry| entry.id.clone()).collect();
        let entries = group
            .entries
            .iter()
            .enumerate()
            .map(|(at, entry)| {
                // what carries it is on its own row, not on the entries under it
                let carry = |own: AnyElement| match group.moves.clone() {
                    Some(moves) => carried(own, rows.key(entry), entry, at, &group.id, ids.clone(), moves),
                    None => own,
                };
                let drawn = match (entry.entries.is_empty(), narrow) {
                    (true, false) => carry(rows.link(entry, 10.0, None, window, cx)),
                    (true, true) => carry(rows.icon(entry, window, cx)),
                    (false, false) => rows.parent(entry, carry, window, cx),
                    (false, true) => carry(rows.flyout(entry, 12.0, window, cx)),
                };
                if group.moves.is_none() && entry.drop.is_none() {
                    return drawn;
                }
                let place = div().id(ElementId::from((rows.key(entry), "place"))).child(drawn);
                // gpui gives a drop to one listener alone, so the two share it
                let mut drops: Vec<Dropped> = Vec::new();
                let place = match entry.drop.clone() {
                    Some(takes) => taking(place, &entry.label, takes, &mut drops, t),
                    None => place,
                };
                let place = match group.moves.clone() {
                    Some(moves) => sorted(place, at, &group.id, ids.clone(), moves, &mut drops, t),
                    None => place,
                };
                place
                    .on_drop(move |drag: &DragData, window, cx| drops.iter().for_each(|drop| drop(drag, window, cx)))
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        col()
            .id(ElementId::from((ElementId::from("group"), group.id)))
            .role(Role::Navigation)
            .aria_label(group.title.unwrap_or_else(|| name.clone()))
            .flex_none()
            .gap(px(4.0))
            .px(px(8.0))
            // room for the first entry's ring
            .when(i == 0 && title.is_none(), |g| g.pt(px(4.0)))
            .children(title)
            .children(entries)
            .into_any_element()
    }

    /// A collapsed rail's rule in a title's place, level with where its line stood.
    pub(super) fn rule(&self, line: Pixels) -> Div {
        div().px(px(8.0)).pt(px(16.0)).pb(px(6.0)).child(
            row()
                .h(line)
                .child(div().h(px(1.0)).w_full().paint(self.paint("rest", "groupRule"))),
        )
    }

    /// A place or a press in the wide rail, or in a flyout, which `then` closes.
    fn link(&self, entry: &RailEntry, start: f32, then: Option<Act>, window: &mut Window, cx: &mut App) -> AnyElement {
        let look = self.look(entry);
        let menu = self.menu(entry, then.is_some());
        let showing = menu.is_some() && self.showing(entry, window, cx);
        let face = self.face(entry, look, start, None, showing, window, cx);
        let follow = then.is_none().then(|| self.follow(entry, false, cx)).flatten();
        let face = face.children(follow).on_click(self.go(entry, then));
        self.with_menu(entry, face.into_any_element(), menu, 4.0, showing, window, cx)
    }

    #[allow(clippy::too_many_arguments)]
    fn face(
        &self,
        entry: &RailEntry,
        look: Look,
        start: f32,
        icon: Option<Icon>,
        showing: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let described = entry.description.is_some();
        let active = look == Look::Active;
        let mark = self
            .mark(entry, icon, false, 16.0)
            .map(|mark| mark.when(described, |m| m.mt(px(3.0))))
            .map(|mark| match look {
                Look::Pressed => mark.paint(self.paint("pressed", "entryIcon")),
                _ => mark,
            });
        self.shell(self.key(entry), entry.label.clone(), look, start, described, window, cx)
            .when(entry.presses(), |f| f.aria_toggled(entry.active.into()))
            .when(!entry.presses(), |f| f.role(Role::Link).aria_selected(entry.active))
            .children(mark)
            .child(self.words(entry, active).when(showing, |w| w.pr(px(20.0))))
            .children(self.end(entry, cx).filter(|_| !showing))
            .children(entry.tour.clone().map(tour_target))
    }

    fn parent(
        &self,
        entry: &RailEntry,
        carry: impl FnOnce(AnyElement) -> AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = &self.t;
        let open = self.unfolded.contains(&entry.id);
        let holds = !self.ribbon && entry.holds_active();
        let look = match (!self.ribbon && entry.active, holds, open) {
            (true, ..) | (_, true, false) => Look::Active,
            (_, true, true) => Look::Holding,
            _ => Look::Rest,
        };
        let described = entry.description.is_some();
        let own_page = entry.go.is_some();
        let turn: Act = {
            let (rows, id) = (self.clone(), entry.id.clone());
            Rc::new(move |window, cx| rows.fold(&id, !open, window, cx))
        };
        let menu = self.menu(entry, false);
        let showing = menu.is_some() && self.showing(entry, window, cx);
        let icon = entry.open_icon.filter(|_| open);
        let turns = entry.open_icon.is_some();
        let chevron = || {
            icons::CHEVRON_RIGHT
                .size(px(16.0))
                .turn(if open { 90.0 } else { 0.0 })
                .ink(self.paint("rest", "chevron").ink)
        };
        let face = self.face(entry, look, 10.0, icon, showing, window, cx);
        let face = if own_page {
            face.when(!turns, |f| f.pr(px(36.0))).on_click(self.go(entry, None))
        } else {
            let turn = turn.clone();
            face.role(Role::Button)
                .aria_expanded(open)
                .when(!turns, |f| {
                    f.child(div().when(described, |c| c.mt(px(3.0))).child(chevron()))
                })
                .on_click(move |_, window, cx| turn(window, cx))
        };
        // a page of its own keeps the row, so what folds it is a button over the row
        let fold = own_page.then(|| {
            let piece = if turns { "foldButton" } else { "chevronButton" };
            let (button, focus) = pressable(
                ElementId::from((self.key(entry), "fold")),
                entry.label.clone(),
                window,
                cx,
            );
            let ink = match look {
                Look::Rest => self.paint("rest", piece).ink,
                _ => {
                    self.paint(look.key(), if self.wash { "washEntry" } else { "entry" })
                        .ink
                }
            };
            let turn = turn.clone();
            button
                .aria_expanded(open)
                .absolute()
                .map(|b| if turns { b.left(px(6.0)) } else { b.right(px(4.0)) })
                .top(if described {
                    px(4.0)
                } else {
                    (t.target(t.density("row")) - px(28.0)) / 2.0
                })
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.length("radius-md"))
                .when_some(ink, |b, ink| b.text_color(ink))
                .hover(|b| b.paint(self.paint("hover", piece)))
                .map(|b| {
                    if turns {
                        b.children(self.mark(entry, icon, false, 16.0))
                    } else {
                        b.child(chevron())
                    }
                })
                .when(focus.visible, |b| {
                    b.child(ring(focus_outline(t), t.length("radius-md"), px(0.0)))
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    turn(window, cx)
                })
        });
        // the button draws the mark the row leaves room for
        let head = div()
            .relative()
            .child(face)
            .children(fold)
            .children(self.follow(entry, !open, cx));
        let end = if turns { 4.0 } else { 32.0 };
        let head = carry(self.with_menu(entry, head.into_any_element(), menu, end, showing, window, cx));
        let start = if entry.icon.is_some() || entry.dot.is_some() {
            38.0
        } else {
            22.0
        };
        let under = self.under(&entry.id);
        let children = open.then(|| {
            col()
                .id(ElementId::from((self.key(entry), "children")))
                .role(Role::Group)
                .aria_label(entry.label.clone())
                .gap(px(4.0))
                .children(
                    entry
                        .entries
                        .iter()
                        .map(|child| under.link(child, start, None, window, cx))
                        .collect::<Vec<_>>(),
                )
        });
        let (rows, id) = (self.clone(), entry.id.clone());
        let own = crate::focus(self.key(entry), window, cx).handle;
        col()
            .gap(px(4.0))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "right" if !open => rows.fold(&id, true, window, cx),
                    "left" if open => {
                        rows.fold(&id, false, window, cx);
                        window.focus(&own, cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            })
            .child(head)
            .children(children)
            .into_any_element()
    }

    fn fold(&self, id: &SharedString, open: bool, window: &mut Window, cx: &mut App) {
        // the row that a person presses does not move
        self.state.update(cx, |state, _| state.seek = Seek::Done);
        let mut list = self.unfolded.clone();
        list.retain(|other| other != id);
        if open {
            list.push(id.clone());
        }
        if !self.held {
            self.state.update(cx, |state, cx| {
                state.unfolded = list.clone();
                cx.notify();
            });
        }
        if let Some(unfold) = &self.unfold {
            unfold(&list, window, cx);
        }
    }

    fn menu(&self, entry: &RailEntry, flyout: bool) -> Option<Vec<MenuItem>> {
        let items = self.actions.as_ref().filter(|_| !flyout)?(entry);
        items
            .iter()
            .any(|item| !matches!(item, MenuItem::Separator))
            .then_some(items)
    }

    /// Whether the row's more button shows: under the pointer, with the keyboard's focus in the
    /// row, or with its menu open.
    fn showing(&self, entry: &RailEntry, window: &mut Window, cx: &mut App) -> bool {
        let key = self.key(entry);
        let within = within(&key, window, cx);
        self.state.read(cx).over.as_ref() == Some(&key)
            || popover_state(menu_id(&key), window, cx).is_open(cx)
            || popover_state(context_id(&key), window, cx).is_open(cx)
            || (window.last_input_was_keyboard() && within.contains_focused(window, cx))
    }

    #[allow(clippy::too_many_arguments)]
    fn with_menu(
        &self,
        entry: &RailEntry,
        face: AnyElement,
        items: Option<Vec<MenuItem>>,
        end: f32,
        showing: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Some(items) = items else { return face };
        let (state, key) = (self.state.clone(), self.key(entry));
        let id = key.clone();
        let name = phrase(cx, "rail.actions", &[("item", (&entry.label).into())]);
        let more = more_id(&key);
        let menu = Menu::new(menu_id(&key), items.clone())
            .held_by(&popover_state(menu_id(&key), window, cx))
            .align(Align::End)
            .min_width(px(192.0))
            .trigger(move |menu, _, cx| {
                IconButton::new(more, icons::ELLIPSIS, name)
                    .size(ControlSize::Xs)
                    .menu(menu.is_open(cx))
                    .on_click(menu.toggles())
            });
        let row = div()
            .id(ElementId::from((key.clone(), "row")))
            .track_focus(&within(&key, window, cx))
            .relative()
            .on_hover(move |over, _, cx| {
                let over = *over;
                state.update(cx, |state, cx| {
                    if over {
                        state.over = Some(id.clone());
                    } else if state.over.as_ref() == Some(&id) {
                        state.over = None;
                    }
                    cx.notify();
                })
            })
            .child(face)
            .child(
                row()
                    .absolute()
                    .right(px(end))
                    .map(|m| {
                        if entry.description.is_some() {
                            m.top(px(8.0))
                        } else {
                            m.top_0().bottom_0()
                        }
                    })
                    .when(!showing, |m| m.opacity(0.0))
                    .child(menu),
            );
        context_menu(context_id(&key), row, items, window, cx).into_any_element()
    }

    /// An entry of the collapsed rail: its icon, named in a tooltip beside it.
    pub(super) fn icon(&self, entry: &RailEntry, window: &mut Window, cx: &mut App) -> AnyElement {
        let id = self.key(entry);
        let (face, visible) = self.icon_face(entry, self.look(entry), false, window, cx);
        let face = face
            .when(entry.presses(), |f| f.aria_toggled(entry.active.into()))
            .when(!entry.presses(), |f| f.role(Role::Link).aria_selected(entry.active))
            .on_click(self.go(entry, None));
        self.tip(entry).on(id, visible, face, window, cx).into_any_element()
    }

    fn tip(&self, entry: &RailEntry) -> Tooltip {
        let words = match &entry.description {
            Some(description) => format!("{} {description}", entry.label).into(),
            None => entry.label.clone(),
        };
        Tooltip::new(words).beside()
    }

    fn icon_face(
        &self,
        entry: &RailEntry,
        look: Look,
        open: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> (Stateful<Div>, bool) {
        let t = &self.t;
        let radius = t.length("radius-md");
        let (face, focus) = pressable(self.key(entry), entry.label.clone(), window, cx);
        let paint = self.paint(if open { "open" } else { look.key() }, "iconEntry");
        let face = face
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            // in its place from the first frame, however wide the rail still is
            .ml(px(2.0))
            .w(px(36.0))
            .h(t.density("row"))
            .rounded(radius)
            .paint(paint)
            .when(look != Look::Active, |f| {
                let hover = self.paint("hover", "iconEntry");
                f.hover(move |f| match look {
                    // its icon keeps the accent
                    Look::Pressed => f.paint(crate::Paint { ink: None, ..hover }),
                    _ => f.paint(hover),
                })
            })
            .children(self.mark(entry, None, true, 16.0))
            .children(self.corner(entry, (4.0, 4.0), cx))
            .children(entry.tour.clone().map(tour_target))
            .children(self.follow(entry, true, cx))
            .when(focus.visible, |f| {
                f.child(ring(focus_outline(t), radius, px(0.0)))
                    .child(self.reveal(self.key(entry)))
            });
        (face, focus.visible)
    }

    /// A parent of the collapsed rail: its icon opens its entries beside it.
    pub(super) fn flyout(&self, entry: &RailEntry, gap: f32, window: &mut Window, cx: &mut App) -> AnyElement {
        let look = self.parent_look(entry);
        let rows = self.clone();
        let parent = entry.clone();
        self.opens(entry, gap, window, cx, move |menu, window, cx| {
            let open = menu.is_open(cx);
            let (face, visible) = rows.icon_face(&parent, look, open, window, cx);
            let face = face.aria_expanded(open).on_click(menu.toggles());
            let tip = rows.tip(&parent);
            if open {
                face.into_any_element()
            } else {
                tip.on(rows.key(&parent), visible, face, window, cx).into_any_element()
            }
        })
    }

    /// A popover of a parent's entries, under its name.
    pub(super) fn opens(
        &self,
        entry: &RailEntry,
        gap: f32,
        _: &mut Window,
        _: &mut App,
        trigger: impl FnOnce(&crate::PopoverHandle, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> AnyElement {
        let rows = self.under(&entry.id);
        let parent = entry.clone();
        Popover::new(ElementId::from((self.key(entry), "flyout")))
            .place(Place::new(Side::Right, Align::Start).gap(px(gap)))
            .default_open(self.flyout.as_ref() == Some(&entry.id))
            .trigger(trigger)
            .content(move |menu, _, window, cx| {
                let t = tokens(window, cx);
                let settled = window.use_keyed_state("settled", cx, |_, _| false);
                if !settled.read(cx) {
                    settled.update(cx, |settled, _| *settled = true);
                    if window.last_input_was_keyboard() {
                        let focus = menu.focus_handle(cx);
                        window.defer(cx, move |window, cx| first_stop(&focus, window, cx));
                    }
                }
                let close: Act = {
                    let menu = menu.clone();
                    Rc::new(move |window, cx| menu.hide(window, cx))
                };
                let links = parent
                    .entries
                    .iter()
                    .map(|child| rows.link(child, 10.0, Some(close.clone()), window, cx))
                    .collect::<Vec<_>>();
                popup_surface(&t)
                    .min_w(px(176.0))
                    .gap(px(4.0))
                    .p(px(4.0))
                    .child(
                        div()
                            .px(px(10.0))
                            .pt(px(4.0))
                            .pb(px(2.0))
                            .child(GroupLabel::new(parent.label.clone())),
                    )
                    .children(links)
            })
            .into_any_element()
    }
}

fn menu_id(key: &ElementId) -> ElementId {
    (key.clone(), "menu").into()
}

fn context_id(key: &ElementId) -> ElementId {
    (key.clone(), "context").into()
}

/// The row's own handle, no stop itself: it holds the focus of what stands in it.
fn within(key: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    let key = (key.clone(), "within");
    window
        .use_keyed_state(key, cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone()
}

fn more_id(key: &ElementId) -> ElementId {
    (key.clone(), "more").into()
}

/// What an entry does with a thing let go on it.
pub(super) type Dropped = Rc<dyn Fn(&DragData, &mut Window, &mut App)>;

/// Alt with the up or down arrow moves an entry a place.
fn moved_by_key(
    at: usize,
    ids: Rc<[SharedString]>,
    moves: Moves,
) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        if !event.keystroke.modifiers.alt {
            return;
        }
        let to = match event.keystroke.key.as_str() {
            "up" if at > 0 => at - 1,
            "down" if at + 1 < ids.len() => at + 1,
            _ => return,
        };
        cx.stop_propagation();
        let id = ids[at].clone();
        moves(&Moved { id, from: at, to }, window, cx);
    }
}

/// The kind of a drag within `group`.
fn carried_kind(group: &SharedString) -> SharedString {
    format!("rail:{group}").into()
}

/// An entry's own row, picked up by the pointer and moved with Alt and the arrows.
fn carried(
    own: AnyElement,
    key: ElementId,
    entry: &RailEntry,
    at: usize,
    group: &SharedString,
    ids: Rc<[SharedString]>,
    moves: Moves,
) -> AnyElement {
    let data = DragData::new(carried_kind(group), entry.id.clone(), entry.label.clone()).icon(entry.icon);
    div()
        .id(ElementId::from((key, "carry")))
        .on_key_down(moved_by_key(at, ids, moves))
        .on_drag(data, DragPreview::new)
        .child(own)
        .into_any_element()
}

/// Where another entry of the group lands, a line showing on which side.
fn sorted(
    place: Stateful<Div>,
    at: usize,
    group: &SharedString,
    ids: Rc<[SharedString]>,
    moves: Moves,
    drops: &mut Vec<Dropped>,
    t: &Tokens,
) -> Stateful<Div> {
    let kind = carried_kind(group);
    let from = move |drag: &DragData, ids: &[SharedString]| {
        let own = drag.kind == kind;
        ids.iter()
            .position(|id| own && *id == drag.id)
            .filter(|from| *from != at)
    };
    let (line, over, order) = (t.color("primary"), from.clone(), ids.clone());
    drops.push(Rc::new(move |drag, window, cx| {
        if let Some(from) = from(drag, &ids) {
            let id = drag.id.clone();
            moves(&Moved { id, from, to: at }, window, cx);
        }
    }));
    place.drag_over::<DragData>(move |style, drag, _, _| match over(drag, &order) {
        Some(from) if from < at => style.border_b_2().border_color(line),
        Some(_) => style.border_t_2().border_color(line),
        None => style,
    })
}

/// An entry that takes things from the page, ringed while one is over it.
fn taking(
    place: Stateful<Div>,
    name: &SharedString,
    takes: Takes,
    drops: &mut Vec<Dropped>,
    t: &Tokens,
) -> Stateful<Div> {
    let (wash, ink, radius) = (t.color("hover"), t.color("ring"), t.length("radius-md"));
    let (accepts, reached) = (takes.accepts.clone(), takes.accepts.clone());
    let place = place
        .relative()
        .child(drop_place(name.clone(), move |drag| reached(drag)));
    drops.push(Rc::new(move |drag, window, cx| {
        if (takes.accepts)(drag) {
            (takes.act)(drag, window, cx);
        }
    }));
    place.drag_over::<DragData>(move |style, drag, _, _| match accepts(drag) {
        true => style.bg(wash).rounded(radius).border_2().border_color(ink),
        false => style,
    })
}
