//! The table in a narrow container. Each row is a card, or a list row above a muted line of facts. The app's own cards
//! in the grid view are also here.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, Pixels, Role, Window, div, prelude::*, px};

use super::bar::quiet;
use super::order::{Entry, Line};
use super::rows::draw_cell;
use super::{CARD_GAP, Column, GAP, Inside, Layout, Mode, RowTone, StackLabel, StackPlace, View};
use crate::widgets::data::pieces::{Lettering, whole};
use crate::{ControlSize, PaintExt, TextExt, TextRole, Tokens, Weight, col, row, text_width};

/// The widest a card's column of names goes.
const NAMES: Pixels = px(192.0);
/// A tree's control and the room after it, which the lines under a listed row's title clear.
const OPENER: Pixels = px(28.0);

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
            Line::Refused(entry) => {
                let line = self.draw_refused(entry, px(0.0), t, cx);
                if cards {
                    div()
                        .pb(CARD_GAP)
                        .child(line.py(px(8.0)).border_1().corner(t, "surface"))
                        .into_any_element()
                } else {
                    line.py(px(8.0)).into_any_element()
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

        let inside = if self.table.compact {
            self.draw_compact(entry, card, over || on, t, window, cx)
                .into_any_element()
        } else {
            let lines = self.stacked(StackPlace::Line);
            let names = self.names(&lines, t, window);
            let title = self.draw_title(entry, over || on, t, window, cx);
            let mut under: Vec<AnyElement> = self.draw_primary(entry, card, t, window, cx);
            for at in lines {
                under.extend(self.draw_card_line(entry, at, card, Some(names), t, window, cx));
            }
            under.extend(self.draw_facts(entry, t, window, cx).map(IntoElement::into_any_element));
            col()
                .w_full()
                .when(!card, |el| el.gap(px(2.0)))
                .child(title)
                .child(
                    col()
                        .w_full()
                        .when(!card, |el| el.gap(px(2.0)))
                        .when(!card && self.opens, |el| el.pl(OPENER))
                        .children(under),
                )
                .into_any_element()
        };

        let el = col()
            .id(key)
            .role(Role::Row)
            .aria_label(self.row_name(entry))
            .aria_selected(self.selected.contains(&self.keys[entry.row]))
            .when(self.is_active(entry, cx), |el| el.aria_active_descendant())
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
            .child(div().w_full().when(dim, |el| el.opacity(0.6)).child(inside))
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

    fn draw_stacked_cell(
        &self,
        entry: &Entry,
        at: usize,
        wraps: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let cell = (self.column(at).cell)(self.data(entry), window, cx);
        draw_cell(cell, wraps, t)
    }

    /// A title or a fact, in a box as wide as its line: a part in it, such as a chip, keeps its own
    /// width.
    fn draw_words(&self, entry: &Entry, at: usize, wraps: bool, t: &Tokens, window: &mut Window, cx: &mut App) -> Div {
        let cell = (self.column(at).cell)(self.data(entry), window, cx);
        let part = matches!(cell.inside, Inside::Element(_)) && !wraps;
        draw_cell(cell, wraps, t).when(part, |el| el.flex().items_center())
    }

    /// Whether the title is drawn as it is, at its own height.
    fn titled_freely(&self) -> bool {
        self.title().is_some_and(|at| self.column(at).free_title)
    }

    /// What stands before a card's title, each on the title's line: its box, its grip, its tree's
    /// control and its leads.
    fn draw_before(self: &Rc<Self>, entry: &Entry, t: &Tokens, window: &mut Window, cx: &mut App) -> Vec<Div> {
        let on_line = |el: AnyElement| row().flex_none().h(px(24.0)).child(el);
        let mut before = Vec::new();
        if self.table.selectable {
            before.push(on_line(self.row_box(entry, cx).into_any_element()));
        }
        before.extend(
            self.draw_grip(entry, t, cx)
                .map(|grip| on_line(grip.mr_0().into_any_element())),
        );
        before.extend(
            self.draw_opener(entry, t, window, cx)
                .map(|opener| on_line(opener.m_0().into_any_element())),
        );
        for at in self.stacked(StackPlace::Lead) {
            let lead = self.draw_stacked_cell(entry, at, false, t, window, cx);
            before.push(row().flex_none().min_h(px(24.0)).child(lead));
        }
        before
    }

    /// The values at the end of the title's line, together at most half of it.
    fn draw_ends(&self, entry: &Entry, t: &Tokens, window: &mut Window, cx: &mut App) -> Option<Div> {
        let ends = self.stacked(StackPlace::End);
        let ends: Vec<Div> = ends
            .into_iter()
            .map(|at| self.draw_stacked_cell(entry, at, false, t, window, cx))
            .collect();
        (!ends.is_empty()).then(|| {
            row()
                .flex_none()
                .h(px(24.0))
                .max_w_1_2()
                .min_w_0()
                .gap(px(8.0))
                .tabular()
                .children(ends)
        })
    }

    /// The controls at the end of the title's line.
    fn draw_after_title(&self, entry: &Entry, lit: bool, t: &Tokens, window: &mut Window, cx: &mut App) -> Option<Div> {
        let open = self.state.read(cx).menu.as_ref() == Some(&self.keys[entry.row]);
        (self.end > px(0.0) || open).then(|| self.draw_controls(entry, lit, true, t, window, cx).h(px(24.0)))
    }

    /// The card's first line: what leads it, its title, and the values and controls at its end.
    fn draw_title(self: &Rc<Self>, entry: &Entry, lit: bool, t: &Tokens, window: &mut Window, cx: &mut App) -> Div {
        let free = self.titled_freely();
        let title = self.title().map(|at| self.draw_words(entry, at, free, t, window, cx));
        row()
            .min_h(px(24.0))
            .gap(px(8.0))
            .when(free, |el| el.items_start())
            .children(self.draw_before(entry, t, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(free, |el| el.py(px(2.0)))
                    .weight(t, Weight::Medium)
                    .children(title),
            )
            .children(self.draw_ends(entry, t, window, cx))
            .children(self.draw_after_title(entry, lit, t, window, cx))
    }

    /// A row in the compact layout: its title over its primary values and one quiet line of facts,
    /// all of them beside what leads it. A value that edits opens its editor on a press.
    fn draw_compact(
        self: &Rc<Self>,
        entry: &Entry,
        card: bool,
        lit: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let free = self.titled_freely();
        let open = |at: usize, cx: &App| self.edits_now(entry, &self.column(at).id, cx);
        let title = self.title();
        let first = match title {
            Some(at) if open(at, cx) => self.draw_card_line(entry, at, card, None, t, window, cx),
            _ => {
                let words = title.map(|at| self.draw_compact_value(entry, at, free, t, window, cx));
                let line = row()
                    .min_h(px(24.0))
                    .gap(px(8.0))
                    .when(free, |el| el.items_start())
                    .child(div().flex_1().min_w_0().when(free, |el| el.py(px(2.0))).children(words))
                    .children(self.draw_ends(entry, t, window, cx));
                Some(line.into_any_element())
            }
        };
        let edited = self.stacked(StackPlace::Secondary).into_iter().find(|at| open(*at, cx));
        let last = match edited {
            Some(at) => {
                let names = self.names(&[at], t, window);
                self.draw_card_line(entry, at, card, Some(names), t, window, cx)
            }
            None => self.draw_facts(entry, t, window, cx).map(IntoElement::into_any_element),
        };
        row()
            .w_full()
            .items_start()
            .gap(px(8.0))
            .children(self.draw_before(entry, t, window, cx))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .children(first)
                    .children(self.draw_primary(entry, card, t, window, cx))
                    .children(last),
            )
            .children(self.draw_after_title(entry, lit, t, window, cx))
    }

    /// A value of a compact row: one that edits opens its editor.
    fn draw_compact_value(
        self: &Rc<Self>,
        entry: &Entry,
        at: usize,
        wraps: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if !self.takes_edit(entry, at) {
            return self.draw_words(entry, at, wraps, t, window, cx).into_any_element();
        }
        let (view, each) = (self.clone(), *entry);
        let (value, refused) = self.draw_value(entry, at, t, window, cx);
        let named = format!("{} {}", self.row_name(entry), self.column(at).name());
        let el = div()
            .id(("value", at))
            .min_w_0()
            .relative()
            .cursor_text()
            .when(refused.is_some(), |el| el.text_color(t.color("critical-ink")))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                view.start_edit(&each, at, None, window, cx);
            })
            .child(value)
            .child(crate::probe(named));
        match refused {
            Some(why) => self.why(entry, el, why, window, cx),
            None => el.into_any_element(),
        }
    }

    /// The values right under the title, each over its lines.
    fn draw_primary(
        &self,
        entry: &Entry,
        card: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let mut drawn = Vec::new();
        for at in self.stacked(StackPlace::Primary) {
            let column = self.column(at);
            let cell = (column.cell)(self.data(entry), window, cx);
            if card || !matches!(cell.inside, Inside::Missing) {
                let words = draw_cell(cell, true, t).line_clamp(column.stack_lines);
                drawn.push(words.into_any_element());
            }
        }
        drawn
    }

    /// One column on a line of its own, after its name where there is room given for one. In a list
    /// a line with nothing to say is left out.
    fn draw_card_line(
        self: &Rc<Self>,
        entry: &Entry,
        at: usize,
        card: bool,
        names: Option<Pixels>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let column = self.column(at);
        let name = names.zip(label(column)).map(|(names, name)| {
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
            let value = match &column.stack_says {
                Some(says) => says(self.data(entry)).map(|words| div().min_w_0().truncate().child(words)),
                None => {
                    let cell = (column.cell)(self.data(entry), window, cx);
                    let said = card || !matches!(cell.inside, Inside::Missing);
                    said.then(|| draw_cell(cell, false, t))
                }
            };
            return (card || value.is_some()).then(|| {
                let value = row()
                    .flex_1()
                    .min_w_0()
                    .text_role(t, TextRole::Help)
                    .tabular()
                    .children(value);
                line.min_h(px(20.0)).child(value).into_any_element()
            });
        }
        let takes = self.takes_edit(entry, at);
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
                .when(takes, |el| el.paint(paint).cursor_text())
                .when(!takes, |el| el.border_color(gpui::transparent_black()))
                .when(column.align == super::ColumnAlign::End, |el| el.justify_end().tabular())
                .when(refused.is_some(), |el| {
                    el.bg(t.color_at("critical", 0.08))
                        .border_color(t.color_at("critical", 0.8))
                })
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
        Some(line.h(height + px(4.0)).child(field).into_any_element())
    }

    /// The quiet facts on a card's last line, a dot between them.
    fn draw_facts(self: &Rc<Self>, entry: &Entry, t: &Tokens, window: &mut Window, cx: &mut App) -> Option<Div> {
        let mut facts: Vec<Div> = Vec::new();
        for at in self.stacked(StackPlace::Secondary) {
            let column = self.column(at);
            let value = if self.table.compact && self.takes_edit(entry, at) {
                self.draw_compact_value(entry, at, false, t, window, cx)
            } else if let Some(says) = &column.stack_says {
                let Some(words) = says(self.data(entry)) else {
                    continue;
                };
                div().min_w_0().truncate().child(words).into_any_element()
            } else {
                let mut cell = (column.cell)(self.data(entry), window, cx);
                let unit = match &column.stack_label {
                    StackLabel::Word(word) => Some(word.clone()),
                    StackLabel::After => Some(column.name()),
                    _ => None,
                };
                match (&mut cell.inside, unit) {
                    (Inside::Missing, _) => continue,
                    (_, None) => draw_cell(cell, false, t).into_any_element(),
                    // one text, so that it is cut as one
                    (Inside::Text(text), Some(unit)) if !cell.mono => {
                        *text = format!("{text} {unit}").into();
                        draw_cell(cell, false, t).into_any_element()
                    }
                    (_, Some(unit)) => row()
                        .min_w_0()
                        .gap(px(4.0))
                        .child(draw_cell(cell, false, t))
                        .child(div().flex_none().child(unit))
                        .into_any_element(),
                }
            };
            let dot = (!facts.is_empty()).then(|| div().flex_none().text_color(t.color("faint")).child("\u{b7}"));
            // where the line is short the last one gives way, and only once it is gone the one before
            let gives = 1000_f32.powi(facts.len().min(8) as i32);
            facts.push(
                row()
                    .min_w_0()
                    .truncate()
                    .flex_shrink(gives)
                    .gap(px(6.0))
                    .children(dot)
                    .child(value),
            );
        }
        (!facts.is_empty()).then(|| quiet_row(t).children(facts))
    }

    /// A card or a listed row on its way, in the shape its rows will have.
    pub(super) fn draw_card_on_its_way(&self, mode: Mode, wide: f32, layout: &Layout, t: &Tokens) -> Div {
        let paint = t.paint("table.base.rest.placeholder");
        let bar = |wide: f32| div().h(px(12.0)).w(gpui::relative(wide)).corner(t, "sm").paint(paint);
        let line = |bars: Vec<Div>, tall: f32| row().h(px(tall)).gap(GAP).children(bars);
        if let Mode::Grid(per) = mode {
            let edge = t.paint("table.base.rest.card");
            let height = self.table.card.as_ref().map_or(px(0.0), |card| card.height);
            let card = || {
                div()
                    .flex_1()
                    .h(height)
                    .p(GAP)
                    .border_1()
                    .corner(t, "surface")
                    .paint(edge)
                    .child(bar(0.6))
            };
            return row()
                .w_full()
                .pb(CARD_GAP)
                .gap(CARD_GAP)
                .children((0..per).map(|_| card()));
        }
        let mut lines = vec![line(vec![bar(wide)], 24.0)];
        lines.extend((0..self.stacked(StackPlace::Primary).len()).map(|_| line(vec![bar(0.8)], 22.0)));
        lines.extend((0..self.stacked(StackPlace::Line).len()).map(|_| line(vec![bar(0.2), bar(wide / 2.0)], 20.0)));
        if !self.stacked(StackPlace::Secondary).is_empty() {
            lines.push(line(vec![bar(0.5)], 24.0));
        }
        let inside = col().w_full().children(lines);
        if mode == Mode::Cards {
            let card = inside
                .w(layout.room - CARD_GAP * 2.0)
                .px(GAP)
                .py(px(8.0))
                .border_1()
                .corner(t, "surface")
                .paint(t.paint("table.base.rest.card"));
            return div().pb(CARD_GAP).child(card);
        }
        let rule = t.paint("table.base.rest.row").rule;
        inside
            .px(self.pad)
            .py(px(10.0))
            .border_b_1()
            .when_some(rule, |el, rule| el.border_color(rule))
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
            let menu = self
                .actions(entry)
                .and_then(|actions| self.draw_menu(entry, over || on, actions, t, cx));
            let boxed = over || on || !self.selected.is_empty() || t.phone;
            let el = div()
                .id(key.clone())
                .role(Role::GridCell)
                .aria_label(self.row_name(entry))
                .aria_selected(self.selected.contains(&key))
                .when(self.is_active(entry, cx), |el| el.aria_active_descendant())
                .relative()
                .flex_1()
                .min_w_0()
                .h(card.height)
                .corner(t, "surface")
                .when(!card.bare, |el| {
                    el.border_1()
                        .paint(paint)
                        .when_some(hover.filter(|_| over && state == "rest"), |el, hover| el.bg(hover))
                })
                .child(inside)
                .when(self.table.selectable, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(px(8.0))
                            .left(px(8.0))
                            .p(px(4.0))
                            .rounded(t.length("radius-md"))
                            .bg(t.color_at("background", 0.85))
                            .when(!boxed, |el| el.invisible())
                            .child(self.row_box(entry, cx)),
                    )
                })
                .children(menu.map(|menu| {
                    menu.absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .rounded(ControlSize::Xs.radius(t))
                        .bg(t.color("secondary"))
                }))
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
    if column.stack_says.is_some() && column.edit.is_none() {
        return None;
    }
    match &column.stack_label {
        StackLabel::Own | StackLabel::After => Some(column.name()),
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
