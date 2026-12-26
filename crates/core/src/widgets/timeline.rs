//! Timeline (sokkel-ui `Timeline`): events in the order of their times, along a line. The mark of each event has the
//! color of the state after it.

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::{Icon, TextExt, TextRole, col, dot, live, row, status_look, tokens};

/// One event.
pub struct TimelineEvent {
    id: ElementId,
    title: AnyElement,
    at: Option<AnyElement>,
    detail: Option<AnyElement>,
    content: Option<AnyElement>,
    tone: SharedString,
    icon: Option<Icon>,
    turning: bool,
}

impl TimelineEvent {
    pub fn new(id: impl Into<ElementId>, title: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            title: title.into_any_element(),
            at: None,
            detail: None,
            content: None,
            tone: "neutral".into(),
            icon: None,
            turning: false,
        }
    }

    /// The time of the event, as the user reads it: `14:02:11`, or a [`crate::RelativeTime`].
    pub fn at(mut self, at: impl IntoElement) -> Self {
        self.at = Some(at.into_any_element());
        self
    }

    /// A muted line below the title.
    pub fn detail(mut self, detail: impl IntoElement) -> Self {
        self.detail = Some(detail.into_any_element());
        self
    }

    /// Content below the event at full size, such as an answer or a card.
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// The state after the event, by its name in the status map.
    pub fn tone(mut self, status: impl Into<SharedString>) -> Self {
        self.tone = status.into();
        self
    }

    /// An icon in place of the dot.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Turns the icon while the event is in progress.
    pub fn turning(mut self, turning: bool) -> Self {
        self.turning = turning;
        self
    }
}

#[derive(IntoElement)]
pub struct Timeline {
    id: ElementId,
    events: Vec<TimelineEvent>,
}

impl Timeline {
    pub fn new(id: impl Into<ElementId>, events: impl IntoIterator<Item = TimelineEvent>) -> Self {
        Self {
            id: id.into(),
            events: events.into_iter().collect(),
        }
    }
}

impl RenderOnce for Timeline {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let first = px(t.role(TextRole::Body).line_height);
        let last = self.events.len().saturating_sub(1);
        let events = self.events.into_iter().enumerate().map(|(nth, event)| {
            let neutral = event.tone == "neutral";
            let look = status_look(&event.tone, cx);
            let ink = look.color.color(&t);
            let mark = match event.icon {
                Some(icon) => {
                    let icon = icon.size(px(16.0)).ink(if neutral { muted } else { ink });
                    match event.turning {
                        true => icon.spin("turning").into_any_element(),
                        false => icon.into_any_element(),
                    }
                }
                None if event.tone == "running" => live("live", dot(px(8.0), ink)).into_any_element(),
                None => dot(px(8.0), ink).into_any_element(),
            };
            div()
                .id(event.id)
                .role(Role::ListItem)
                .relative()
                .flex()
                .items_start()
                .gap(px(12.0))
                .when(nth < last, |item| {
                    item.pb(px(16.0)).child(
                        div()
                            .absolute()
                            .top(px(20.0))
                            .bottom(px(4.0))
                            .left(px(7.5))
                            .w(px(1.0))
                            .bg(t.color("border")),
                    )
                })
                .child(
                    row()
                        .flex_none()
                        .justify_center()
                        .mt(px(2.0))
                        .size(px(16.0))
                        .child(mark),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(12.0))
                                .child(div().flex_1().min_w_0().child(event.title))
                                .children(event.at.map(|at| {
                                    // on the title's first line, however many it takes
                                    div()
                                        .flex()
                                        .flex_none()
                                        .items_end()
                                        .h(first)
                                        .text_role(&t, TextRole::Help)
                                        .text_color(muted)
                                        .tabular()
                                        .child(at)
                                })),
                        )
                        .children(
                            event
                                .detail
                                .map(|detail| div().text_role(&t, TextRole::Help).text_color(muted).child(detail)),
                        )
                        .children(event.content.map(|content| div().mt(px(6.0)).min_w_0().child(content))),
                )
        });
        col()
            .id(self.id)
            .role(Role::List)
            .w_full()
            .text_role(&t, TextRole::Body)
            .children(events)
    }
}
