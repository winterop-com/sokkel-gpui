//! The table where its box is narrow: each row a card, or a listed row over a quiet line of facts;
//! and the app's own cards in the grid view.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, Pixels, Role, Window, div, prelude::*, px};

use super::bar::quiet;
use super::order::{Entry, Line};
use super::rows::draw_cell;
use super::{CARD_GAP, Column, GAP, Inside, Layout, Mode, RowTone, StackLabel, StackPlace, View};
use crate::widgets::data::pieces::{Lettering, whole};
use crate::{PaintExt, TextExt, TextRole, Tokens, Weight, col, row, text_width};

/// The widest a card's column of names goes.
const NAMES: Pixels = px(192.0);

impl<R: 'static> View<R> {
    /// The shown columns by where they go on a card.
    fn stacked(&self, place: StackPlace) -> Vec<usize> {
        let title = self.title();
        let wants = |at: &usize| {
            let column = self.column(*at);
            let own = column.stack.unwrap_or(StackPlace::Line);
            let own = match own {
                StackPlace::Line if self.table.compact => StackPlace::Secondary,
                own => own,
            };
            Some(*at) != title && own == place
        };
        (0..self.shown.len()).filter(wants).collect()
    }

    /// The first column that is neither a lead nor an end value.
    fn title(&self) -> Option<usize> {
        let beside = [Some(StackPlace::Lead), Some(StackPlace::End), Some(StackPlace::None)];
        (0..self.shown.len()).find(|at| !beside.contains(&self.column(*at).stack))
    }

    /// The width of the column of names: the widest, up to 192.
    fn names(&self, lines: &[usize], t: &Tokens, window: &Window) -> Pixels {
        let named = lines.iter().filter_map(|at| label(self.column(*at)));
        named
            .map(|name| text_width(&name, TextRole::Help, t, window).ceil())
            .fold(px(0.0), Pixels::max)
            .min(NAMES)
    }

    pub(super) fn draw_stacked_line(
        self: &Rc<Self>,
        nth: usize,
        mode: Mode,
        layout: &Layout,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let cards = mode == Mode::Cards;
        match &self.lines[nth] {
            Line::Group { name, rows, folded } => {
                let paint = t.paint("table.base.rest.groupHead");
                let head = row()
                    .h(self.row)
                    .w_full()
                    .gap(px(8.0))
                    .text_role(t, TextRole::ColumnHead)
                    .text_color(t.color("table-head-ink"))
                    .when(self.table.selectable, |el| {
                        el.child(self.group_box(rows, cx).w(px(20.0)))
                    })
                    .child(self.draw_group_name(name, rows, *folded, t, cx));
                if cards {
                    div().pb(px(8.0)).child(head).into_any_element()
                } else {
                    head.px(self.pad)
                        .paint(paint)
                        .border_b_1()
                        .when_some(paint.rule, |el, rule| el.border_color(rule))
                        .into_any_element()
                }
            }
            Line::Detail(at) => {
                let detail = self
                    .table
                    .detail
                    .as_ref()
                    .map(|detail| detail(&self.table.rows[*at], window, cx));
                let paint = t.paint("table.base.rest.cardDetail");
                let inside = div().p(GAP).paint(paint).children(detail);
                if cards {
                    let inside = inside.border_1().corner(t, "surface");
                    div().pb(CARD_GAP).child(inside).into_any_element()
                } else {
                    inside.border_b_1().into_any_element()
                }
            }
            Line::Row(entry) => {
                let open = matches!(self.lines.get(nth + 1), Some(Line::Detail(_)));
                let card = self.draw_card(entry, cards, layout, t, window, cx);
                let gap = match (cards, open) {
                    (false, _) => px(0.0),
                    (true, true) => px(4.0),
                    (true, false) => CARD_GAP,
                };
                div().pb(gap).child(card).into_any_element()
            }
        }
    }

    fn draw_card(
        self: &Rc<Self>,
        entry: &Entry,
        card: bool,
        layout: &Layout,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let key = self.keys[entry.row].clone();
        let now = self.state.read(cx);
        let over = now.over.as_ref() == Some(&key) && self.table.hover;
        let on = self.is_active(entry, cx) && self.keyboard;
        let state = self.row_state(entry);
        let piece = if card { "card" } else { "row" };
        let paint = t.paint(&format!("table.base.{state}.{piece}"));
        let hover = t.paint(&format!("table.base.hover.{piece}")).ground;
        let ring = if on {
            t.paint("table.base.active+focus.card").ring
        } else {
            paint.ring
        };
        let dragged = now.dragged.as_ref() == Some(&key) && cx.has_active_drag();
        let line = self.drop_line(entry, if card { CARD_GAP } else { px(0.0) }, t, cx);
        let dim = self.tone(entry) == Some(RowTone::Muted);
        let indent = px(20.0 * entry.depth as f32);

        let lines = self.stacked(StackPlace::Line);
        let names = self.names(&lines, t, window);
        let primary = self.stacked(StackPlace::Primary);
        let facts = self.draw_facts(entry, t, window, cx);
        let mut inside = vec![self.draw_title(entry, over || on, t, window, cx).into_any_element()];
        for at in primary {
            let cell = (self.column(at).cell)(self.data(entry), window, cx);
            inside.push(draw_cell(cell, true, t).into_any_element());
        }
        for at in lines {
            inside.push(self.draw_card_line(entry, at, names, t, window, cx));
        }
        inside.extend(facts.map(IntoElement::into_any_element));

        let el = col()
            .id(key)
            .role(Role::Row)
            .aria_label(self.row_name(entry))
            .aria_selected(self.selected.contains(&self.keys[entry.row]))
            .relative()
            .w(if card {
                layout.room - CARD_GAP * 2.0
            } else {
                layout.room
            })
            .bg(paint.ground.unwrap_or(t.color("card")))
            .when(card, |el| {
                el.px(GAP)
                    .py(px(8.0))
                    .border_1()
                    .corner(t, "surface")
                    .when_some(paint.edge, |el, edge| el.border_color(edge))
            })
            .when(!card, |el| {
                el.px(self.pad)
                    .py(if self.pad < GAP { px(8.0) } else { px(10.0) })
                    .border_b_1()
                    .when_some(paint.rule, |el, rule| el.border_color(rule))
            })
            .when_some(hover.filter(|_| over && state == "rest"), |el, hover| el.bg(hover))
            .when(entry.depth > 0, |el| el.pl(GAP + indent))
            .when(dragged, |el| el.opacity(0.4))
            .child(
                col()
                    .w_full()
                    .when(!card, |el| el.gap(px(2.0)))
                    .when(dim, |el| el.opacity(0.6))
                    .children(inside),
            )
            .children(line)
            .when_some(ring, |el, (color, width)| {
                let mark = div().absolute().inset_0().border(width).border_color(color);
                el.child(if card {
                    mark.inset(-width).rounded(t.radius("surface") + width)
                } else {
                    mark
                })
            });
        self.pressed(el, entry, window, cx)
    }

    /// The card's first line: what leads it, its title, and the values and controls at its end.
    fn draw_title(self: &Rc<Self>, entry: &Entry, lit: bool, t: &Tokens, window: &mut Window, cx: &mut App) -> Div {
        let mut draw = |at: usize| {
            let cell = (self.column(at).cell)(self.data(entry), window, cx);
            draw_cell(cell, false, t)
        };
        let leads: Vec<Div> = self.stacked(StackPlace::Lead).into_iter().map(&mut draw).collect();
        let ends: Vec<Div> = self.stacked(StackPlace::End).into_iter().map(&mut draw).collect();
        let title = self.title().map(&mut draw);
        row()
            .min_h(px(24.0))
            .gap(px(8.0))
            .when(self.table.selectable, |el| {
                el.child(div().flex_none().child(self.row_box(entry, cx)))
            })
            .children(self.draw_grip(entry, t, cx).map(|grip| grip.mr_0()))
            .children(self.draw_opener(entry, t, cx).map(|opener| opener.m_0()))
            .children(leads.into_iter().map(|lead| lead.flex_none()))
            .child(div().flex_1().min_w_0().weight(t, Weight::Medium).children(title))
            .when(!ends.is_empty(), |el| {
                el.child(
                    row()
                        .flex_none()
                        .max_w_1_2()
                        .min_w_0()
                        .gap(px(8.0))
                        .tabular()
                        .children(ends),
                )
            })
            .when(self.end > px(0.0), |el| {
                el.child(self.draw_controls(entry, lit, t, window, cx))
            })
    }

    fn draw_card_line(
        self: &Rc<Self>,
        entry: &Entry,
        at: usize,
        names: Pixels,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let column = self.column(at);
        let name = label(column).map(|name| {
            let id = ElementId::from((self.table.id.clone(), "label"));
            let id = ElementId::from((id, column.id.clone()));
            let id = (id, self.keys[entry.row].clone());
            let face = Lettering::sans(t.role(TextRole::Help), t);
            let words = quiet(name.clone(), t).id("label").truncate();
            div()
                .flex_none()
                .w(names)
                .child(whole(id, &name, face, 1, words, window, cx))
        });
        let line = row().gap(GAP).children(name);
        if column.edit.is_none() {
            let cell = (column.cell)(self.data(entry), window, cx);
            return line
                .min_h(px(20.0))
                .child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .text_role(t, TextRole::Help)
                        .tabular()
                        .child(draw_cell(cell, false, t)),
                )
                .into_any_element();
        }
        let (view, each, id) = (self.clone(), *entry, column.id.clone());
        let open = self.edits_now(entry, &id, cx);
        let (value, refused) = self.draw_value(entry, at, t, window, cx);
        let height = t.target(t.density("control"));
        let field = row()
            .id(("field", at))
            .relative()
            .flex_1()
            .min_w_0()
            .h(height)
            .text_role(t, TextRole::Body);
        let field = if open {
            field
                .child(self.draw_editor(entry, at, true, t, window, cx))
                .into_any_element()
        } else {
            let paint = t.paint("text-field.base.rest.control");
            let field = field
                .px(px(10.0))
                .border_1()
                .rounded(t.radius("control"))
                .paint(paint)
                .when(column.align == super::ColumnAlign::End, |el| el.justify_end().tabular())
                .when(refused.is_some(), |el| {
                    el.bg(t.color_at("critical", 0.08))
                        .border_color(t.color_at("critical", 0.8))
                })
                .cursor_text()
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    view.start_edit(&each, at, None, window, cx);
                })
                .child(value)
                .child(crate::probe(format!("{} {}", self.row_name(entry), column.name())));
            match refused {
                Some(why) => self.why(entry, field, why, window, cx),
                None => field.into_any_element(),
            }
        };
        line.h(height + px(4.0)).child(field).into_any_element()
    }

    /// The quiet facts on a card's last line, a dot between them.
    fn draw_facts(&self, entry: &Entry, t: &Tokens, window: &mut Window, cx: &mut App) -> Option<Div> {
        let mut facts: Vec<Div> = Vec::new();
        for at in self.stacked(StackPlace::Secondary) {
            let column = self.column(at);
            let cell = (column.cell)(self.data(entry), window, cx);
            if matches!(cell.inside, Inside::Missing) {
                continue;
            }
            let unit = match &column.stack_label {
                StackLabel::Word(word) => Some(word.clone()),
                _ => None,
            };
            let fact = row()
                .min_w_0()
                .gap(px(4.0))
                .child(draw_cell(cell, false, t))
                .children(unit.map(|unit| div().flex_none().child(unit)));
            if !facts.is_empty() {
                facts.push(div().flex_none().text_color(t.color("faint")).child("\u{b7}"));
            }
            facts.push(fact);
        }
        (!facts.is_empty()).then(|| quiet_row(t).children(facts))
    }

    /// One line of the grid view.
    pub(super) fn draw_grid_line(
        self: &Rc<Self>,
        nth: usize,
        per: usize,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Some(card) = &self.table.card else {
            return div().into_any_element();
        };
        let mut cards = Vec::new();
        for entry in self.flat.iter().skip(nth * per).take(per) {
            let key = self.keys[entry.row].clone();
            let now = self.state.read(cx);
            let on = self.is_active(entry, cx) && self.keyboard;
            let over = now.over.as_ref() == Some(&key) && self.table.hover;
            let state = self.row_state(entry);
            let paint = t.paint(&format!("table.base.{state}.card"));
            let hover = t.paint("table.base.hover.card").ground;
            let ring = if on {
                t.paint("table.base.active+focus.card").ring
            } else {
                paint.ring
            };
            let inside = (card.draw)(self.data(entry), window, cx);
            let el = div()
                .id(key.clone())
                .role(Role::GridCell)
                .aria_label(self.row_name(entry))
                .aria_selected(self.selected.contains(&key))
                .relative()
                .flex_1()
                .min_w_0()
                .h(card.height)
                .border_1()
                .corner(t, "surface")
                .paint(paint)
                .when_some(hover.filter(|_| over && state == "rest"), |el, hover| el.bg(hover))
                .child(inside)
                .when(self.table.selectable, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(px(8.0))
                            .left(px(8.0))
                            .child(self.row_box(entry, cx)),
                    )
                })
                .when_some(ring, |el, (color, width)| {
                    let around = div().absolute().inset(-width).rounded(t.radius("surface") + width);
                    el.child(around.border(width).border_color(color))
                });
            cards.push(self.pressed(el, entry, window, cx));
        }
        let short = per - cards.len();
        row()
            .h(card.height)
            .w_full()
            .gap(CARD_GAP)
            .children(cards)
            .children((0..short).map(|_| div().flex_1()))
            .into_any_element()
    }
}

/// How tall a card is taken to be until it is drawn.
pub(super) fn guess<R: 'static>(view: &View<R>, mode: Mode) -> Pixels {
    let lines = view.stacked(StackPlace::Line).len() as f32 * 20.0;
    let more = view.stacked(StackPlace::Primary).len() as f32 * 22.0;
    let facts = if view.stacked(StackPlace::Secondary).is_empty() {
        0.0
    } else {
        24.0
    };
    let around = if mode == Mode::Cards {
        px(18.0) + CARD_GAP
    } else {
        px(21.0)
    };
    px(24.0 + lines + more + facts) + around
}

/// A line's name on a card, if it has one.
fn label<R>(column: &Column<R>) -> Option<gpui::SharedString> {
    match &column.stack_label {
        StackLabel::Own => Some(column.name()),
        StackLabel::Unnamed => None,
        StackLabel::Word(word) => Some(word.clone()),
    }
}

fn quiet_row(t: &Tokens) -> Div {
    row()
        .h(px(24.0))
        .min_w_0()
        .overflow_hidden()
        .gap(px(6.0))
        .text_role(t, TextRole::Help)
        .tabular()
        .text_color(t.color("muted-foreground"))
}
