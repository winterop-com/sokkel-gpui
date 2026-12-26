//! Message row (sokkel-ui `MessageRow`): one message, or one conversation, in a list.

use std::rc::Rc;

use gpui::{App, ClickEvent, Div, ElementId, Hsla, Pixels, Role, SharedString, Stateful, Window, div, prelude::*, px};

use super::{DragData, DragGrip, DragPreview};
use crate::widgets::button::Click;
use crate::{
    Checkbox, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, col, dot, focus, focus_outline, icons,
    literal_ranges, marked_text, own_width, phrase, probe, ring, row, tokens, word,
};

/// The space that a row uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MessageRowDensity {
    /// The sender, the subject and the text each have a line.
    #[default]
    Comfortable,
    /// All of the content is on one line.
    Compact,
}

/// A label on a message.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageLabel {
    label: SharedString,
    color: Option<Hsla>,
}

impl MessageLabel {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            color: None,
        }
    }

    /// The color of its dot.
    pub fn color(mut self, color: impl Into<Option<Hsla>>) -> Self {
        self.color = color.into();
        self
    }
}

type Toggle = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// The sender of a message, its subject, a line of its text and its time. Marks show if it is unread, has a star or has
/// attached files, and the number of messages in its thread. The checkbox and the star show only if the app gives their
/// actions.
#[derive(IntoElement)]
pub struct MessageRow {
    id: ElementId,
    from: SharedString,
    subject: SharedString,
    time: SharedString,
    snippet: Option<SharedString>,
    unread: bool,
    starred: bool,
    attachment: bool,
    count: usize,
    labels: Vec<MessageLabel>,
    open: bool,
    checked: bool,
    check: Option<Toggle>,
    star: Option<Toggle>,
    press: Option<Click>,
    highlight: SharedString,
    drag: Option<DragData>,
    density: MessageRowDensity,
}

impl MessageRow {
    /// `time` is the time of the message, as the user reads it: `09:42`, `Yesterday`, `Nov 3`.
    pub fn new(
        id: impl Into<ElementId>,
        from: impl Into<SharedString>,
        subject: impl Into<SharedString>,
        time: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            from: from.into(),
            subject: subject.into(),
            time: time.into(),
            snippet: None,
            unread: false,
            starred: false,
            attachment: false,
            count: 1,
            labels: Vec::new(),
            open: false,
            checked: false,
            check: None,
            star: None,
            press: None,
            highlight: SharedString::default(),
            drag: None,
            density: MessageRowDensity::default(),
        }
    }

    /// The start of the text, on one line.
    pub fn snippet(mut self, snippet: impl Into<SharedString>) -> Self {
        self.snippet = Some(snippet.into());
        self
    }

    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }

    pub fn starred(mut self, starred: bool) -> Self {
        self.starred = starred;
        self
    }

    /// Whether the message has attached files.
    pub fn attachment(mut self, attachment: bool) -> Self {
        self.attachment = attachment;
        self
    }

    /// The number of messages in the thread. It shows from two.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    pub fn labels(mut self, labels: impl IntoIterator<Item = MessageLabel>) -> Self {
        self.labels = labels.into_iter().collect();
        self
    }

    /// The message shows in the reading pane.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn on_check(mut self, check: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.check = Some(Rc::new(check));
        self
    }

    pub fn on_star(mut self, star: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.star = Some(Rc::new(star));
        self
    }

    pub fn on_open(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(open));
        self
    }

    /// Marks these words in all places, and starts the text a short distance before the first of them.
    pub fn highlight(mut self, words: impl Into<SharedString>) -> Self {
        self.highlight = words.into();
        self
    }

    /// The data that the user can drag from the row to another place on the page, such as a folder in the rail.
    pub fn drag(mut self, drag: impl Into<Option<DragData>>) -> Self {
        self.drag = drag.into();
        self
    }

    pub fn density(mut self, density: MessageRowDensity) -> Self {
        self.density = density;
        self
    }

    fn gutter(&self) -> bool {
        self.check.is_some() || self.star.is_some()
    }

    /// The checkbox and the star, under each other or side by side.
    fn marks(&self, t: &Tokens, window: &mut Window, cx: &mut App) -> Option<Div> {
        if !self.gutter() {
            return None;
        }
        let check = self.check.clone().map(|check| {
            let name = phrase(cx, "messageRow.select", &[("from", (&self.from).into())]);
            Checkbox::new("check", name)
                .checked(self.checked)
                .on_change(move |on, window, cx| check(on, window, cx))
        });
        let star = self.star.clone().map(|star| self.star(star, t, window, cx));
        Some(match self.density {
            MessageRowDensity::Compact => row().flex_none().gap(px(8.0)).children(check).children(star),
            MessageRowDensity::Comfortable => col()
                .flex_none()
                .items_center()
                .gap(px(10.0))
                .pt(px(12.0))
                .pb(px(10.0))
                .children(check)
                .children(star),
        })
    }

    fn star(&self, star: Toggle, t: &Tokens, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let own = focus("star", window, cx);
        let on = self.starred;
        let name = word(cx, if on { "messageRow.unstar" } else { "messageRow.star" });
        let (icon, ink) = match on {
            true => (icons::STAR.filled(), t.color("warning")),
            false => (icons::STAR, t.color("faint")),
        };
        let lit = if on { ink } else { t.color("foreground") };
        let radius = t.length("radius-sm");
        let face = row()
            .relative()
            .flex_none()
            .size(px(16.0))
            .justify_center()
            .rounded(radius)
            .text_color(ink)
            .hover(|el| el.text_color(lit))
            .child(icon.size(px(16.0)))
            .when(own.visible, |el| el.child(ring(focus_outline(t), radius, px(0.0))));
        let act: Click = Rc::new(move |_, window, cx| star(&!on, window, cx));
        let reach = super::finger(t, px(16.0), px(6.0), &act);
        let face = super::press(face, "star", Role::Button, name.clone(), &own, act)
            .aria_toggled(on.into())
            .children(reach);
        Tooltip::new(name).on("star", own.visible, face, window, cx)
    }

    fn who(&self, t: &Tokens, window: &mut Window, cx: &mut App) -> Vec<gpui::AnyElement> {
        let mut parts = Vec::new();
        if self.unread {
            parts.push(dot(px(8.0), t.color("primary")).into_any_element());
        }
        let from = marked_text(self.from.clone(), &self.highlight, t);
        parts.push(
            self.strong(div().min_w_0().truncate(), t)
                .child(from)
                .into_any_element(),
        );
        if self.count > 1 {
            let count = div()
                .id("thread")
                .flex_none()
                .text_role(t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .tabular()
                .child(self.count.to_string());
            let said = phrase(cx, "messageRow.thread", &[("count", self.count.into())]);
            parts.push(
                Tooltip::new(said)
                    .on("thread", false, count, window, cx)
                    .into_any_element(),
            );
        }
        parts
    }

    fn strong(&self, words: Div, t: &Tokens) -> Div {
        words
            .text_color(t.color("foreground"))
            .when(self.unread, |el| el.weight(t, Weight::Semibold))
    }

    fn time(&self, t: &Tokens) -> Div {
        row()
            .flex_none()
            .ml_auto()
            .pl(px(8.0))
            .gap(px(6.0))
            .text_role(t, TextRole::Xs)
            .text_color(t.color("muted-foreground"))
            .tabular()
            .when(self.attachment, |el| el.child(icons::PAPERCLIP.size(px(14.0))))
            .when(!self.gutter() && self.starred, |el| {
                el.child(icons::STAR.filled().size(px(14.0)).ink(t.color("warning")))
            })
            .child(
                div()
                    .when(self.unread, |el| {
                        el.weight(t, Weight::Medium).text_color(t.color("foreground"))
                    })
                    .child(self.time.clone()),
            )
    }

    fn chips(&self, t: &Tokens) -> impl Iterator<Item = Div> {
        self.labels.iter().map(|label| {
            row()
                .flex_none()
                .h(px(20.0))
                .gap(px(4.0))
                .px(px(6.0))
                .corner(t, "chip")
                .border_1()
                .border_color(t.color("border"))
                .text_role(t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .child(dot(px(6.0), label.color.unwrap_or(t.color("faint"))))
                .child(label.label.clone())
        })
    }

    /// The lines of a row that has room for them.
    fn lines(&self, t: &Tokens, window: &mut Window, cx: &mut App) -> Div {
        let line = || row().w_full().min_w_0().gap(px(8.0));
        let subject = marked_text(self.subject.clone(), &self.highlight, t);
        col()
            .gap(px(2.0))
            .child(line().children(self.who(t, window, cx)).child(self.time(t)))
            .child(
                line()
                    .child(self.strong(div().min_w_0().truncate(), t).child(subject))
                    .children(self.chips(t)),
            )
            .children(self.text(t).map(|text| div().w_full().truncate().child(text)))
    }

    /// All of it on one line, in a row `room` wide.
    fn line(&self, room: Option<Pixels>, t: &Tokens, window: &mut Window, cx: &mut App) -> Div {
        let wide = room.is_none_or(|room| room >= px(512.0));
        let subject = marked_text(self.subject.clone(), &self.highlight, t);
        row()
            .gap(px(8.0))
            .child(
                row()
                    .flex_none()
                    .w(px(if wide { 160.0 } else { 112.0 }))
                    .gap(px(8.0))
                    .children(self.who(t, window, cx)),
            )
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(self.strong(div().flex_none().max_w_full().truncate(), t).child(subject))
                    .children(self.text(t).map(|text| {
                        row()
                            .flex_1()
                            .min_w_0()
                            .text_color(t.color("muted-foreground"))
                            .child(div().flex_none().px(px(4.0)).child("\u{2013}"))
                            .child(div().min_w_0().truncate().child(text))
                    })),
            )
            .when(wide, |line| line.children(self.chips(t)))
            .child(self.time(t))
    }

    fn text(&self, t: &Tokens) -> Option<Div> {
        let text = excerpt(self.snippet.as_ref()?, &self.highlight);
        Some(
            div()
                .text_color(t.color("muted-foreground"))
                .child(marked_text(text, &self.highlight, t)),
        )
    }
}

/// How many letters stand before the first match.
const LEAD: usize = 24;

/// `text` from a few words before the first match on, so one deep in a long text is seen.
fn excerpt(text: &SharedString, term: &str) -> SharedString {
    let Some(found) = literal_ranges(text, term).first().map(|range| range.start) else {
        return text.clone();
    };
    let Some((lead, _)) = text[..found]
        .char_indices()
        .rev()
        .nth(LEAD - 1)
        .filter(|(at, _)| *at > 0)
    else {
        return text.clone();
    };
    let next = text[lead..].chars().next().map_or(0, char::len_utf8);
    let from = text[..lead + next].rfind(' ').map_or(lead, |space| space + 1);
    format!("\u{2026}{}", &text[from..]).into()
}

impl RenderOnce for MessageRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.draw(window, cx))
    }
}

impl MessageRow {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let compact = self.density == MessageRowDensity::Compact;
        let (room, ruler) = own_width((self.id.clone(), "row"), window, cx);
        let lifted = window.use_keyed_state((self.id.clone(), "lifted"), cx, |_, _| false);
        let away = *lifted.read(cx) && cx.has_active_drag();
        let group = SharedString::from(format!("message/{}", self.id));

        let grip = self.drag.clone().map(|drag| {
            let name = phrase(cx, "messageRow.drag", &[("subject", (&self.subject).into())]);
            let lifted = lifted.clone();
            let grip = DragGrip::new("grip", name, drag)
                .on_hover(group.clone())
                .on_lift(move |_, _, cx| lifted.update(cx, |lifted, _| *lifted = true));
            row().flex_none().mr(px(-6.0)).child(grip)
        });
        let own = focus("open", window, cx);
        let text = if compact {
            self.line(room.map(|room| room - px(24.0)), &t, window, cx)
        } else {
            self.lines(&t, window, cx)
        };
        let button = div()
            .id("open")
            .flex_1()
            .min_w_0()
            .py(px(if compact { 6.0 } else { 10.0 }))
            .child(
                text.relative()
                    .min_w_0()
                    .when(own.visible, |el| {
                        el.child(ring(focus_outline(&t), t.length("radius-sm"), px(0.0)))
                    })
                    .child(probe(self.subject.clone())),
            )
            .when_some(self.press.clone(), |el, open| {
                let said = [self.unread.then(|| word(cx, "messageRow.unread"))]
                    .into_iter()
                    .flatten()
                    .chain([self.from.clone(), self.subject.clone(), self.time.clone()])
                    .chain(self.attachment.then(|| word(cx, "messageRow.attachment")));
                el.role(Role::Button)
                    .aria_label(said.collect::<Vec<_>>().join(", "))
                    .aria_selected(self.open)
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .cursor_pointer()
                    .on_click(move |event, window, cx| open(event, window, cx))
            })
            .when_some(self.drag.clone(), |el: Stateful<Div>, drag| {
                el.on_drag(drag, move |data, offset, window, cx| {
                    lifted.update(cx, |lifted, _| *lifted = true);
                    DragPreview::new(data, offset, window, cx)
                })
            });
        let hover = t.color("hover");
        row()
            .id(self.id.clone())
            .group(group)
            .relative()
            .w_full()
            .min_w_0()
            .when(!compact, |el| el.items_stretch())
            .gap(px(12.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(t.color("border"))
            .text_role(&t, TextRole::Sm)
            .map(|el| match (self.open, self.checked) {
                (true, _) => el.bg(t.color("sidebar-accent")),
                (_, true) => el.bg(t.color("accent")),
                _ => el.hover(|el| el.bg(hover)),
            })
            .when(away, |el| el.opacity(0.4))
            .child(ruler)
            .when(self.open, |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.0))
                        .bg(t.color("primary")),
                )
            })
            .children(self.marks(&t, window, cx))
            .child(button)
            .children(grip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_deep_in_the_text_is_brought_into_view() {
        let text: SharedString = "The harbor plan is ready, and the crane stands by the west quay".into();
        let cut = |term: &str| excerpt(&text, term);
        assert_eq!(cut(""), text);
        assert_eq!(cut("missing"), text);
        assert_eq!(cut("harbor"), text, "near enough the start");
        assert_eq!(cut("QUAY"), "\u{2026}crane stands by the west quay");
        let long: SharedString = format!("{}quay", "\u{e5}".repeat(40)).into();
        assert_eq!(excerpt(&long, "quay"), format!("\u{2026}{}quay", "\u{e5}".repeat(24)));
    }
}
