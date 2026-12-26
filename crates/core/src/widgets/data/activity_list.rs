//! Activity list (sokkel-ui `ActivityList`): the events that occurred while the person was away. The newest one is
//! first. A bell opens the list from a top bar.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ClickEvent, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    Pixels, Role, SharedString, Style, Window, div, point, prelude::*, px, relative, size,
};

use super::departure_board::rows_that_fit;
use crate::widgets::button::Click;
use crate::widgets::values::Change;
use crate::{
    Align, Button, ControlSize, Icon, IconButton, Place, Popover, Side, TextExt, TextRole, Tokens, Weight, col, icons,
    phrase, popup_surface, row, scroll_area, tokens, word,
};

/// The tone of an event, shown by the color of its icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivityTone {
    Critical,
    Warning,
    Info,
    Good,
    #[default]
    Quiet,
}

impl ActivityTone {
    fn ink(self) -> &'static str {
        match self {
            Self::Critical => "critical-ink",
            Self::Warning => "warning-ink",
            Self::Info => "info-ink",
            Self::Good => "good-ink",
            Self::Quiet => "muted-foreground",
        }
    }
}

/// One event: what happened, when, its tone, and the one action on it.
#[derive(Clone)]
pub struct ActivityItem {
    id: SharedString,
    text: SharedString,
    when: SharedString,
    group: Option<SharedString>,
    icon: Option<Icon>,
    tone: ActivityTone,
    unread: bool,
    action: Option<Act>,
}

/// The one way to act on an item: a button, or a link to the item's own page.
#[derive(Clone)]
struct Act {
    label: SharedString,
    click: Option<Click>,
    href: Option<SharedString>,
}

impl ActivityItem {
    /// `when` is the time in the app's own words: `12 minutes ago`.
    pub fn new(id: impl Into<SharedString>, text: impl Into<SharedString>, when: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            when: when.into(),
            group: None,
            icon: None,
            tone: ActivityTone::Quiet,
            unread: false,
            action: None,
        }
    }

    pub fn id(&self) -> &SharedString {
        &self.id
    }

    /// The heading above the item, such as Today. Items keep their order below it.
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn tone(mut self, tone: ActivityTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }

    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(Act {
            label: label.into(),
            click: Some(Rc::new(act)),
            href: None,
        });
        self
    }

    /// The action is a link to the page of the item, in place of a button.
    pub fn link(mut self, label: impl Into<SharedString>, href: impl Into<SharedString>) -> Self {
        self.action = Some(Act {
            label: label.into(),
            click: None,
            href: Some(href.into()),
        });
        self
    }
}

/// The list of events. Unread items are stronger and have a dot, and stay until the user reads them. A screen reader
/// gets no announcement when an item arrives.
#[derive(IntoElement)]
pub struct ActivityList {
    id: ElementId,
    items: Vec<ActivityItem>,
    head: bool,
    fit: bool,
    more: usize,
    title: Option<SharedString>,
    empty: Option<SharedString>,
    read: Option<Change<SharedString>>,
    read_all: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    read_all_label: Option<SharedString>,
}

impl ActivityList {
    pub fn new(id: impl Into<ElementId>, items: impl IntoIterator<Item = ActivityItem>) -> Self {
        Self {
            id: id.into(),
            items: items.into_iter().collect(),
            head: true,
            fit: false,
            more: 0,
            title: None,
            empty: None,
            read: None,
            read_all: None,
            read_all_label: None,
        }
    }

    /// Leaves out the list's own title, unread count and Mark all read. Use it for a panel that has a head of its own.
    pub fn no_head(mut self) -> Self {
        self.head = false;
        self
    }

    /// Fills the height of its container and shows only the items that fit. The last line gives the number of the other
    /// items. Use it for a list that never scrolls, such as one on a wall screen.
    pub fn fit(mut self) -> Self {
        self.fit = true;
        self
    }

    /// The number of items that the app leaves out. The last line counts them.
    pub fn more(mut self, more: usize) -> Self {
        self.more = more;
        self
    }

    fn unread(&self) -> usize {
        self.items.iter().filter(|item| item.unread).count()
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text when there are no items.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }

    /// Called with the item when the user acts on it, so that the item counts as read.
    pub fn on_read(mut self, read: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.read = Some(Rc::new(read));
        self
    }

    pub fn on_read_all(mut self, read: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.read_all = Some(Rc::new(read));
        self
    }

    /// The words of the button for all the items, in place of Mark all read, such as Acknowledge all.
    pub fn read_all_label(mut self, label: impl Into<SharedString>) -> Self {
        self.read_all_label = Some(label.into());
        self
    }
}

fn line(item: ActivityItem, read: Option<Change<SharedString>>, t: &Tokens, cx: &App) -> impl IntoElement + use<> {
    let quiet = t.color("muted-foreground");
    let unread = item.unread.then(|| word(cx, "activity.unread"));
    let named = [Some(item.text.clone()), Some(item.when.clone()), unread];
    let named: Vec<&str> = named.iter().flatten().map(|words| words.as_ref()).collect();
    let mut spec = t.role(TextRole::Sm);
    spec.line_height = 20.0;
    let words = div()
        .w_full()
        .text_spec(t, spec)
        .when(item.unread, |el| el.weight(t, Weight::Medium))
        .child(item.text);
    let action = item.action.map(|act| {
        let id = item.id.clone();
        Button::new("action", act.label)
            .outline()
            .size(ControlSize::Xs)
            .href(act.href)
            .on_click(move |event, window, cx| {
                if let Some(click) = &act.click {
                    click(event, window, cx);
                }
                if let Some(read) = &read {
                    read(&id, window, cx);
                }
            })
    });
    row()
        .id(item.id)
        .role(Role::ListItem)
        .aria_label(named.join(", "))
        .flex_none()
        .w_full()
        .items_start()
        .gap(px(10.0))
        .p(px(8.0))
        .rounded(t.radius("control"))
        .when(item.unread, |el| el.bg(t.color("muted").opacity(0.6)))
        .children(item.icon.map(|icon| {
            div()
                .flex_none()
                .mt(px(2.0))
                .child(icon.size(px(16.0)).ink(t.color(item.tone.ink())))
        }))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(words)
                .child(div().text_role(t, TextRole::Xs).text_color(quiet).child(item.when)),
        )
        .children(action)
        .when(item.unread, |el| {
            let dot = div().size(px(8.0)).rounded_full().bg(t.color("info"));
            el.child(dot.flex_none().mt(px(8.0)))
        })
}

impl RenderOnce for ActivityList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let quiet = t.color("muted-foreground");
        let unread = self.unread();
        let head = self.head.then(|| {
            let title = self.title.unwrap_or_else(|| word(cx, "activity.title"));
            let count = (unread > 0).then(|| {
                div()
                    .code_role(&t, TextRole::Xs)
                    .text_color(quiet)
                    .child(unread.to_string())
            });
            let all = self.read_all.map(|read| {
                let label = self.read_all_label.unwrap_or_else(|| word(cx, "activity.markAllRead"));
                Button::new("read-all", label)
                    .ghost()
                    .size(ControlSize::Xs)
                    .disabled(unread == 0)
                    .on_click(move |_, window, cx| read(window, cx))
            });
            row()
                .flex_none()
                .gap(px(8.0))
                .h(t.density("panel-head"))
                .px(px(12.0))
                .border_b_1()
                .border_color(t.color("border"))
                .child(div().text_role(&t, TextRole::ColumnHead).child(title))
                .children(count)
                .child(div().flex_1())
                .children(all)
        });
        let list = col().id(self.id.clone()).w_full().min_w_0().min_h_0().children(head);
        let list = if self.fit { list.h_full() } else { list };
        if self.items.is_empty() {
            let words = self.empty.unwrap_or_else(|| word(cx, "activity.empty"));
            return list.child(
                row()
                    .justify_center()
                    .px(px(12.0))
                    .py(px(24.0))
                    .text_center()
                    .text_role(&t, TextRole::Sm)
                    .text_color(quiet)
                    .child(words),
            );
        }
        let mut group = None;
        let mut lines = Vec::new();
        for item in self.items {
            let heading = item.group.clone().filter(|_| item.group != group).map(|heading| {
                div()
                    .px(px(8.0))
                    .pt(px(10.0))
                    .pb(px(4.0))
                    .text_role(&t, TextRole::Xs)
                    .weight(&t, Weight::Medium)
                    .text_color(t.color("faint"))
                    .child(heading)
            });
            group = item.group.clone();
            // an item goes with the heading over it
            let one = col().flex_none().w_full().children(heading);
            lines.push(one.child(line(item, self.read.clone(), &t, cx)).into_any_element());
        }
        let faces = t.clone();
        let more = move |count: usize, cx: &App| {
            div()
                .flex_none()
                .px(px(8.0))
                .py(px(6.0))
                .text_role(&faces, TextRole::Xs)
                .text_color(quiet)
                .child(phrase(cx, "activity.more", &[("count", count.into())]))
                .into_any_element()
        };
        let said = phrase(cx, "activity.bell", &[("unread", unread.into())]);
        if self.fit {
            let rows = Fitted {
                rows: lines,
                more: self.more,
                line: Box::new(more),
                shown: Vec::new(),
            };
            let area = div().id("rows").role(Role::List).aria_label(said);
            return list.child(area.flex_1().min_h_0().p(px(4.0)).child(rows));
        }
        let left_out = (self.more > 0).then(|| more(self.more, cx));
        let rows = scroll_area((self.id, "rows"), window, cx, |area| {
            area.role(Role::List)
                .aria_label(said)
                .p(px(4.0))
                .children(lines)
                .children(left_out)
        });
        list.child(rows.flex_1())
    }
}

type MoreLine = Box<dyn Fn(usize, &App) -> AnyElement>;

/// As many of the rows as fit the height it is given, and under them the line that counts the rest.
struct Fitted {
    rows: Vec<AnyElement>,
    /// How many are left out already.
    more: usize,
    line: MoreLine,
    shown: Vec<AnyElement>,
}

impl Element for Fitted {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            size: size(relative(1.0).into(), relative(1.0).into()),
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let space = size(AvailableSpace::Definite(bounds.size.width), AvailableSpace::MinContent);
        let tall =
            |row: &mut AnyElement, window: &mut Window, cx: &mut App| row.layout_as_root(space, window, cx).height;
        let mut rows = std::mem::take(&mut self.rows);
        let mut heights = Vec::with_capacity(rows.len());
        for row in &mut rows {
            heights.push(f32::from(tall(row, window, cx)));
        }
        let mut last = (self.line)(rows.len() + self.more, cx);
        let last = tall(&mut last, window, cx);
        let shown = rows_that_fit(&heights, bounds.size.height.into(), last.into(), self.more);
        let hidden = rows.len() - shown + self.more;
        rows.truncate(shown);
        if hidden > 0 {
            let mut line = (self.line)(hidden, cx);
            tall(&mut line, window, cx);
            rows.push(line);
            heights.insert(shown, last.into());
        }
        let mut top = bounds.top();
        for (row, height) in rows.iter_mut().zip(heights) {
            row.prepaint_at(point(bounds.left(), top), window, cx);
            top += px(height);
        }
        self.shown = rows;
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in &mut self.shown {
            row.paint(window, cx);
        }
    }
}

/// The bell for a top bar, with the number of unread items on it.
#[derive(IntoElement)]
pub struct ActivityButton {
    id: ElementId,
    unread: usize,
    menu: Option<bool>,
    click: Option<Click>,
}

impl ActivityButton {
    pub fn new(id: impl Into<ElementId>, unread: usize) -> Self {
        Self {
            id: id.into(),
            unread,
            menu: None,
            click: None,
        }
    }

    /// The bell opens something of the app's own. `open` tells if that is open now.
    pub fn menu(mut self, open: bool) -> Self {
        self.menu = Some(open);
        self
    }

    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(click));
        self
    }
}

impl RenderOnce for ActivityButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let name = phrase(cx, "activity.bell", &[("unread", self.unread.into())]);
        let mut bell = IconButton::new(self.id, icons::BELL, name);
        if let Some(open) = self.menu {
            bell = bell.menu(open);
        }
        if let Some(click) = self.click {
            bell = bell.on_click(move |event, window, cx| click(event, window, cx));
        }
        let count = (self.unread > 0).then(|| {
            row()
                .absolute()
                .top(px(-4.0))
                .right(px(-4.0))
                .justify_center()
                .h(px(20.0))
                .min_w(px(20.0))
                .px(px(4.0))
                .rounded(t.length("radius-mini"))
                .bg(t.color("critical"))
                .text_color(t.color("critical-foreground"))
                .text_role(&t, TextRole::Xs)
                .weight(&t, Weight::Semibold)
                .tabular()
                .child(match self.unread {
                    100.. => "99+".to_owned(),
                    count => count.to_string(),
                })
        });
        div().relative().flex_none().child(bell).children(count)
    }
}

/// The bell with the list that it opens, for a top bar.
#[derive(IntoElement)]
pub struct ActivityMenu {
    id: ElementId,
    list: ActivityList,
    open: Option<bool>,
    default_open: bool,
    change: Option<Change<bool>>,
}

impl ActivityMenu {
    pub fn new(id: impl Into<ElementId>, list: ActivityList) -> Self {
        Self {
            id: id.into(),
            list,
            open: None,
            default_open: false,
            change: None,
        }
    }

    /// Whether the list is open, when the app controls it. Without this, the component controls it itself.
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for ActivityMenu {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let list = self.list;
        let unread = list.unread();
        Popover::new(self.id)
            .place(Place::new(Side::Bottom, Align::End).gap(px(8.0)))
            .default_open(self.default_open)
            .when_some(self.open, |p, open| p.open(open))
            .when_some(self.change, |p, change| {
                p.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .trigger(move |handle, _, cx| {
                ActivityButton::new("bell", unread)
                    .menu(handle.is_open(cx))
                    .on_click(handle.toggles())
            })
            .content(move |_, room, window, cx| {
                let t = tokens(window, cx);
                let title = list.title.clone().unwrap_or_else(|| word(cx, "activity.title"));
                popup_surface(&t)
                    .id("activity")
                    .role(Role::Dialog)
                    .aria_label(title)
                    .w(px(384.0).min(room.window.width - px(32.0)))
                    .max_h(px(512.0).min(room.window.height - px(96.0)))
                    .overflow_hidden()
                    .child(list)
            })
    }
}
