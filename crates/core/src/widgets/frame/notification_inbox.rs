//! Notification inbox (sokkel-design `parts/notification-inbox`): a bell with the number of unread notices, and the
//! list of notices that it opens.

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, FocusHandle, Role, SharedString, Window, div, prelude::*, px};

use super::{count_badge, keep_focus, pressable};
use crate::widgets::{button::Click, values::Change};
use crate::{
    Align, Button, ControlSize, IconButton, Paint, PaintExt, Place, Popover, Side, StatusColor, TextExt, TextRole,
    Tokens, Weight, col, dot, icons, phrase, popup_surface, ring, row, scroll_area, tokens, word,
};

/// A message from the app to the user.
#[derive(Clone)]
pub struct Notice {
    id: SharedString,
    title: SharedString,
    when: SharedString,
    line: Option<SharedString>,
    tone: StatusColor,
    unread: bool,
}

impl Notice {
    /// `when` is the time of the notice, in the app's own words.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>, when: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            when: when.into(),
            line: None,
            tone: StatusColor::Neutral,
            unread: false,
        }
    }

    pub fn line(mut self, line: impl Into<SharedString>) -> Self {
        self.line = Some(line.into());
        self
    }

    /// Good, warning or critical. The default is neutral.
    pub fn tone(mut self, tone: StatusColor) -> Self {
        self.tone = tone;
        self
    }

    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }
}

#[derive(IntoElement)]
pub struct NotificationInbox {
    id: ElementId,
    notices: Vec<Notice>,
    opens: Option<Change<SharedString>>,
    mark: Option<Click>,
    open: Option<bool>,
    default_open: bool,
    change: Option<Change<bool>>,
}

impl NotificationInbox {
    pub fn new(id: impl Into<ElementId>, notices: impl IntoIterator<Item = Notice>) -> Self {
        Self {
            id: id.into(),
            notices: notices.into_iter().collect(),
            opens: None,
            mark: None,
            open: None,
            default_open: false,
            change: None,
        }
    }

    /// Makes each notice a button. The app must open the subject of the notice and mark the notice as read.
    pub fn on_open(mut self, open: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.opens = Some(Rc::new(open));
        self
    }

    pub fn on_mark_all_read(mut self, mark: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.mark = Some(Rc::new(mark));
        self
    }

    /// Whether the list is open, when the app controls it. Without it, the inbox controls this itself.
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

impl RenderOnce for NotificationInbox {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let unread = self.notices.iter().filter(|notice| notice.unread).count();
        let (notices, opens, mark) = (self.notices, self.opens, self.mark);
        let popover = Popover::new("notices")
            .place(Place::new(Side::Bottom, Align::End))
            .default_open(self.default_open)
            .when_some(self.open, |p, open| p.open(open))
            .when_some(self.change, |p, change| {
                p.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .trigger(move |handle, window, cx| {
                let t = tokens(window, cx);
                let name = phrase(cx, "notificationInbox.bell", &[("count", unread.into())]);
                let paint = Paint {
                    ground: Some(t.color("critical")),
                    ink: Some(t.color("critical-foreground")),
                    ..Default::default()
                };
                let count =
                    (unread > 0).then(|| count_badge(unread, paint, &t).absolute().top(px(-2.0)).right(px(-2.0)));
                div()
                    .relative()
                    .flex_none()
                    .child(
                        IconButton::new("bell", icons::BELL, name)
                            .menu(handle.is_open(cx))
                            .on_click(handle.toggles()),
                    )
                    .children(count)
            })
            .content(move |handle, _, window, cx| {
                panel(&handle.focus_handle(cx), notices, unread, opens, mark, window, cx)
            });
        div().id(self.id).flex_none().child(popover)
    }
}

fn panel(
    within: &FocusHandle,
    notices: Vec<Notice>,
    unread: usize,
    opens: Option<Change<SharedString>>,
    mark: Option<Click>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let muted = t.color("muted-foreground");
    let title = word(cx, "notificationInbox.title");
    let head = row()
        .flex_none()
        .justify_between()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .border_b_1()
        .border_color(t.color("border"))
        .child(
            div()
                .text_role(&t, TextRole::Sm)
                .weight(&t, Weight::Medium)
                .child(title.clone()),
        )
        .children(mark.filter(|_| unread > 0).map(|mark| {
            Button::new("mark-all", word(cx, "notificationInbox.markAllRead"))
                .ghost()
                .size(ControlSize::Xs)
                .on_click(move |event, window, cx| mark(event, window, cx))
        }));
    let body = if notices.is_empty() {
        col()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(32.0))
            .text_role(&t, TextRole::Sm)
            .text_color(muted)
            .child(icons::BELL_OFF.size(px(20.0)))
            .child(word(cx, "notificationInbox.empty"))
            .into_any_element()
    } else {
        let rows: Vec<_> = notices
            .into_iter()
            .map(|notice| draw(notice, opens.clone(), &t, window, cx).into_any_element())
            .collect();
        scroll_area("list", window, cx, |area| area.p(px(4.0)).children(rows))
            .max_h(px(384.0))
            .into_any_element()
    };
    // the button that marks them all goes with the last unread one
    keep_focus("kept", within, within, window, cx);
    popup_surface(&t)
        .id("inbox")
        .role(Role::Dialog)
        .aria_label(title)
        .w(px(320.0))
        .overflow_hidden()
        .child(head)
        .child(body)
}

fn draw(
    notice: Notice,
    opens: Option<Change<SharedString>>,
    t: &Rc<Tokens>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let paint = |state: &str| t.paint(&format!("notification-inbox.base.{state}.notice"));
    let muted = t.color("muted-foreground");
    let tone = match notice.tone {
        StatusColor::Neutral => t.color_at("muted-foreground", 0.5),
        tone => tone.color(t),
    };
    let radius = t.radius("control");
    let name = match notice.unread {
        true => SharedString::from(format!("{}: {}", word(cx, "notificationInbox.unread"), notice.title)),
        false => notice.title.clone(),
    };
    let id = ElementId::from((ElementId::from("notice"), notice.id.clone()));
    let (face, visible) = match opens {
        Some(open) => {
            let (face, focus) = pressable(id, name, window, cx);
            let own = notice.id.clone();
            let face = face
                .hover(|f| f.paint(paint("hover")))
                .on_click(move |_, window, cx| open(&own, window, cx));
            (face, focus.visible)
        }
        None => (div().id(id).role(Role::ListItem).aria_label(name).relative(), false),
    };
    let outline = paint("focus").outline.unwrap_or_else(|| crate::focus_outline(t));
    // the notices stand edge to edge in a scroller, which would cut a ring outside them
    let inside = crate::Outline {
        offset: -(outline.offset + outline.width),
        ..outline
    };
    face.flex()
        .items_start()
        .gap(px(10.0))
        .px(px(10.0))
        .py(px(8.0))
        .rounded(radius)
        .when(notice.unread, |f| f.paint(paint("unread")))
        .child(dot(px(8.0), tone).mt(px(6.0)))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(
                    div()
                        .text_role(t, TextRole::Sm)
                        .when(notice.unread, |title| title.weight(t, Weight::Medium))
                        .when(!notice.unread, |title| title.text_color(t.color_at("foreground", 0.9)))
                        .child(notice.title),
                )
                .children(
                    notice
                        .line
                        .map(|line| div().text_role(t, TextRole::Xs).text_color(muted).child(line)),
                )
                .child(div().text_role(t, TextRole::TwoXs).text_color(muted).child(notice.when)),
        )
        .when(notice.unread, |f| f.child(dot(px(8.0), t.color("primary")).mt(px(6.0))))
        .when(visible, |f| f.child(ring(inside, radius, px(0.0))))
}
