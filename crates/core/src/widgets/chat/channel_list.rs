//! Channel list (sokkel-ui `ChannelList`): the channels and conversations of a chat, in sections that fold.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, ImageSource, KeyDownEvent, Pixels, SharedString, Stateful, Subscription,
    Window, div, prelude::*, px,
};

use crate::parts::pressable;
use crate::widgets::frame::{drags_window, held_size};
use crate::widgets::sortable::Moves;
use crate::widgets::values::Change;
use crate::{
    AvatarSize, Icon, InputEvent, InputState, KindColor, Moved, PersonAvatar, Presence, ResizeEdge, SearchField, Side,
    Sorting, TextExt, TextRole, Tokens, Tooltip, Weight, col, focus_outline, icons, phrase, ring, row, scroll_area,
    spoken, tokens, word,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Channel,
    Private,
    Direct,
}

/// One entry in the list: a channel, or a conversation with a person.
#[derive(Clone)]
pub struct ChannelEntry {
    id: SharedString,
    label: SharedString,
    kind: Kind,
    color: Option<KindColor>,
    image: Option<ImageSource>,
    presence: Option<Presence>,
    unread: bool,
    mentions: usize,
    muted: bool,
}

impl ChannelEntry {
    fn new(id: impl Into<SharedString>, label: impl Into<SharedString>, kind: Kind) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            color: None,
            image: None,
            presence: None,
            unread: false,
            mentions: 0,
            muted: false,
        }
    }

    /// A channel, with its name without the `#`.
    pub fn channel(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self::new(id, name, Kind::Channel)
    }

    /// A channel that only its members see, with a lock.
    pub fn private(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self::new(id, name, Kind::Private)
    }

    /// A conversation with a person, shown as a small round picture of them.
    pub fn direct(id: impl Into<SharedString>, person: impl Into<SharedString>) -> Self {
        Self::new(id, person, Kind::Direct)
    }

    /// The person's color. Without it, the color comes from the name.
    pub fn color(mut self, color: KindColor) -> Self {
        self.color = Some(color);
        self
    }

    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }

    /// Whether the person is present, as a dot at the corner of the picture.
    pub fn presence(mut self, presence: impl Into<Option<Presence>>) -> Self {
        self.presence = presence.into();
        self
    }

    /// The entry has unread messages.
    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }

    /// The number of messages that name the user or go only to the user.
    pub fn mentions(mut self, count: usize) -> Self {
        self.mentions = count;
        self
    }

    /// Never bold, and always faint.
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }
}

/// A place above the sections, such as threads or saved messages, with a count of its new items.
#[derive(Clone)]
pub struct ChannelPlace {
    id: SharedString,
    label: SharedString,
    icon: Icon,
    count: usize,
}

impl ChannelPlace {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>, icon: Icon) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
            count: 0,
        }
    }

    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// Entries below a title that folds them.
#[derive(Clone)]
pub struct ChannelSection {
    id: SharedString,
    title: SharedString,
    icon: Option<Icon>,
    entries: Vec<ChannelEntry>,
    add: Option<Act>,
    moves: Option<Moves>,
}

impl ChannelSection {
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        entries: impl IntoIterator<Item = ChannelEntry>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            entries: entries.into_iter().collect(),
            add: None,
            moves: None,
        }
    }

    /// An icon before the title. The fold chevron replaces it while the pointer is on the head or the section is
    /// folded.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a button at the end of the head, as for a new channel.
    pub fn on_add(mut self, add: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }

    /// Lets the user put the entries in order. The user drags a full entry to a new place, or moves the focused one
    /// with Alt (Option) and the up and down arrows.
    pub fn on_move(mut self, moves: impl Fn(&Moved, &mut Window, &mut App) + 'static) -> Self {
        self.moves = Some(Rc::new(moves));
        self
    }
}

/// The channels and conversations of a chat. A channel has `#`, and a conversation has a picture of the person. An
/// entry with unread messages has the foreground weight, an entry that names the user has a count, and a muted entry is
/// faint.
///
/// A folded section still shows its open entry and the entries that name the user. The user can drag the right edge to
/// resize the list. In a [`crate::Shell`], the list is beside the rail. Refer to [`crate::Shell::channels`].
#[derive(IntoElement)]
pub struct ChannelList {
    id: ElementId,
    sections: Vec<ChannelSection>,
    places: Vec<ChannelPlace>,
    active: Option<SharedString>,
    select: Option<Change<SharedString>>,
    title: Option<SharedString>,
    actions: Vec<AnyElement>,
    find: bool,
    folded: Option<Vec<SharedString>>,
    default_folded: Vec<SharedString>,
    folds: Option<Change<[SharedString]>>,
    size: Option<Pixels>,
    default_size: Pixels,
    limits: (Pixels, Pixels),
    sized: Option<Change<Pixels>>,
    resizable: bool,
    held: Option<(Pixels, Change<Pixels>)>,
    /// The room the window's own buttons take at the head's start.
    pub(crate) lights: Option<Pixels>,
    /// How much of its head is under the sidebar button of the rail, which draws that part.
    pub(crate) reach: Pixels,
    /// In the shell's drawer: what closes it.
    pub(crate) drawer: Option<crate::widgets::dialog::Act>,
}

struct Own {
    folded: Vec<SharedString>,
    said: SharedString,
    find: Entity<InputState>,
    _typed: Subscription,
}

impl ChannelList {
    pub fn new(id: impl Into<ElementId>, sections: impl IntoIterator<Item = ChannelSection>) -> Self {
        Self {
            id: id.into(),
            sections: sections.into_iter().collect(),
            places: Vec::new(),
            active: None,
            select: None,
            title: None,
            actions: Vec::new(),
            find: false,
            folded: None,
            default_folded: Vec::new(),
            folds: None,
            size: None,
            default_size: px(256.0),
            limits: (px(200.0), px(480.0)),
            sized: None,
            resizable: true,
            held: None,
            lights: None,
            reach: px(0.0),
            drawer: None,
        }
    }

    pub fn places(mut self, places: impl IntoIterator<Item = ChannelPlace>) -> Self {
        self.places = places.into_iter().collect();
        self
    }

    /// The entry or the place that shows now.
    pub fn active(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.active = id.into();
        self
    }

    /// Called with the id of the entry or the place that the user presses.
    pub fn on_select(mut self, select: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    pub(crate) fn has_head(&self) -> bool {
        self.title.is_some() || !self.actions.is_empty()
    }

    /// The name of the workspace, in a head as high as the shell's top bar.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// One more button at the end of the head, such as a new message.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Adds a field at the top. It filters every section to the entries whose name contains the typed text. This
    /// includes folded sections.
    pub fn find(mut self) -> Self {
        self.find = true;
        self
    }

    /// The ids of the folded sections, when the app controls them with [`ChannelList::on_folded`].
    pub fn folded(mut self, ids: impl IntoIterator<Item = SharedString>) -> Self {
        self.folded = Some(ids.into_iter().collect());
        self
    }

    /// The sections that are folded at the start, when the list controls the folds itself.
    pub fn default_folded<S: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = S>) -> Self {
        self.default_folded = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn on_folded(mut self, folds: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.folds = Some(Rc::new(folds));
        self
    }

    /// The width, when the app controls it with [`ChannelList::on_size`].
    pub fn size(mut self, size: impl Into<Option<Pixels>>) -> Self {
        self.size = size.into();
        self
    }

    pub fn on_size(mut self, sized: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.sized = Some(Rc::new(sized));
        self
    }

    /// The width at the start, and after a double click on the edge.
    pub fn default_size(mut self, size: impl Into<Pixels>) -> Self {
        self.default_size = size.into();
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

    /// Reads its width here, for the shell around it to know, and says it.
    pub(crate) fn hold(&mut self, window: &mut Window, cx: &mut App) -> Pixels {
        let id = ElementId::from((self.id.clone(), "width"));
        let held = held_size(
            id,
            self.size,
            self.default_size,
            self.limits,
            self.sized.clone(),
            window,
            cx,
        );
        self.held.get_or_insert(held).0
    }
}

/// What every row reads.
#[derive(Clone)]
struct Rows {
    t: Rc<Tokens>,
    active: Option<SharedString>,
    select: Change<SharedString>,
}

impl Rows {
    /// A row's box, marked when it is the place shown.
    fn row(
        &self,
        id: &SharedString,
        name: SharedString,
        rest: gpui::Hsla,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let t = &self.t;
        let on = self.active.as_ref() == Some(id);
        let (face, focus) = pressable(id.clone(), name, window, cx);
        let radius = t.length("radius-md");
        let (hover, select, id) = (t.color("hover"), self.select.clone(), id.clone());
        shape(face, t)
            .aria_selected(on)
            .map(|el| match on {
                true => el
                    .bg(t.color("accent"))
                    .text_color(t.color("accent-foreground"))
                    .weight(t, Weight::Medium),
                false => el.text_color(rest).hover(|el| el.bg(hover)),
            })
            .when(focus.visible, |el| el.child(ring(focus_outline(t), radius, px(0.0))))
            .on_click(move |_, window, cx| select(&id, window, cx))
    }

    fn place(&self, place: &ChannelPlace, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = &self.t;
        self.row(&place.id, place.label.clone(), t.color("muted-foreground"), window, cx)
            .child(slot().child(place.icon.size(px(16.0))))
            .child(div().flex_1().min_w_0().truncate().child(place.label.clone()))
            .when(place.count > 0, |el| {
                el.child(
                    div()
                        .flex_none()
                        .text_role(t, TextRole::Xs)
                        .weight(t, Weight::Medium)
                        .tabular()
                        .child(place.count.to_string()),
                )
            })
            .into_any_element()
    }

    fn entry(&self, entry: &ChannelEntry, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let t = &self.t;
        let on = self.active.as_ref() == Some(&entry.id);
        let loud = entry.unread && !entry.muted;
        let rest = match (entry.muted, loud) {
            (true, _) => t.color_at("faint", 0.7),
            (_, true) => t.color("foreground"),
            _ => t.color("muted-foreground"),
        };
        let mark = match entry.kind {
            Kind::Channel => icons::HASH.size(px(14.0)).into_any_element(),
            Kind::Private => icons::LOCK.size(px(14.0)).into_any_element(),
            Kind::Direct => {
                let mut face = PersonAvatar::new(entry.label.clone())
                    .image(entry.image.clone())
                    .size(AvatarSize::Xs)
                    .presence(entry.presence)
                    .ground(t.color(if on { "accent" } else { "sidebar" }));
                if let Some(color) = entry.color {
                    face = face.color(color);
                }
                face.into_any_element()
            }
        };
        let mentions = (entry.mentions > 0).then(|| {
            let name = phrase(cx, "channelList.mentions", &[("count", entry.mentions.into())]);
            let words = match entry.mentions {
                0..=99 => entry.mentions.to_string(),
                _ => "99+".to_owned(),
            };
            row()
                .id("mentions")
                .role(gpui::Role::Label)
                .aria_label(name)
                .flex_none()
                .justify_center()
                .h(px(20.0))
                .min_w(px(20.0))
                .px(px(4.0))
                .rounded(t.radius("mini"))
                .bg(t.color("critical"))
                .text_role(t, TextRole::Xs)
                .weight(t, Weight::Semibold)
                .tabular()
                .text_color(t.color("critical-foreground"))
                .child(words)
        });
        self.row(&entry.id, entry.label.clone(), rest, window, cx)
            .when(loud && !on, |el| el.weight(t, Weight::Semibold))
            .child(slot().child(mark))
            .child(div().flex_1().min_w_0().truncate().child(entry.label.clone()))
            .children(mentions)
    }
}

fn shape(el: Stateful<Div>, t: &Tokens) -> Stateful<Div> {
    el.flex()
        .flex_none()
        .w_full()
        .min_w_0()
        .items_center()
        .h(t.density("channel-row"))
        .gap(px(8.0))
        .px(px(8.0))
        .rounded(t.length("radius-md"))
        .text_role(t, TextRole::Sm)
}

/// Where a row's mark stands.
fn slot() -> Div {
    row().relative().flex_none().justify_center().size(px(20.0))
}

/// The entries a section shows: those named by what is sought, all while it is open, and folded the
/// open one and those that name the reader.
fn shown<'a>(
    entries: &'a [ChannelEntry],
    needle: &str,
    open: bool,
    active: Option<&SharedString>,
) -> Vec<&'a ChannelEntry> {
    let keeps = |entry: &&ChannelEntry| match (needle.is_empty(), open) {
        (false, _) => entry.label.to_lowercase().contains(needle),
        (_, true) => true,
        _ => Some(&entry.id) == active || entry.mentions > 0,
    };
    entries.iter().filter(keeps).collect()
}

/// Where Alt with an arrow takes the entry at a place of so many.
fn stepped(key: &str, at: usize, count: usize) -> Option<usize> {
    match key {
        "up" => at.checked_sub(1),
        "down" => Some(at + 1).filter(|to| *to < count),
        _ => None,
    }
}

impl RenderOnce for ChannelList {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.hold(window, cx);
        window.with_id(self.id.clone(), |window| self.draw(window, cx))
    }
}

impl ChannelList {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let first = self.default_folded;
        let own = window.use_keyed_state("own", cx, |window, cx| {
            let find = cx.new(|cx| InputState::new(window, cx));
            Own {
                folded: first,
                said: SharedString::default(),
                _typed: cx.subscribe(&find, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                }),
                find,
            }
        });
        let input = own.read(cx).find.clone();
        let needle = match self.find {
            true => input.read(cx).value().trim().to_lowercase(),
            false => String::new(),
        };
        let folded = self.folded.clone().unwrap_or_else(|| own.read(cx).folded.clone());
        let (select, close) = (self.select, self.drawer.clone());
        let rows = Rows {
            t: t.clone(),
            active: self.active,
            select: Rc::new(move |id, window, cx| {
                if let Some(select) = &select {
                    select(id, window, cx);
                }
                if let Some(close) = &close {
                    close(window, cx);
                }
            }),
        };

        let head = (self.title.is_some() || !self.actions.is_empty()).then(|| {
            let start = self.lights.unwrap_or_default().max(px(12.0)) - self.reach;
            let head = row()
                .flex_none()
                .h(t.length("spacing-shell-top"))
                .gap(px(8.0))
                .ml(self.reach)
                .pl(start)
                .pr(px(8.0))
                .border_b_1()
                .border_color(t.color("border-strong"))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_role(&t, TextRole::Sm)
                        .weight(&t, Weight::Semibold)
                        .children(self.title),
                )
                .children(self.actions);
            match self.lights {
                Some(_) => drags_window(head, window, cx),
                None => head,
            }
        });
        let find = self.find.then(|| {
            div().flex_none().px(px(8.0)).pt(px(8.0)).child(
                SearchField::new(&input)
                    .placeholder(word(cx, "channelList.find"))
                    .shortcut(false),
            )
        });

        let mut content: Vec<AnyElement> = Vec::new();
        if needle.is_empty() && !self.places.is_empty() {
            let places: Vec<_> = self.places.iter().map(|place| rows.place(place, window, cx)).collect();
            content.push(
                col()
                    .flex_none()
                    .gap(px(1.0))
                    .mb(px(8.0))
                    .pb(px(8.0))
                    .border_b_1()
                    .border_color(t.color("border"))
                    .children(places)
                    .into_any_element(),
            );
        }
        let mut found = false;
        for section in self.sections {
            let open = !folded.contains(&section.id);
            let entries = shown(&section.entries, &needle, open, rows.active.as_ref());
            if !needle.is_empty() && entries.is_empty() {
                continue;
            }
            found = true;
            let folds = {
                let (own, held, tell) = (own.clone(), self.folded.is_some(), self.folds.clone());
                let (mut next, id) = (folded.clone(), section.id.clone());
                if open {
                    next.push(id);
                } else {
                    next.retain(|other| *other != id);
                }
                move |window: &mut Window, cx: &mut App| {
                    if !held {
                        own.update(cx, |own, cx| {
                            own.folded = next.clone();
                            cx.notify();
                        });
                    }
                    if let Some(tell) = &tell {
                        tell(&next, window, cx);
                    }
                }
            };
            let sought = open || !needle.is_empty();
            let head = section_head(&section, sought, Rc::new(folds), &t, window, cx);
            let moves = section.moves.clone().filter(|_| open && needle.is_empty());
            let list = window.with_id(section.id.clone(), |window| match moves {
                Some(moves) => sorted(&section.id, &entries, moves, &own, &rows, window, cx),
                None => {
                    let entries: Vec<_> = entries.iter().map(|entry| rows.entry(entry, window, cx)).collect();
                    col().id("entries").gap(px(1.0)).children(entries)
                }
            });
            content.push(
                col()
                    .flex_none()
                    .mb(px(8.0))
                    .child(head)
                    .child(div().id(section.id.clone()).child(list))
                    .into_any_element(),
            );
        }
        if !needle.is_empty() && !found {
            content.push(
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_role(&t, TextRole::Sm)
                    .text_color(t.color("muted-foreground"))
                    .child(word(cx, "channelList.nothing"))
                    .into_any_element(),
            );
        }
        let said = own.read(cx).said.clone();
        let list = scroll_area("list", window, cx, |area| {
            area.p(px(8.0)).children(content).child(spoken("said", said))
        });
        let (tall, ground) = (t.length("spacing-shell-top"), t.color("sidebar"));
        let (width, set) = self.held.expect("the list has held its width");
        let edge = (self.resizable && self.drawer.is_none()).then(|| {
            let label = word(cx, "channelList.resize");
            ResizeEdge::new("edge", label, width)
                .side(Side::Right)
                .limits(self.limits.0, self.limits.1)
                .reset(self.default_size)
                .on_change(move |size, window, cx| set(size, window, cx))
        });
        col()
            .id(self.id)
            .role(gpui::Role::Navigation)
            .relative()
            .flex_none()
            .h_full()
            .min_h_0()
            .w(width)
            .border_r_1()
            .border_color(t.color("border-strong"))
            .text_color(t.color("sidebar-foreground"))
            .map(|list| {
                if self.reach == px(0.0) {
                    return list.bg(ground);
                }
                list.child(div().absolute().top_0().left(self.reach).right_0().h(tall).bg(ground))
                    .child(div().absolute().top(tall).bottom_0().left_0().right_0().bg(ground))
            })
            .children(head)
            .children(find)
            .child(list.flex_1())
            .children(edge)
    }
}

/// A section's title, which folds it, and its add button.
fn section_head(
    section: &ChannelSection,
    open: bool,
    folds: Act,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let named = |id: &str, cx: &App| phrase(cx, id, &[("section", (&section.title).into())]);
    let group = SharedString::from(format!("section/{}", section.id));
    let muted = t.color("muted-foreground");
    let ink = t.color("foreground");
    let radius = t.length("radius-md");
    let key = |piece: &str| ElementId::from((ElementId::from(section.id.clone()), piece.to_owned()));
    let (face, focus) = pressable(key("fold"), named("channelList.collapse", cx), window, cx);
    let chevron = icons::CHEVRON_DOWN.size(px(16.0)).turn(if open { 0.0 } else { -90.0 });
    // the icon gives its place to the chevron while the head is pointed at
    let icon = section.icon.filter(|_| open && !focus.visible);
    let mark = slot()
        .children(icon.map(|icon| {
            div()
                .absolute()
                .group_hover(group.clone(), |el| el.invisible())
                .child(icon.size(px(16.0)))
        }))
        .child(
            div()
                .when(icon.is_some(), |el| {
                    el.invisible().group_hover(group.clone(), |el| el.visible())
                })
                .child(chevron),
        );
    let fold = shape(face, t)
        .flex_1()
        .aria_expanded(open)
        .weight(t, Weight::Medium)
        .text_color(muted)
        .hover(|el| el.text_color(ink))
        .child(mark)
        .child(div().min_w_0().truncate().child(section.title.clone()))
        .when(focus.visible, |el| el.child(ring(focus_outline(t), radius, px(0.0))))
        .on_click(move |_, window, cx| folds(window, cx));
    let add = section.add.clone().map(|add| {
        let name = named("channelList.add", cx);
        let (face, focus) = pressable(key("add"), name.clone(), window, cx);
        let hover = t.color("hover");
        let face = face
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .rounded(radius)
            .text_color(muted)
            // under a finger there is no pointing at the head first
            .when(!focus.visible && !t.phone, |el| {
                el.opacity(0.0).group_hover(group.clone(), |el| el.opacity(1.0))
            })
            .hover(|el| el.bg(hover).text_color(ink))
            .child(icons::PLUS.size(px(14.0)))
            .when(focus.visible, |el| el.child(ring(focus_outline(t), radius, px(0.0))))
            .on_click(move |_, window, cx| add(window, cx));
        Tooltip::new(name).on(key("add"), focus.visible, face, window, cx)
    });
    row().group(group).gap(px(4.0)).child(fold).children(add)
}

/// Entries in the reader's order, each dragged as a whole.
fn sorted(
    section: &SharedString,
    entries: &[&ChannelEntry],
    moves: Moves,
    own: &Entity<Own>,
    rows: &Rows,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let named = entries.iter().map(|entry| (entry.id.clone(), entry.label.clone()));
    let tell = moves.clone();
    let sorting =
        Sorting::new(section.clone(), named, window, cx).on_move(move |moved, window, cx| tell(moved, window, cx));
    // its own keys are the plain arrows, which here go nowhere: it hears of no focus
    let none = cx.focus_handle();
    let count = entries.len();
    let mut drawn: Vec<AnyElement> = Vec::new();
    for at in sorting.order(cx) {
        let entry = entries[at];
        let (moves, own, id, label) = (moves.clone(), own.clone(), entry.id.clone(), entry.label.clone());
        let step = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let stroke = &event.keystroke;
            let Some(to) = stepped(&stroke.key, at, count).filter(|_| stroke.modifiers.alt) else {
                return;
            };
            cx.stop_propagation();
            let id = id.clone();
            moves(&Moved { id, from: at, to }, window, cx);
            let args = [
                ("entry", (&label).into()),
                ("place", (to + 1).into()),
                ("count", count.into()),
            ];
            let said = phrase(cx, "channelList.moved", &args);
            own.update(cx, |own, cx| {
                own.said = said;
                cx.notify();
            });
        };
        let face = rows.entry(entry, window, cx).on_key_down(step);
        let face = sorting.handle(at, face, &none).cursor_pointer();
        let moving = sorting.moving(at, cx);
        let item = div().w_full().when(moving, |el| el.opacity(0.4)).child(face);
        drawn.push(sorting.item(at, item).into_any_element());
    }
    sorting.area(col().gap(px(1.0)).children(drawn), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(shown: Vec<&ChannelEntry>) -> Vec<&str> {
        shown.iter().map(|entry| entry.id.as_ref()).collect()
    }

    #[test]
    fn a_folded_section_shows_its_open_entry_and_those_that_name_the_reader() {
        let entries = [
            ChannelEntry::channel("a", "harbor"),
            ChannelEntry::channel("b", "Design").mentions(2),
            ChannelEntry::channel("c", "general").unread(true),
        ];
        let active = SharedString::from("a");
        assert_eq!(ids(shown(&entries, "", true, None)), ["a", "b", "c"]);
        assert_eq!(ids(shown(&entries, "", false, Some(&active))), ["a", "b"]);
        assert_eq!(ids(shown(&entries, "", false, None)), ["b"]);
        assert_eq!(ids(shown(&entries, "des", false, None)), ["b"]);
    }

    #[test]
    fn an_entry_steps_no_further_than_its_section() {
        assert_eq!(stepped("up", 0, 3), None);
        assert_eq!(stepped("up", 2, 3), Some(1));
        assert_eq!(stepped("down", 1, 3), Some(2));
        assert_eq!(stepped("down", 2, 3), None);
        assert_eq!(stepped("left", 1, 3), None);
    }
}
