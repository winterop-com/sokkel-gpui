//! Item card (sokkel-design `parts/item-card`): the card for one thing, such as a project, a job or a plan.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::pieces::{Lettering, follows, tool, whole};
use super::{fitted, press};
use crate::widgets::{button::Click, field::halo};
use crate::{
    Align, Icon, Menu, MenuItem, PaintExt, TextExt, TextRole, col, focus, focus_outline, icons, ring, row, tokens, word,
};

/// A fact's column is at least this wide; the foot fits as many as its width holds.
const FACT: f32 = 80.0;
const FACT_GAP: f32 = 12.0;

/// How many of `count` facts stand side by side in `width`.
fn fact_columns(width: Pixels, count: usize) -> usize {
    let fit = ((f32::from(width) + FACT_GAP) / (FACT + FACT_GAP)).floor() as usize;
    fit.clamp(1, count.max(1))
}

#[derive(IntoElement)]
pub struct ItemCard {
    id: ElementId,
    title: Option<SharedString>,
    code: Option<SharedString>,
    description: Option<SharedString>,
    below: Option<AnyElement>,
    icon: Option<Icon>,
    media: Option<AnyElement>,
    status: Vec<AnyElement>,
    facts: Vec<(SharedString, SharedString)>,
    menu: Vec<MenuItem>,
    press: Option<Click>,
    link: bool,
    selected: Option<bool>,
    title_lines: usize,
    fill: bool,
}

impl ItemCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self::named(id, Some(title.into()), None)
    }

    /// The card of a thing without a name. The code of the thing is its title.
    pub fn of_code(id: impl Into<ElementId>, code: impl Into<SharedString>) -> Self {
        Self::named(id, None, Some(code.into()))
    }

    fn named(id: impl Into<ElementId>, title: Option<SharedString>, code: Option<SharedString>) -> Self {
        Self {
            id: id.into(),
            title,
            code,
            description: None,
            below: None,
            icon: None,
            media: None,
            status: Vec::new(),
            facts: Vec::new(),
            menu: Vec::new(),
            press: None,
            link: false,
            selected: None,
            title_lines: 2,
            fill: false,
        }
    }

    /// The code of the thing, below its name.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// A text about the thing, in three lines at most.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// An element in place of the words of the description, such as tags.
    pub fn description_element(mut self, below: impl IntoElement) -> Self {
        self.below = Some(below.into_any_element());
        self
    }

    /// An icon for the kind of the thing, on a tile before the title.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// A picture or a preview, from edge to edge at the top.
    pub fn media(mut self, media: impl IntoElement) -> Self {
        self.media = Some(media.into_any_element());
        self
    }

    /// As high as its container, as in the grid of a table. If there is not sufficient height, the media becomes
    /// smaller first.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Adds a chip or a word to the row below the head.
    pub fn status(mut self, status: impl IntoElement) -> Self {
        self.status.push(status.into_any_element());
        self
    }

    /// Adds a fact at the bottom of the card.
    pub fn fact(mut self, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.facts.push((label.into(), value.into()));
        self
    }

    /// The menu of the more button in the head.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// Makes the full card a button.
    pub fn on_select(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    /// Makes the full card a link.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.press = Some(follows(href.into()));
        self.link = true;
        self
    }

    /// Whether it is the selected card of a set.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// The maximum number of lines for the title, 1 to 3. A longer title is cut.
    pub fn title_lines(mut self, lines: usize) -> Self {
        self.title_lines = lines.clamp(1, 3);
        self
    }
}

impl RenderOnce for ItemCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("item-card.base.{state}.{piece}"));
        let chosen = self.selected == Some(true);
        let radius = t.radius("surface");
        let look = paint(if chosen { "selected" } else { "rest" }, "card");
        let coded = self.title.is_none();
        let name = self.title.or_else(|| self.code.clone()).unwrap_or_default();
        let under = self.code.filter(|_| !coded);

        let icon = self.icon.map(|icon| {
            row()
                .flex_none()
                .mr(px(4.0))
                .size(px(32.0))
                .justify_center()
                .rounded(t.length("radius-lg"))
                .paint(paint("rest", "icon"))
                .child(icon.size(px(16.0)))
        });
        let title = div()
            .id((self.id.clone(), "title"))
            .role(Role::Heading)
            .aria_level(3)
            .relative()
            .w_full()
            .min_w_0()
            .line_clamp(self.title_lines)
            .text_ellipsis()
            .text_role(&t, TextRole::SectionTitle)
            .when(coded, |el| el.code_role(&t, TextRole::SectionTitle))
            .child(name.clone());
        let title = whole(
            (self.id.clone(), "title"),
            &name,
            if coded {
                Lettering::code(TextRole::SectionTitle, &t)
            } else {
                Lettering::sans(t.role(TextRole::SectionTitle), &t)
            },
            self.title_lines,
            title,
            window,
            cx,
        );
        let heading = col()
            .flex_1()
            .min_w_0()
            .gap(px(2.0))
            .child(title)
            .children(under.map(|code| {
                div()
                    .min_w_0()
                    .code_role(&t, TextRole::Xs)
                    .text_color(t.color("muted-foreground"))
                    .child(code)
            }));
        let check = chosen.then(|| {
            row()
                .flex_none()
                .size(px(20.0))
                .justify_center()
                .rounded_full()
                .paint(paint("rest", "check"))
                .child(icons::CHECK.size(px(14.0)))
        });
        let menu = (!self.menu.is_empty()).then(|| {
            let words = word(cx, "itemCard.menu");
            div().flex_none().mt(px(-4.0)).mr(px(-4.0)).child(
                Menu::new((self.id.clone(), "menu"), self.menu)
                    .align(Align::End)
                    .min_width(px(176.0))
                    .trigger(move |menu, window, cx| {
                        let toggle = Rc::new(menu.toggles());
                        tool(
                            "more",
                            icons::ELLIPSIS,
                            words,
                            "item-card.base",
                            menu.is_open(cx),
                            toggle,
                            window,
                            cx,
                        )
                    }),
            )
        });
        let status = (!self.status.is_empty()).then(|| {
            row()
                .flex_wrap()
                .gap(px(8.0))
                .text_role(&t, TextRole::Xs)
                .paint(paint("rest", "status"))
                .children(self.status)
        });
        let description = self.description.map(|words| {
            div()
                .line_clamp(3)
                .text_ellipsis()
                .paint(paint("rest", "description"))
                .child(words)
        });
        let facts = (!self.facts.is_empty()).then(|| {
            let line = px(t.role(TextRole::Xs).line_height + t.role(TextRole::Sm).line_height);
            let (count, facts) = (self.facts.len(), self.facts);
            let height = move |width: Pixels, _: &App| {
                let lines = count.div_ceil(fact_columns(width, count)) as f32;
                line * lines + px(FACT_GAP) * (lines - 1.0)
            };
            let rule = paint("rest", "facts").rule;
            div()
                .flex_none()
                .px(px(16.0))
                .py(px(10.0))
                .border_t_1()
                .when_some(rule, |el, rule| el.border_color(rule))
                .child(fitted(height, move |size, window, cx| {
                    let t = tokens(window, cx);
                    let ink = t.color("muted-foreground");
                    div()
                        .w_full()
                        .grid()
                        .grid_cols(fact_columns(size.width, facts.len()) as u16)
                        .gap(px(FACT_GAP))
                        .children(facts.into_iter().map(|(label, value)| {
                            col()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_role(&t, TextRole::Xs)
                                        .text_color(ink)
                                        .child(label),
                                )
                                .child(div().truncate().text_role(&t, TextRole::Sm).tabular().child(value))
                        }))
                }))
        });

        let card = col()
            .relative()
            .w_full()
            .when(self.fill, |el| el.h_full().overflow_hidden())
            .min_w_0()
            .border_1()
            .rounded(radius)
            .text_role(&t, TextRole::Sm)
            .paint(look)
            .children(self.media.map(|media| {
                div()
                    .w_full()
                    .aspect_ratio(16.0 / 9.0)
                    .min_h_0()
                    .overflow_hidden()
                    .rounded_t(radius - px(1.0))
                    .bg(t.color("muted"))
                    .child(media)
            }))
            .child(
                col()
                    .flex_1()
                    .min_h(px(0.0))
                    .when(self.fill, |el| el.flex_basis(gpui::auto()).flex_shrink_0())
                    .gap(px(8.0))
                    .p(px(16.0))
                    .child(
                        row()
                            .items_start()
                            .gap(px(8.0))
                            .children(icon)
                            .child(heading)
                            .children(check)
                            .children(menu),
                    )
                    .children(status)
                    .children(description)
                    .children(self.below),
            )
            .children(facts);
        let own = focus(self.id.clone(), window, cx);
        let hover = paint("hover", "card");
        let card = match self.press {
            None => card.id(self.id).role(Role::Article).aria_label(name),
            Some(click) => {
                let role = if self.link { Role::Link } else { Role::Button };
                press(card, self.id, role, name, &own, click)
                    .when(!chosen, |el| el.hover(|el| el.paint(hover)))
                    .when_some(self.selected, |el, on| el.aria_toggled(on.into()))
                    .when(own.visible, |el| el.child(ring(focus_outline(&t), radius, px(1.0))))
            }
        };
        card.when_some(look.ring, |el, (color, width)| el.child(halo(color, width, radius)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_facts_side_by_side_as_fit() {
        assert_eq!(fact_columns(px(300.0), 5), 3);
        assert_eq!(fact_columns(px(300.0), 2), 2, "no empty columns");
        assert_eq!(fact_columns(px(60.0), 3), 1);
    }
}
