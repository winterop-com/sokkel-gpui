//! List row (sokkel-ui `ListRow` and `ListRows`): the rows of a list that is not a table.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::pieces::follows;
use crate::{
    TextExt, TextRole, Tokens, Tooltip, col, focus, focus_outline, probe, ring, row, tokens, widgets::button::Click,
};

/// What rows set flush line up with: a panel's padding, or a card's wider one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListInset {
    #[default]
    Panel,
    Card,
}

/// A title over a muted second line, with something before them and something at the end. Pressed,
/// it opens what it names.
#[derive(IntoElement)]
pub struct ListRow {
    id: ElementId,
    title: SharedString,
    detail: Option<AnyElement>,
    icon: Option<AnyElement>,
    aside: Option<AnyElement>,
    press: Option<Click>,
    link: bool,
    current: bool,
    tooltip: Option<SharedString>,
    wrap: bool,
    dense: bool,
    mono: bool,
    flush: Option<ListInset>,
}

impl ListRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            detail: None,
            icon: None,
            aside: None,
            press: None,
            link: false,
            current: false,
            tooltip: None,
            wrap: false,
            dense: false,
            mono: false,
            flush: None,
        }
    }

    /// The second line: what failed, where, how long ago.
    pub fn detail(mut self, detail: impl IntoElement) -> Self {
        self.detail = Some(detail.into_any_element());
        self
    }

    /// Before the two lines: a status icon, a dot.
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// At the row's end: a time, a chip.
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }

    pub fn on_press(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    /// Where the row leads.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.press = Some(follows(href.into()));
        self.link = true;
        self
    }

    /// Marks the row whose detail is open.
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    /// Said over the whole row: a title cut short, or what a press opens.
    pub fn tooltip(mut self, words: impl Into<SharedString>) -> Self {
        self.tooltip = Some(words.into());
        self
    }

    /// Lets both lines go on over more, not end in dots.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// One shorter line with the detail beside the title, but for a phone.
    pub fn dense(mut self) -> Self {
        self.dense = true;
        self
    }

    /// The title in the code face: a job, a host, a key.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    fn draw(self, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let quiet = t.color("muted-foreground");
        let one_line = self.dense && !t.phone;
        let wrap = self.wrap;
        let line = move || div().min_w_0().when(!wrap, |el| el.truncate());
        let title = line()
            .map(|el| {
                if self.mono {
                    el.code_role(t, TextRole::Xs)
                } else {
                    el.text_role(t, TextRole::Sm)
                }
            })
            .when(one_line, |el| el.flex_none().max_w_full())
            .child(self.title.clone());
        let detail = self
            .detail
            .map(|detail| line().text_role(t, TextRole::Xs).text_color(quiet).child(detail));
        let row = row()
            .id(self.id.clone())
            .relative()
            .w_full()
            .min_w_0()
            .gap(px(12.0))
            .map(|row| match self.flush {
                None => row.rounded(t.radius("control")).px(px(10.0)),
                Some(ListInset::Panel) => row.px(t.density("panel-pad")),
                Some(ListInset::Card) => row.px(px(16.0)),
            })
            .map(|row| match self.dense {
                true if self.press.is_some() => row.min_h(t.target(px(32.0))).py(px(4.0)),
                true => row.min_h(px(32.0)).py(px(4.0)),
                false => row.py(px(8.0)),
            })
            .children(self.icon.map(|icon| {
                crate::row()
                    .flex_none()
                    .h(px(16.0))
                    .min_w(px(16.0))
                    .gap(px(6.0))
                    .text_color(quiet)
                    .child(icon)
            }))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .when(one_line, |el| el.flex_row().items_center().gap(px(8.0)))
                    .child(title)
                    .children(detail),
            )
            .children(self.aside.map(|aside| {
                crate::row()
                    .flex_none()
                    .gap(px(8.0))
                    .text_role(t, TextRole::Xs)
                    .text_color(quiet)
                    .child(aside)
            }));
        let Some(press) = self.press else {
            return match self.tooltip {
                Some(words) => Tooltip::new(words)
                    .on((self.id, "tip"), false, row, window, cx)
                    .into_any_element(),
                None => row.into_any_element(),
            };
        };
        let own = focus(self.id.clone(), window, cx);
        let radius = if self.flush.is_some() {
            px(0.0)
        } else {
            t.radius("control")
        };
        let hover = t.color("hover");
        let row = row
            .role(if self.link { Role::Link } else { Role::Button })
            .aria_label(self.title.clone())
            .aria_selected(self.current)
            .track_focus(&own.handle.clone().tab_stop(true))
            .cursor_pointer()
            .hover(|el| el.bg(hover))
            .when(self.current, |el| {
                el.bg(t.color("accent")).text_color(t.color("accent-foreground"))
            })
            .on_click(move |event, window, cx| press(event, window, cx))
            // inside the row, whose edges are the list's
            .when(own.visible, |el| {
                let mut outline = focus_outline(t);
                outline.offset = -outline.width;
                el.child(ring(outline, radius, px(0.0)))
            })
            .child(probe(self.title));
        match self.tooltip {
            Some(words) => Tooltip::new(words)
                .on((self.id, "tip"), own.visible, row, window, cx)
                .into_any_element(),
            None => row.into_any_element(),
        }
    }
}

impl RenderOnce for ListRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        self.draw(&t, window, cx)
    }
}

/// [`ListRow`]s under each other.
#[derive(IntoElement)]
pub struct ListRows {
    id: ElementId,
    rows: Vec<ListRow>,
    label: Option<SharedString>,
    flush: Option<ListInset>,
}

impl ListRows {
    pub fn new(id: impl Into<ElementId>, rows: impl IntoIterator<Item = ListRow>) -> Self {
        Self {
            id: id.into(),
            rows: rows.into_iter().collect(),
            label: None,
            flush: None,
        }
    }

    /// What a screen reader calls the list, where no heading names it.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Edge to edge in the panel or the card around, lined up with its padding and parted by
    /// hairlines.
    pub fn flush(mut self, inset: ListInset) -> Self {
        self.flush = Some(inset);
        self
    }
}

impl RenderOnce for ListRows {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let rule = t.color("border");
        col()
            .id(self.id)
            .role(Role::List)
            .when_some(self.label, |list, label| list.aria_label(label))
            .w_full()
            .min_w_0()
            .children(self.rows.into_iter().enumerate().map(|(at, row)| {
                div()
                    .id(("item", at))
                    .role(Role::ListItem)
                    .min_w_0()
                    .when(at > 0 && self.flush.is_some(), |el| el.border_t_1().border_color(rule))
                    .child(ListRow {
                        flush: self.flush,
                        ..row
                    })
            }))
    }
}
