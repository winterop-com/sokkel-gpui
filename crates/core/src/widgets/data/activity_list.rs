//! Activity list (sokkel-ui `ActivityList`): what happened while the person was away, newest first.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::button::Click;
use crate::widgets::values::Change;
use crate::{
    Button, ControlSize, Icon, TextExt, TextRole, Tokens, Weight, col, phrase, row, scroll_area, tokens, word,
};

/// How a thing that happened reads, by the ink of its icon.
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

/// One thing that happened: what, when, how it reads, and the one way to act on it.
#[derive(Clone)]
pub struct ActivityItem {
    id: SharedString,
    text: SharedString,
    when: SharedString,
    group: Option<SharedString>,
    icon: Option<Icon>,
    tone: ActivityTone,
    unread: bool,
    action: Option<(SharedString, Click)>,
}

impl ActivityItem {
    /// `when` as the app says it: `12 minutes ago`.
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

    /// The heading it is listed under, such as Today; items keep their order within it.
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
        act: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(act)));
        self
    }
}

/// The unread items are drawn stronger, with a dot, and stay until they are read. Items that
/// arrive are not announced.
#[derive(IntoElement)]
pub struct ActivityList {
    id: ElementId,
    items: Vec<ActivityItem>,
    head: bool,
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
            title: None,
            empty: None,
            read: None,
            read_all: None,
            read_all_label: None,
        }
    }

    /// Without its own title, unread count and Mark all read, for a panel whose head says what it
    /// holds.
    pub fn no_head(mut self) -> Self {
        self.head = false;
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Said while there are no items.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }

    /// Hears the item that was acted on, which so counts as read.
    pub fn on_read(mut self, read: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.read = Some(Rc::new(read));
        self
    }

    pub fn on_read_all(mut self, read: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.read_all = Some(Rc::new(read));
        self
    }

    /// What the button for all of them says in place of Mark all read, such as Acknowledge all.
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
    let action = item.action.map(|(label, act)| {
        let id = item.id.clone();
        Button::new("action", label)
            .outline()
            .size(ControlSize::Xs)
            .on_click(move |event, window, cx| {
                act(event, window, cx);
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
        let unread = self.items.iter().filter(|item| item.unread).count();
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
            if item.group.is_some() && item.group != group {
                let heading = item.group.clone().unwrap_or_default();
                lines.push(
                    div()
                        .flex_none()
                        .px(px(8.0))
                        .pt(px(10.0))
                        .pb(px(4.0))
                        .text_role(&t, TextRole::Xs)
                        .weight(&t, Weight::Medium)
                        .text_color(t.color("faint"))
                        .child(heading)
                        .into_any_element(),
                );
            }
            group = item.group.clone();
            lines.push(line(item, self.read.clone(), &t, cx).into_any_element());
        }
        let said = phrase(cx, "activity.bell", &[("unread", unread.into())]);
        let rows = scroll_area((self.id, "rows"), window, cx, |area| {
            area.role(Role::List).aria_label(said).p(px(4.0)).children(lines)
        });
        list.child(rows.flex_1())
    }
}
