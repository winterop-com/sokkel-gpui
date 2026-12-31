//! The table with columns: its heads, its rows, the head of a group and the detail of a row. The rows that the app
//! loads now are also here.

use std::rc::Rc;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, DragMoveEvent, ElementId, Hsla, MouseButton, Pixels, Role,
    SharedString, Size, Stateful, Window, div, prelude::*, px,
};

use super::column::ColumnWidth;
use super::order::{Entry, Line, bands};
use super::{Cell, ColumnAlign, GAP, GRIP, Inside, Layout, Mode, RowTone, SELECT, TablePage, View, natural_width};
use crate::dot;
use crate::widgets::data::pieces::{Lettering, whole};
use crate::widgets::data::{DragData, DragPreview, RowHeights, fitted, rows_in_view};
use crate::{
    Button, Checkbox, ControlSize, Moved, PaintExt, ResizeEdge, TextExt, TextRole, Tokens, Tooltip, Weight, col,
    context_menu, focus_outline, icons, phrase, ring, row, scrollbar, scrollbar_across, spinner, spoken, text_width,
    tokens, word,
};

/// A step in for each level of a tree.
const LEVEL: Pixels = px(20.0);
/// The narrowest a reader makes a column.
const LEAST: Pixels = px(64.0);
/// The rows held for ones that are on their way, before the first and after the last. A table that
/// fills its container holds as many as fit.
const HELD: (usize, usize) = (6, 3);
/// How much of its cell a placeholder's bar takes, in turn, so that they do not line up.
const BARS: [f32; 4] = [0.4, 0.5, 0.33, 0.6];

/// How wide a cell is on one line.
pub(super) fn cell_width(cell: Cell, t: &Tokens, window: &mut Window, cx: &mut App) -> Pixels {
    match cell.inside {
        Inside::Text(text) if !cell.mono && !cell.strong && cell.lead.is_none() => {
            text_width(&text, TextRole::Body, t, window).ceil()
        }
        _ => {
            let drawn = row().text_role(t, TextRole::Body).child(draw_cell(cell, false, t));
            natural_width(drawn.into_any_element(), window, cx).ceil()
        }
    }
}

/// What a cell says, cut at its width or `wraps`.
pub(super) fn draw_cell(cell: Cell, wraps: bool, t: &Tokens) -> Div {
    let ink = cell.ink.map(|ink| t.color(ink));
    let el = div()
        .min_w_0()
        .when_some(ink, |el, ink| el.text_color(ink))
        .when(cell.strong, |el| el.weight(t, Weight::Medium));
    if let (Some(icon), Inside::Text(_)) = (cell.lead, &cell.inside) {
        let line = px(t.role(TextRole::Body).line_height);
        let icon = row()
            .flex_none()
            .h(line)
            .child(icon.size(px(16.0)).ink(t.color("muted-foreground")));
        let words = Cell { lead: None, ..cell };
        return el
            .flex()
            .items_start()
            .gap(px(8.0))
            .child(icon)
            .child(draw_cell(words, wraps, t));
    }
    match cell.inside {
        Inside::Missing => el.text_color(t.color("muted-foreground")).child("\u{2013}"),
        Inside::Text(text) => el
            .when(!wraps, |el| el.truncate())
            .when(cell.mono, |el| {
                el.code_role(t, TextRole::Body)
                    .when(cell.strong, |el| el.weight(t, Weight::Medium))
            })
            .child(text),
        Inside::Element(element) => el.child(element),
    }
}

/// A row's ground and what lies over it: opaque, so a cell held in place covers what passes under.
struct Ground {
    under: Hsla,
    over: Option<Hsla>,
}

impl<R: 'static> View<R> {
    fn placeholders(&self) -> usize {
        match (self.table.loading, self.lines.is_empty()) {
            (false, _) => 0,
            (_, true) => HELD.0,
            _ => HELD.1,
        }
    }

    /// How tall one of them is, as its rows will be.
    fn placeholder_height(&self, mode: Mode) -> Pixels {
        match mode {
            Mode::Columns => self.row,
            Mode::Grid(_) => self.table.card.as_ref().map_or(px(0.0), |card| card.height) + super::CARD_GAP,
            mode => super::cards::guess(self, mode),
        }
    }

    /// How tall what stands after the rows is, its button being `button` tall.
    fn after(&self, mode: Mode, button: Pixels) -> Pixels {
        let more = self.table.more.is_some() && self.table.more_button;
        let more = if more { button + GAP * 2.0 } else { px(0.0) };
        self.placeholder_height(mode) * self.placeholders() as f32 + more
    }

    pub(super) fn draw_body(self: &Rc<Self>, t: &Tokens) -> AnyElement {
        let (tall, draw) = (self.clone(), self.clone());
        let button = ControlSize::Sm.height(t);
        let height = move |width: Pixels, cx: &App| {
            let layout = tall.layout(width, cx);
            let after = tall.after(layout.mode, button);
            let around = match layout.mode {
                Mode::Cards | Mode::Grid(_) => super::CARD_GAP,
                _ => px(0.0),
            };
            layout.head + around + tall.heights(&layout, cx).0.total() + after
        };
        let draw = move |size, window: &mut Window, cx: &mut App| {
            let t = tokens(window, cx);
            draw.draw_sized(size, &t, window, cx)
        };
        fitted(height, draw).into_any_element()
    }

    /// The heads alone, over what stands in the rows' place.
    pub(super) fn draw_heads_alone(self: &Rc<Self>) -> AnyElement {
        let (tall, draw) = (self.clone(), self.clone());
        let height = move |width: Pixels, cx: &App| tall.layout(width, cx).head;
        fitted(height, move |size, window, cx| {
            let t = tokens(window, cx);
            let layout = draw.layout(size.width, cx);
            draw.tell_mode(layout.mode, window, cx);
            div().children((layout.head > px(0.0)).then(|| draw.draw_heads(&layout, &t, window, cx)))
        })
        .into_any_element()
    }

    fn draw_sized(self: &Rc<Self>, size: Size<Pixels>, t: &Tokens, window: &mut Window, cx: &mut App) -> Div {
        let layout = Rc::new(self.layout(size.width, cx));
        self.tell_mode(layout.mode, window, cx);
        let reveal = self.state.read(cx).reveal.clone();
        let per = match layout.mode {
            Mode::Grid(per) => per,
            _ => 1,
        };
        let line = reveal.as_ref().and_then(|key| match layout.mode {
            Mode::Grid(per) => self
                .flat
                .iter()
                .position(|e| self.keys[e.row] == *key)
                .map(|at| at / per),
            _ => self
                .lines
                .iter()
                .position(|line| matches!(line, Line::Row(entry) if self.keys[entry.row] == *key)),
        });
        let sought = self.state.update(cx, |state, _| state.sought.take());
        if line.is_some() {
            // until its row is among the lines, it waits
            self.state.update(cx, |state, _| state.reveal = None);
            let state = self.state.clone();
            window.defer(cx, move |_, cx| {
                state.update(cx, |state, cx| {
                    state.sought = reveal;
                    cx.notify();
                });
            });
        }
        let (heights, measured) = self.heights(&layout, cx);
        let cards = matches!(layout.mode, Mode::Cards | Mode::Grid(_));
        let around = if cards { super::CARD_GAP } else { px(0.0) };
        let places = heights.clone();
        let (view, shape) = (self.clone(), layout.clone());
        let mut rows = rows_in_view(heights, move |range, _, window, cx| {
            let t = tokens(window, cx);
            range
                .map(|nth| match shape.mode {
                    Mode::Grid(_) => view.draw_grid_line(nth, per, &t, window, cx),
                    Mode::Columns => view.draw_line(nth, &shape, &t, window, cx),
                    mode => view.draw_stacked_line(nth, mode, &shape, &t, window, cx),
                })
                .collect()
        })
        .reveal(line, &self.scroll);
        if measured {
            let (view, stacked) = (self.clone(), layout.mode != Mode::Columns);
            rows = rows.measured(move |nth, height, window, cx| {
                let key = view.line_key(&view.lines[nth], stacked);
                let (state, sought) = (view.state.clone(), sought.clone());
                window.defer(cx, move |_, cx| {
                    state.update(cx, |state, cx| {
                        state.heights.insert(key, height);
                        if state.reveal.is_none() {
                            // it was scrolled to by heights that were guessed
                            state.reveal = sought;
                        }
                        cx.notify();
                    });
                });
            });
        }
        let wide = layout.total > layout.room;
        let drops = self.reorders && !matches!(layout.mode, Mode::Grid(_));
        col()
            .size_full()
            .children((layout.head > px(0.0)).then(|| self.draw_heads(&layout, t, window, cx)))
            .child(
                div()
                    .id("rows")
                    .flex_1()
                    .min_h_0()
                    .when(wide, |el| el.overflow_scroll())
                    .when(!wide, |el| el.overflow_y_scroll())
                    .track_scroll(&self.scroll)
                    .when(drops, |el| {
                        let (over, land) = (self.clone(), self.clone());
                        el.on_drag_move(move |event, _, cx| over.drag_over(event, &places, around, cx))
                            .on_drop(move |drag: &DragData, window, cx| land.drop_row(drag, window, cx))
                    })
                    .child(
                        col()
                            .w(layout.total)
                            .when(cards, |el| el.p(super::CARD_GAP).pb_0())
                            .child(rows)
                            .children(self.draw_after(&layout, size.height, t, cx)),
                    ),
            )
            .child(scrollbar("down", &self.scroll, t))
            .when(wide, |el| el.child(scrollbar_across("across", &self.scroll, t)))
    }

    /// Rows on their way, and the button that asks for more.
    fn draw_after(self: &Rc<Self>, layout: &Layout, view: Pixels, t: &Tokens, cx: &App) -> Vec<AnyElement> {
        let mut after = Vec::new();
        let paint = t.paint("table.base.rest.placeholder");
        let rule = t.paint("table.base.rest.row").rule;
        let fits = (view - layout.head) / self.placeholder_height(layout.mode);
        let count = match self.placeholders() {
            _ if self.table.loading && self.lines.is_empty() => HELD.0.max(fits.ceil() as usize),
            count => count,
        };
        for nth in 0..count {
            let line = match layout.mode {
                Mode::Columns => {
                    let bars = (0..self.shown.len()).map(|place| {
                        let bar = div().h(px(12.0)).w(gpui::relative(0.6)).corner(t, "sm").paint(paint);
                        self.aligned(place, layout.widths[place]).child(bar)
                    });
                    row()
                        .h(self.row)
                        .w_full()
                        .when(self.table.list, |el| el.px(self.pad).gap(GAP))
                        .border_b_1()
                        .when_some(rule, |el, rule| el.border_color(rule))
                        .when(self.table.selectable, |el| el.child(div().flex_none().w(SELECT)))
                        .children(bars)
                }
                mode => self.draw_card_on_its_way(mode, BARS[nth % BARS.len()], layout, t),
            };
            let pulse = Animation::new(std::time::Duration::from_secs(2))
                .repeat()
                .with_max_fps(crate::parts::PULSE_FPS);
            let line = line.with_animation(("placeholder", nth), pulse, |line, at| {
                line.opacity(0.75 + 0.25 * (at * std::f32::consts::TAU).cos())
            });
            after.push(line.into_any_element());
        }
        if let Some(more) = self.table.more.clone().filter(|_| self.table.more_button) {
            let here = self.table.rows.len();
            let left = self
                .table
                .total
                .and_then(|total| total.checked_sub(self.table.rows.len()));
            let words = match left {
                Some(count) => phrase(cx, "dataTable.loadMore", &[("count", count.into())]),
                None => phrase(cx, "dataTable.loadMore", &[]),
            };
            after.push(
                row()
                    .w(layout.room)
                    .justify_center()
                    .py(GAP)
                    .child(
                        Button::new("more-rows", words)
                            .outline()
                            .size(ControlSize::Sm)
                            .disabled(self.table.loading)
                            .on_click(move |_, window, cx| more(&here, window, cx)),
                    )
                    .into_any_element(),
            );
        }
        after
    }

    /// Asks for more rows as the last ones come near.
    pub(super) fn ask_for_more(self: &Rc<Self>, window: &mut Window, cx: &mut App) {
        let table = &self.table;
        let Some(more) = table.more.clone().filter(|_| !table.more_button && !table.loading) else {
            return;
        };
        let bounds = self.scroll.bounds();
        let left = self.scroll.max_offset().y + self.scroll.offset().y;
        let near = bounds.size.height > px(0.0) && left < bounds.size.height;
        let count = table.rows.len();
        let asked = self.state.read(cx).asked;
        if !near {
            // a read that failed is tried again once the end is come to anew
            self.state.update(cx, |state, _| state.asked = None);
        } else if asked != Some(count) {
            self.state.update(cx, |state, _| state.asked = Some(count));
            window.defer(cx, move |window, cx| more(&count, window, cx));
        }
    }

    /// A box as wide as a column, its content aligned as the column is.
    fn aligned(&self, place: usize, width: Pixels) -> Div {
        row()
            .flex_none()
            .w(width)
            .h_full()
            .when(!self.table.list, |el| el.px(px(12.0)))
            .map(|el| match self.column(place).align {
                ColumnAlign::Start => el,
                ColumnAlign::Center => el.justify_center(),
                ColumnAlign::End => el.justify_end(),
            })
    }

    /// The columns' blocks in a line: the select box and the first column at the start, the row's
    /// controls at the end, both held in place in a table wider than its room.
    fn place(
        &self,
        line: Stateful<Div>,
        layout: &Layout,
        ground: Ground,
        start: Div,
        middle: Vec<AnyElement>,
        end: Option<Div>,
        t: &Tokens,
    ) -> Stateful<Div> {
        let rule = t.color("border");
        let list = self.table.list;
        let line = line
            .flex()
            .flex_row()
            .items_center()
            .relative()
            .w(layout.total)
            .when(list, |el| el.px(self.pad).gap(GAP));
        if layout.total <= layout.room || list {
            let end = end.map(|end| end.when(!list, |el| el.border_l_1().border_color(rule)));
            return line
                .child(start.when(!list, |el| el.border_r_1().border_color(rule)))
                .children(middle)
                .children(end);
        }
        let first = layout.widths[0] + if self.table.selectable { SELECT } else { px(0.0) };
        let x = -self.scroll.offset().x;
        let held = |inside: Div| {
            div().absolute().top_0().bottom_0().bg(ground.under).child(
                div()
                    .size_full()
                    .when_some(ground.over, |el, over| el.bg(over))
                    .child(inside.size_full()),
            )
        };
        let start = start.border_r_1().border_color(rule);
        let start = if self.table.auto_rows {
            // in the row's flow, so that the row is as tall as it: last, to be drawn over the
            // others, and brought back to the front
            div()
                .flex()
                .flex_none()
                .self_stretch()
                .relative()
                .left(x)
                .ml(-layout.total + self.end)
                .w(first)
                .bg(ground.under)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .when_some(ground.over, |el, over| el.bg(over))
                        .child(start.flex_1()),
                )
        } else {
            held(start).left(x).w(first)
        };
        line.child(div().flex_none().w(first))
            .children(middle)
            .child(start)
            .children(end.map(|end| {
                held(end.border_l_1().border_color(rule))
                    .left(x + layout.room - self.end)
                    .w(self.end)
            }))
    }

    fn draw_heads(self: &Rc<Self>, layout: &Layout, t: &Tokens, window: &mut Window, cx: &mut App) -> Div {
        let paint = t.paint("table.base.rest.head");
        let ground = Ground {
            under: t.color("card"),
            over: paint.ground,
        };
        let chosen = self.head(cx).filter(|_| self.focused && self.keyboard);
        let bands = bands(
            &self
                .shown
                .iter()
                .map(|at| self.table.columns[*at].band.clone())
                .collect::<Vec<_>>(),
        );
        let banded = bands.iter().any(|(band, ..)| band.is_some());
        let height = layout.head - if banded { self.head } else { px(0.0) };
        let mut cells: Vec<Div> = (0..self.shown.len())
            .map(|place| {
                let id = &self.column(place).id;
                let marked = chosen.as_ref() == Some(id);
                self.draw_head(place, layout.widths[place], marked, t, window, cx)
            })
            .collect();
        let first = cells.remove(0);
        let start = row()
            .flex_none()
            .h_full()
            .when(self.table.list, |el| el.gap(GAP))
            .when(self.table.selectable, |el| el.child(self.draw_select_all(t, cx)))
            .child(first);
        let end = (self.end > px(0.0)).then(|| div().flex_none().h_full().w(self.end));
        let line = div().id("heads").role(Role::Row).h(height);
        let line = self.place(
            line,
            layout,
            ground,
            start,
            cells.into_iter().map(IntoElement::into_any_element).collect(),
            end,
            t,
        );
        let x = self.scroll.offset().x;
        div()
            .flex_none()
            .w_full()
            .h(layout.head)
            .overflow_hidden()
            .paint(paint)
            .border_b_1()
            .when_some(paint.rule, |el, rule| el.border_color(rule))
            .column_head(t)
            .child(
                col()
                    .relative()
                    .left(x)
                    .w(layout.total)
                    .h_full()
                    .when(banded, |el| el.child(self.draw_bands(&bands, layout, t)))
                    .child(line.min_h_0()),
            )
    }

    fn draw_bands(&self, bands: &[(Option<SharedString>, usize, usize)], layout: &Layout, t: &Tokens) -> Div {
        let list = self.table.list;
        let gap = if list { GAP } else { px(0.0) };
        row()
            .flex_none()
            .h(self.head)
            .when(list, |el| el.px(self.pad).gap(GAP))
            .when(self.table.selectable, |el| el.child(div().flex_none().w(SELECT)))
            .children(bands.iter().map(|(band, from, span)| {
                let width: Pixels = layout.widths[*from..from + span].iter().copied().sum();
                row()
                    .flex_none()
                    .h_full()
                    .w(width + gap * (span - 1) as f32)
                    .justify_center()
                    .when(band.is_some(), |el| el.border_b_1().border_color(t.color("border")))
                    .children(band.clone().map(|band| div().truncate().child(band)))
            }))
    }

    fn draw_head(
        self: &Rc<Self>,
        place: usize,
        width: Pixels,
        marked: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let column = self.column(place);
        let sorted = self.sort.as_ref().filter(|sort| sort.column == column.id);
        let end = column.align == ColumnAlign::End;
        // it wraps between its words only: one word too wide for the column is cut
        let lines = if column.header.contains(' ') { 2 } else { 1 };
        let name = div().id("name").min_w_0().child(column.header.clone());
        let name = if lines == 1 {
            name.truncate()
        } else {
            name.line_clamp(lines)
        };
        let id = ElementId::from((self.table.id.clone(), "head"));
        let face = Lettering::sans(t.role(TextRole::ColumnHead), t);
        let name = match &column.head {
            Some(head) => (head.draw)(window, cx),
            None => whole((id, column.id.clone()), &column.header, face, lines, name, window, cx).into_any_element(),
        };
        let content = match &column.sort {
            None => name,
            Some(_) => {
                let arrow = sorted.map(|sort| {
                    let icon = if sort.ascending {
                        icons::ARROW_UP
                    } else {
                        icons::ARROW_DOWN
                    };
                    icon.size(px(14.0))
                });
                let (view, id) = (self.clone(), column.id.clone());
                row()
                    .id("sort")
                    .role(Role::Button)
                    .aria_label(column.name())
                    .relative()
                    .min_w_0()
                    .gap(px(4.0))
                    .when(end, |el| el.flex_row_reverse().text_right())
                    .cursor_pointer()
                    .hover(|el| el.text_color(t.color("foreground")))
                    .when(sorted.is_some(), |el| {
                        el.paint(crate::Paint {
                            ground: None,
                            ..t.paint("table.base.sorted.head")
                        })
                    })
                    .on_click(move |_, window, cx| {
                        window.focus(&view.focus, cx);
                        view.turn_sort(&id, window, cx);
                    })
                    .child(name)
                    .children(arrow)
                    .when(marked, |el| el.child(ring(focus_outline(t), t.radius("sm"), px(0.0))))
                    .child(crate::probe(column.name()))
                    .into_any_element()
            }
        };
        let resizes = self.table.resizable && column.resizable;
        let edge = resizes.then(|| {
            let (view, id) = (self.clone(), column.id.clone());
            let grip = if place == 0 && self.grips { GRIP } else { px(0.0) };
            let least = match column.width {
                ColumnWidth::Fixed(width) => width + grip,
                ColumnWidth::Share { least, .. } => least + grip,
                ColumnWidth::Content { .. } => self.heads[place],
            };
            ResizeEdge::new(
                "edge",
                phrase(cx, "dataTable.resize", &[("column", column.name().into())]),
                width,
            )
            .tab_stop(false)
            .limits(LEAST, Pixels::MAX)
            .reset(least)
            .on_change(move |size, _, cx| {
                let size = *size;
                view.update(cx, |state| {
                    if size == least {
                        state.widths.remove(&id);
                    } else {
                        state.widths.insert(id.clone(), size);
                    }
                });
            })
        });
        div().relative().flex_none().h_full().w(width).child(
            self.aligned(place, width)
                .id(("head", self.shown[place]))
                .role(Role::ColumnHeader)
                // over the row's words, not over its grip
                .when(place == 0 && self.grips, |el| el.child(div().flex_none().w(GRIP)))
                .child(content)
                .children(edge),
        )
    }

    fn draw_select_all(self: &Rc<Self>, _: &Tokens, cx: &App) -> Div {
        let on = match self.selected.is_empty() {
            true => 0,
            false => self.flat.iter().filter(|entry| self.is_selected(entry.row)).count(),
        };
        let words = word(cx, "dataTable.selectAll");
        self.draw_box("all", words, self.flat.len(), on, |view| {
            view.flat.iter().map(|entry| view.keys[entry.row].clone()).collect()
        })
    }

    fn is_selected(&self, row: usize) -> bool {
        self.selected.contains(&self.keys[row])
    }

    /// The box that chooses the `count` rows of `keys`, `on` of which are chosen.
    pub(super) fn draw_box(
        self: &Rc<Self>,
        id: &'static str,
        label: SharedString,
        count: usize,
        on: usize,
        keys: impl Fn(&Self) -> Vec<SharedString> + 'static,
    ) -> Div {
        let view = self.clone();
        let all = on == count && on > 0;
        row().flex_none().w(SELECT).h_full().justify_center().child(
            Checkbox::new(id, label)
                .tab_stop(false)
                .checked(all)
                .indeterminate(on > 0 && !all)
                .on_change(move |_, window, cx| view.change_selection(keys(&view), !all, window, cx)),
        )
    }

    pub(super) fn row_box(self: &Rc<Self>, entry: &Entry, cx: &App) -> Checkbox {
        let view = self.clone();
        let own = self.is_selected(entry.row);
        let some = || {
            self.kept
                .tree
                .with_under(entry.row)
                .iter()
                .any(|row| self.is_selected(*row))
        };
        let entry = *entry;
        Checkbox::new("box", word(cx, "dataTable.selectRow"))
            .tab_stop(false)
            .checked(own)
            .indeterminate(!own && !self.selected.is_empty() && some())
            .on_change(move |_, window, cx| view.toggle(&entry, window.modifiers().shift, window, cx))
    }

    pub(super) fn tone(&self, entry: &Entry) -> Option<RowTone> {
        self.table.tone.as_ref().and_then(|tone| tone(self.data(entry)))
    }

    /// The state a row is painted in, `row` or `card`.
    pub(super) fn row_state(&self, entry: &Entry) -> &'static str {
        let key = &self.keys[entry.row];
        match self.tone(entry) {
            _ if self.selected.contains(key) => "selected",
            _ if self.table.opened.as_ref() == Some(key) => "opened",
            Some(RowTone::Critical) => "toneCritical",
            Some(RowTone::Warning) => "toneWarning",
            _ => "rest",
        }
    }

    fn draw_line(
        self: &Rc<Self>,
        nth: usize,
        layout: &Layout,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        match &self.lines[nth] {
            // without a column there is nothing to say of a row
            _ if self.shown.is_empty() => div().into_any_element(),
            Line::Group { name, rows, folded } => self.draw_group(name, rows, *folded, layout, t, cx),
            Line::Detail(row) => self.draw_detail(*row, layout.room, t, window, cx),
            Line::Refused(entry) => {
                let start = if self.table.selectable { SELECT } else { px(0.0) };
                self.draw_refused(entry, start, t, cx).h(self.row).into_any_element()
            }
            Line::Row(entry) => self.draw_row(nth, entry, layout, t, window, cx),
        }
    }

    /// Under a branch whose children did not come: that they did not, and Try again.
    pub(super) fn draw_refused(self: &Rc<Self>, entry: &Entry, start: Pixels, t: &Tokens, cx: &App) -> Stateful<Div> {
        let (view, each) = (self.clone(), *entry);
        let rule = t.paint("table.base.rest.row").rule;
        row()
            .id(SharedString::from(format!("{} refused", self.keys[entry.row])))
            .w_full()
            .pl(start + self.pad + LEVEL * (entry.depth + 1) as f32 + px(24.0))
            .pr(self.pad)
            .gap(px(8.0))
            .border_b_1()
            .when_some(rule, |el, rule| el.border_color(rule))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(t.color("critical"))
                    .child(word(cx, "pageState.refused")),
            )
            .child(
                Button::new("again", word(cx, "pageState.retry"))
                    .icon(icons::ROTATE_CW)
                    .ghost()
                    .size(ControlSize::Xs)
                    .on_click(move |_, window, cx| view.ask_again(&each, window, cx)),
            )
    }

    fn draw_row(
        self: &Rc<Self>,
        nth: usize,
        entry: &Entry,
        layout: &Layout,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let key = self.keys[entry.row].clone();
        let auto = self.table.auto_rows;
        let state = self.row_state(entry);
        let paint = t.paint(&format!("table.base.{state}.row"));
        let hover = t.paint("table.base.hover.row").ground;
        let now = self.state.read(cx);
        let over = now.over.as_ref() == Some(&key) && !cx.has_active_drag();
        let on = self.is_active(entry, cx);
        let menu = now.menu.as_ref() == Some(&key);
        let washed = on && self.edits && self.table.cell_focus == super::CellFocus::Row;
        let dragged = now.dragged.as_ref() == Some(&key) && cx.has_active_drag();
        let zebra = t.try_color("table-zebra").filter(|_| state == "rest" && nth % 2 == 1);
        let lights = self.table.hover && state != "selected" && state != "opened";
        let ground = Ground {
            under: zebra.or(paint.ground).unwrap_or(t.color("card")),
            over: hover.filter(|_| (over || menu || washed) && lights),
        };

        let dim = self.tone(entry) == Some(RowTone::Muted);
        let mut cells: Vec<Div> = (0..self.shown.len())
            .map(|place| {
                let cell = self.draw_row_cell(place, entry, layout.widths[place], on, t, window, cx);
                cell.when(dim, |el| el.opacity(0.6))
            })
            .collect();
        let first = cells.remove(0);
        let start = row()
            .flex_none()
            .h_full()
            .when(auto, |el| el.h_auto().self_stretch())
            .when(self.table.list, |el| el.gap(GAP))
            .when(self.table.selectable, |el| {
                el.child(
                    row()
                        .flex_none()
                        .w(SELECT)
                        .h_full()
                        .justify_center()
                        .child(self.row_box(entry, cx)),
                )
            })
            .child(first);
        // a menu asked for by a key opens at the row's end, whether or not it has a button there
        let end = (self.end > px(0.0) || menu).then(|| {
            row()
                .flex_none()
                .h_full()
                .when(auto, |el| el.h_auto().self_stretch())
                .w(self.end)
                .justify_end()
                .when(!self.table.list && self.end > px(0.0), |el| el.pr(px(6.0)))
                .child(self.draw_controls(entry, over || on, false, t, window, cx))
        });
        let line_el = div()
            .id(key.clone())
            .role(Role::Row)
            .aria_label(self.row_name(entry))
            .aria_row_index(entry.place + 1)
            .aria_selected(self.selected.contains(&key))
            // the grid keeps the focus, and a screen reader reads the row that the keys are on
            .when(on, |el| el.aria_active_descendant())
            .when(entry.branch, |el| el.aria_expanded(entry.open))
            .when(auto, |el| el.min_h(self.row))
            .when(!auto, |el| el.h(self.row))
            .border_b_1()
            .when_some(paint.rule, |el, rule| el.border_color(rule))
            .bg(ground.under)
            .when(dragged, |el| el.opacity(0.4));
        let line_el = match ground.over {
            Some(over) => line_el.bg(over),
            None => line_el,
        };
        let cells = cells.into_iter().map(IntoElement::into_any_element).collect();
        let marks = on && self.keyboard && !self.edits;
        let line_el = self
            .place(line_el, layout, ground, start, cells, end, t)
            .when(marks, |el| {
                let ring = t.paint("table.base.active+focus.row").ring;
                let color = ring.map_or(t.color("ring"), |(color, _)| color);
                el.child(div().absolute().left_0().top_0().bottom_0().w(px(2.0)).bg(color))
            })
            .children(self.drop_line(entry, px(0.0), t, cx));
        self.pressed(line_el, entry, window, cx)
    }

    /// Where the dragged row would go, over this one or under the last; `gap` stands between them.
    pub(super) fn drop_line(&self, entry: &Entry, gap: Pixels, t: &Tokens, cx: &App) -> Option<Div> {
        let to = self.state.read(cx).drop.filter(|_| cx.has_active_drag())?;
        let bar = div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(2.0))
            .paint(t.paint("table.base.rest.dropLine"));
        let by = -(gap / 2.0 + px(1.0));
        if to == entry.place {
            Some(bar.top(by))
        } else {
            (to == entry.place + 1 && to == self.flat.len()).then(|| bar.bottom(by))
        }
    }

    /// What a press, the pointer and a right-click do on a row or its card.
    pub(super) fn pressed(
        self: &Rc<Self>,
        el: Stateful<Div>,
        entry: &Entry,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (view, state, entry) = (self.clone(), self.state.clone(), *entry);
        let key = self.keys[entry.row].clone();
        let (here, asked) = (state.clone(), key.clone());
        let el = el
            .when(self.pressable(), |el| el.cursor_pointer())
            // the keyboard goes on from the row whose menu was asked for
            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                here.update(cx, |state, cx| {
                    state.head = None;
                    state.active = Some(asked.clone());
                    cx.notify();
                });
            })
            .on_hover(move |inside, _, cx| {
                state.update(cx, |state, cx| {
                    if *inside {
                        state.over = Some(key.clone());
                    } else if state.over.as_ref() == Some(&key) {
                        state.over = None;
                    }
                    cx.notify();
                });
            })
            .on_click(move |event, window, cx| view.press(&entry, event.modifiers(), window, cx))
            .child(crate::probe(self.row_name(&entry)));
        match self.actions(&entry) {
            Some(actions) => {
                let id = (gpui::ElementId::from(self.keys[entry.row].clone()), "menu");
                context_menu(id, el, super::actions::menu_items(actions), window, cx).into_any_element()
            }
            None => el.into_any_element(),
        }
    }

    /// What a row is called.
    pub(super) fn row_name(&self, entry: &Entry) -> SharedString {
        match &self.table.name {
            Some(name) => name(self.data(entry)),
            None => self.keys[entry.row].clone(),
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn draw_row_cell(
        self: &Rc<Self>,
        place: usize,
        entry: &Entry,
        width: Pixels,
        on: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let column = self.column(place);
        let auto = self.table.auto_rows;
        let fill = column.fill.as_ref().and_then(|fill| fill(self.data(entry)));
        let el = self
            .aligned(place, width)
            // as tall as its words, so that it stands in the middle of a taller row
            .when(auto, |el| el.h_auto().items_start().py(px(8.0)))
            .when(column.align == ColumnAlign::End, |el| el.tabular())
            // the color goes over the whole height of a taller row
            .when(auto && fill.is_some(), |el| el.self_stretch().items_center())
            .when_some(fill, |el, fill| {
                if fill.solid {
                    el.bg(fill.color).text_color(t.color("on-fill"))
                } else {
                    el.bg(fill.color.opacity(0.24))
                }
            });
        if column.edit.is_some() {
            return self.draw_edit_cell(el, place, entry, on, t, window, cx);
        }
        let cell = (column.cell)(self.data(entry), window, cx);
        let part = matches!(cell.inside, Inside::Element(_));
        el.when(place == 0, |el| {
            el.children(self.draw_grip(entry, t, cx))
                .children(self.draw_opener(entry, t, window, cx))
        })
        // the whole of its column, for a part that lays itself out by its room, with one that
        // does not no wider than itself and a long one cut to the column
        .child(
            draw_cell(cell, auto, t)
                .when(auto || part, |el| match column.align {
                    ColumnAlign::Start => el.flex_1().justify_start(),
                    ColumnAlign::Center => el.flex_1().justify_center().text_center(),
                    ColumnAlign::End => el.flex_1().justify_end().text_right(),
                })
                .when(part, |el| el.flex().items_center()),
        )
    }

    /// What opens a branch or a detail, stepped in by its level.
    pub(super) fn draw_opener(
        self: &Rc<Self>,
        entry: &Entry,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Div> {
        self.opens.then(|| {
            let (view, each) = (self.clone(), *entry);
            let icon = if entry.open {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            };
            let words = match &self.table.expand_label {
                Some(label) => label(self.data(entry), entry.open),
                None if entry.open => word(cx, "dataTable.collapse"),
                None => word(cx, "dataTable.expand"),
            };
            let named: SharedString = match self.table.expand_label {
                Some(_) => words.clone(),
                None => format!("{words} {}", self.row_name(entry)).into(),
            };
            let room = row().flex_none().ml(LEVEL * entry.depth as f32).mr(px(4.0));
            if entry.waiting {
                let turning = row().square(px(20.0)).justify_center().child(
                    spoken("loading", word(cx, "dataTable.loadingChildren")).around(spinner("waiting", px(14.0))),
                );
                return room.child(turning);
            }
            if !entry.branch {
                return room.child(div().square(px(20.0)));
            }
            let opener = row()
                .id("opener")
                .role(Role::Button)
                .aria_label(named.clone())
                .aria_expanded(entry.open)
                .relative()
                .square(px(20.0))
                .justify_center()
                .corner(t, "sm")
                .text_color(t.color("muted-foreground"))
                .cursor_pointer()
                .hover(|el| el.bg(t.color("hover")).text_color(t.color("foreground")))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    view.set_open(&each, !each.open, window, cx);
                })
                .child(icon.size(px(14.0)))
                .child(crate::probe(named));
            let id = (ElementId::from(self.keys[entry.row].clone()), "opener");
            room.child(Tooltip::new(words).on(id, false, opener, window, cx))
        })
    }

    pub(super) fn draw_grip(&self, entry: &Entry, t: &Tokens, cx: &App) -> Option<Stateful<Div>> {
        self.grips.then(|| {
            let name = self.row_name(entry);
            let words = phrase(cx, "dataTable.moveRow", &[("row", name.clone().into())]);
            let kind = self.table.drag_kind.clone().unwrap_or("row".into());
            let drag = DragData::new(kind, self.keys[entry.row].clone(), name).from(&self.table.id);
            row()
                .id("grip")
                .role(Role::Button)
                .aria_label(words.clone())
                .relative()
                .flex_none()
                .w(px(22.0))
                .h(px(22.0))
                .ml(px(-6.0))
                .mr(GRIP - px(16.0))
                .justify_center()
                .corner(t, "sm")
                .text_color(t.color("muted-foreground"))
                .cursor_grab()
                .hover(|el| el.bg(t.color("hover")).text_color(t.color("foreground")))
                .on_click(|_, _, cx| cx.stop_propagation())
                .on_drag(drag, DragPreview::new)
                .child(icons::GRIP_VERTICAL.size(px(14.0)))
                .child(crate::probe(words))
        })
    }

    fn drag_over(&self, event: &DragMoveEvent<DragData>, places: &RowHeights, around: Pixels, cx: &mut App) {
        let drag = event.drag(cx).clone();
        let mine = drag.from.as_ref() == Some(&self.table.id);
        let inside = event.bounds.contains(&event.event.position);
        let y = event.event.position.y - event.bounds.top() - self.scroll.offset().y - around;
        let past = |(nth, line): &(usize, &Line)| {
            matches!(line, Line::Row(_)) && places.start(*nth) + places.height(*nth) / 2.0 < y
        };
        let to = (mine && inside).then(|| self.lines.iter().enumerate().filter(past).count());
        let dragged = mine.then_some(drag.id);
        let now = self.state.read(cx);
        if now.drop != to || now.dragged != dragged {
            self.update(cx, |state| {
                state.drop = to;
                state.dragged = dragged;
            });
        }
    }

    fn drop_row(&self, drag: &DragData, window: &mut Window, cx: &mut App) {
        let to = self.state.update(cx, |state, cx| {
            cx.notify();
            state.dragged = None;
            state.drop.take()
        });
        let from = self.flat.iter().position(|entry| self.keys[entry.row] == drag.id);
        if let (Some(to), Some(from)) = (to, from) {
            self.move_row(from, if to > from { to - 1 } else { to }, window, cx);
        }
    }

    pub(super) fn move_row(&self, from: usize, to: usize, window: &mut Window, cx: &mut App) {
        let Some(moved) = self.table.on_move.clone().filter(|_| from != to && self.reorders) else {
            return;
        };
        let entry = &self.flat[from];
        // counted over the pages before this one
        let start = self.page.map_or(0, TablePage::start);
        let said = phrase(
            cx,
            "dataTable.rowMoved",
            &[
                ("row", self.row_name(entry).into()),
                ("place", (start + to + 1).into()),
                ("count", self.count.into()),
            ],
        );
        let key = self.keys[entry.row].clone();
        let step = Moved {
            id: key.clone(),
            from: start + from,
            to: start + to,
        };
        self.update(cx, |state| {
            state.said = said;
            state.moves += 1;
            state.active = Some(key.clone());
            state.reveal = Some(key);
        });
        moved(&step, window, cx);
    }

    fn draw_group(
        self: &Rc<Self>,
        name: &SharedString,
        rows: &[usize],
        folded: bool,
        layout: &Layout,
        t: &Tokens,
        cx: &mut App,
    ) -> AnyElement {
        let paint = t.paint("table.base.rest.groupHead");
        let of: Vec<&R> = rows.iter().map(|row| &self.table.rows[*row]).collect();
        let totals: Vec<Option<Cell>> = (0..self.shown.len())
            .map(|place| self.column(place).aggregate.as_ref().map(|says| says(&of)))
            .collect();
        // the name runs on over the columns that say nothing of the group
        let runs = totals.iter().skip(1).take_while(|total| total.is_none()).count() + 1;
        let gap = if self.table.list { GAP } else { px(0.0) };
        let width: Pixels = layout.widths[..runs].iter().copied().sum::<Pixels>() + gap * (runs - 1) as f32;
        let lead = row()
            .flex_none()
            .h_full()
            .w(width)
            .when(!self.table.list, |el| el.px(px(12.0)))
            .child(self.draw_group_name(name, rows, folded, t, cx));
        let cells = totals.into_iter().enumerate().skip(runs).map(|(place, total)| {
            let cell = total.map(|total| draw_cell(total, false, t));
            self.aligned(place, layout.widths[place]).tabular().children(cell)
        });
        row()
            .id(SharedString::from(format!("group {name}")))
            .role(Role::Row)
            .w(layout.total)
            .h(self.row)
            .border_b_1()
            .paint(paint)
            .when_some(paint.rule, |el, rule| el.border_color(rule))
            .column_head(t)
            .when(self.table.list, |el| el.px(self.pad).gap(GAP))
            .when(self.table.selectable, |el| el.child(self.group_box(rows, cx)))
            .child(lead)
            .children(cells)
            .into_any_element()
    }

    pub(super) fn group_box(self: &Rc<Self>, rows: &[usize], cx: &App) -> Div {
        let on = rows.iter().filter(|row| self.is_selected(**row)).count();
        let of = rows.to_vec();
        self.draw_box(
            "group-box",
            word(cx, "dataTable.selectGroup"),
            rows.len(),
            on,
            move |view| of.iter().map(|row| view.keys[*row].clone()).collect(),
        )
    }

    /// A group's name with its count, pressed to fold it.
    pub(super) fn draw_group_name(
        self: &Rc<Self>,
        name: &SharedString,
        rows: &[usize],
        folded: bool,
        t: &Tokens,
        cx: &App,
    ) -> Stateful<Div> {
        let icon = if folded {
            icons::CHEVRON_RIGHT
        } else {
            icons::CHEVRON_DOWN
        };
        let (view, key) = (self.clone(), name.clone());
        let named = self.table.groups.iter().find(|group| group.key == *name);
        let mark = named.and_then(|group| group.dot);
        let name = match (named, &self.table.group_label) {
            (Some(group), _) => group.label.clone(),
            (None, Some(label)) => label(name),
            (None, None) => name.clone(),
        };
        let words = phrase(cx, "dataTable.foldGroup", &[("folded", folded.to_string().into())]);
        row()
            .id("fold")
            .role(Role::Button)
            .aria_label(format!("{words} {name}"))
            .aria_expanded(!folded)
            .relative()
            .min_w_0()
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                view.turn_fold(&key, window, cx);
            })
            .child(
                row()
                    .square(px(20.0))
                    .mr(px(4.0))
                    .justify_center()
                    .text_color(t.color("muted-foreground"))
                    .child(icon.size(px(14.0))),
            )
            .children(mark.map(|color| div().mr(px(8.0)).child(dot(px(8.0), color))))
            .child(div().min_w_0().truncate().child(name.clone()))
            .child(
                div()
                    .flex_none()
                    .ml(px(8.0))
                    .code_role(t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child(phrase(cx, "dataTable.groupCount", &[("count", rows.len().into())])),
            )
            .child(crate::probe(name.clone()))
    }

    fn draw_detail(&self, at: usize, room: Pixels, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let detail = self
            .table
            .detail
            .as_ref()
            .map(|detail| detail(&self.table.rows[at], window, cx));
        let rule = t.paint("table.base.rest.row").rule;
        let start = if self.table.selectable { SELECT } else { px(0.0) };
        div()
            .id(SharedString::from(format!("{} detail", self.keys[at])))
            .w(room)
            .pl(start + px(36.0))
            .pr(px(12.0))
            .py(px(12.0))
            .border_b_1()
            .when_some(rule, |el, rule| el.border_color(rule))
            .children(detail)
            .into_any_element()
    }

    /// A refused save's words over its cell.
    pub(super) fn why(
        &self,
        entry: &Entry,
        el: Stateful<Div>,
        why: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let id = (gpui::ElementId::from(self.keys[entry.row].clone()), "why");
        let words = format!("{}. {why}", word(cx, "dataTable.saveFailed"));
        let el = el.child(spoken("refused", words).urgent(true));
        Tooltip::new(why).on(id, false, el, window, cx).into_any_element()
    }
}

trait ColumnHead: gpui::Styled + Sized {
    fn column_head(self, t: &Tokens) -> Self {
        self.text_role(t, TextRole::ColumnHead)
            .text_color(t.color("table-head-ink"))
    }
}

impl<E: gpui::Styled> ColumnHead for E {}
