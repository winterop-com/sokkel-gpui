//! Cells that the user edits in their place. Each cell has its own save.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, Entity, Focusable as _, MouseButton, Pixels, Role, SharedString, Stateful, Subscription,
    TextAlign, Window, div, point, prelude::*, px,
};
use gpui_base::input::{Input, InputBaseState, InputModeKind, Textarea};

use super::order::Entry;
use super::rows::draw_cell;
use super::{CellEditor, CellSave, SavedCell, View};
use crate::dates::{ISO_DATE, format_date, format_time, read_date, read_time_in, times_of_day};
use crate::numbers::{plain_in, ungrouped_in};
use crate::widgets::forms::{TimeList, clock_format};
use crate::widgets::text_field::{name_input, style_input};
use crate::{
    Align, ControlSize, DayPicker, InputEvent, InputState, Paint, Place, Popover, PopoverHandle, Select, SelectOption,
    Side, TextExt, TextRole, TextareaState, TimeFormat, Tokens, attach, icons, locale, popup_surface, row, spinner,
    spoken, word,
};

/// The mark of the active cell while the table has the focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellFocus {
    /// A line along the bottom of the cell.
    #[default]
    Underline,
    Ring,
    /// A light ring on a cell with a light tint.
    Soft,
    /// A light line along the bottom of the cell, with a light tint on its row.
    Row,
}

#[derive(Clone)]
enum Draft {
    Line(Entity<InputState>),
    Lines(Entity<TextareaState>),
}

impl Draft {
    fn value(&self, cx: &App) -> SharedString {
        match self {
            Draft::Line(input) => input.read(cx).value(),
            Draft::Lines(input) => input.read(cx).value(),
        }
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        match self {
            Draft::Line(input) => input.focus_handle(cx).is_focused(window),
            Draft::Lines(input) => input.focus_handle(cx).is_focused(window),
        }
    }

    fn style(&self, name: SharedString, paint: Paint, t: &Tokens, cx: &mut App) {
        match self {
            Draft::Line(input) => {
                style_input(input, paint, t, cx);
                name_input(input, Role::TextInput, name, cx);
            }
            Draft::Lines(input) => {
                style_input(input, paint, t, cx);
                name_input(input, Role::MultilineTextInput, name, cx);
            }
        }
    }
}

impl CellEditor {
    /// A value as its editor writes it: a number with the decimal mark of `locale`, a day in the format `date`, a time
    /// on `clock`.
    fn write(&self, value: SharedString, locale: &str, date: &str, clock: &TimeFormat) -> SharedString {
        match self {
            CellEditor::Number => ungrouped_in(&value, locale).into(),
            CellEditor::Date(_) => read_date(&value, ISO_DATE).map_or(value, |day| format_date(day, date).into()),
            CellEditor::Time if !value.is_empty() => format_time(&value, clock).into(),
            _ => value,
        }
    }

    /// What is typed as the column keeps it, or the word that refuses it. A number is kept as plain digits with a point.
    fn read(&self, typed: &str, locale: &str, date: &str, clock: &TimeFormat) -> Result<SharedString, &'static str> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Ok(SharedString::default());
        }
        match self {
            CellEditor::Number => plain_in(typed, locale).map(Into::into).ok_or("dataTable.notNumber"),
            CellEditor::Date(_) => match read_date(typed, date) {
                Some(day) => Ok(day.to_string().into()),
                None => Err("dateField.unreadable"),
            },
            CellEditor::Time => read_time_in(typed, clock).map(Into::into).ok_or("timeField.unreadable"),
            _ => Ok(typed.to_owned().into()),
        }
    }

    /// Whether a key opens it with what the key types.
    fn takes(&self, typed: &str) -> bool {
        match self {
            CellEditor::Choice(_) => false,
            CellEditor::Date(_) | CellEditor::Time => typed.is_empty(),
            _ => true,
        }
    }
}

/// The cell whose editor is open.
pub(super) struct Editing {
    row: SharedString,
    column: SharedString,
    draft: Option<Draft>,
    /// Whether its calendar or its list of times is open.
    picks: bool,
    refusal: Option<SharedString>,
    _heard: Option<Subscription>,
}

/// What a cell refused when it was left, and why: kept until it is put right or given up.
#[derive(Clone)]
pub(super) struct Refused {
    typed: SharedString,
    why: SharedString,
}

impl<R: 'static> View<R> {
    fn editing<'a>(&self, entry: &Entry, column: &SharedString, cx: &'a App) -> Option<&'a Editing> {
        let editing = self.state.read(cx).editing.as_ref()?;
        (editing.row == self.keys[entry.row] && editing.column == *column).then_some(editing)
    }

    pub(super) fn edits_now(&self, entry: &Entry, column: &SharedString, cx: &App) -> bool {
        self.editing(entry, column, cx).is_some()
    }

    /// The shown columns that can be edited, by place.
    fn editable(&self) -> Vec<usize> {
        (0..self.shown.len())
            .filter(|place| self.column(*place).edit.is_some())
            .collect()
    }

    /// Whether this row's cell in the column at `place` can be edited.
    pub(super) fn takes_edit(&self, entry: &Entry, place: usize) -> bool {
        self.column(place)
            .edit
            .as_ref()
            .is_some_and(|edit| edit.takes(self.data(entry)))
    }

    /// The place of the active cell's column.
    pub(super) fn cell_place(&self, cx: &App) -> Option<usize> {
        let active = self.state.read(cx).cell.clone();
        let found = active.and_then(|id| (0..self.shown.len()).find(|place| self.column(*place).id == id));
        found.or_else(|| self.editable().first().copied())
    }

    /// Opens a cell's editor on its value, or on what was typed.
    pub(super) fn start_edit(
        self: &Rc<Self>,
        entry: &Entry,
        place: usize,
        typed: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let column = self.column(place);
        let Some(edit) = column.edit.as_ref().filter(|edit| edit.takes(self.data(entry))) else {
            return;
        };
        let clock = clock_format(edit.twelve, false, cx);
        let (key, id) = (self.keys[entry.row].clone(), column.id.clone());
        let cell = (key.clone(), id.clone());
        let refused = self.state.read(cx).refused.get(&cell).cloned();
        let refused = refused.filter(|_| typed.is_none());
        let value = match (&typed, &refused) {
            (Some(typed), _) => typed.clone().into(),
            (None, Some(refused)) => refused.typed.clone(),
            (None, None) => {
                let value = (edit.value)(self.data(entry));
                edit.editor.write(value, locale(cx), &edit.date, &clock)
            }
        };
        let hint: SharedString = match edit.editor {
            CellEditor::Date(_) => edit.date.to_lowercase().into(),
            CellEditor::Time if edit.twelve => format!("h:mm {}", clock.periods[0]).into(),
            CellEditor::Time => "hh:mm".into(),
            _ => SharedString::default(),
        };
        let all = typed.is_none();
        let end = column.align == super::ColumnAlign::End;
        let (draft, heard) = match edit.editor {
            CellEditor::Choice(_) => (None, None),
            CellEditor::Multiline => {
                let area = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 9).default_value(value));
                let heard = self.begin(&area, false, false, window, cx);
                (Some(Draft::Lines(area)), Some(heard))
            }
            _ => {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(value));
                let heard = self.begin(&input, all, end, window, cx);
                (Some(Draft::Line(input)), Some(heard))
            }
        };
        self.update(cx, |state| {
            state.active = Some(key.clone());
            state.cell = Some(id.clone());
            state.editing = Some(Editing {
                row: key,
                column: id,
                draft,
                picks: false,
                refusal: refused.map(|refused| refused.why),
                _heard: heard,
            });
        });
    }

    /// Puts the caret in an editor just opened, and hears what is typed and when it is left.
    fn begin<M: InputModeKind>(
        self: &Rc<Self>,
        input: &Entity<InputBaseState<M>>,
        all: bool,
        end: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Subscription {
        input.update(cx, |input, cx| {
            if end {
                input.set_text_align(TextAlign::Right, cx);
            }
            input.focus(window, cx);
            if all {
                input.select_all(window, cx);
            } else {
                let last = input.value().len();
                input.set_selected_range(last..last, cx);
            }
        });
        // the rows may be others by the time it is left
        let live = self.live.clone();
        window.subscribe(input, cx, move |_, event, window, cx| {
            let Some(view) = live.read(cx).0.upgrade() else { return };
            match event {
                InputEvent::Change => view.refuse(None, cx),
                InputEvent::Blur => view.leave(window, cx),
                _ => {}
            }
        })
    }

    /// Saves what was typed as its editor loses the focus; what is refused stays in the cell, marked.
    fn leave(&self, window: &mut Window, cx: &mut App) {
        let picks = self.state.read(cx).editing.as_ref().is_some_and(|open| open.picks);
        if picks || self.save_edit(window, cx) {
            return;
        }
        if let Some(Editing {
            row,
            column,
            draft: Some(draft),
            refusal: Some(why),
            ..
        }) = &self.state.read(cx).editing
        {
            let cell = (row.clone(), column.clone());
            let refused = Refused {
                typed: draft.value(cx),
                why: why.clone(),
            };
            self.update(cx, |state| {
                state.refused.insert(cell, refused);
            });
        }
        self.end_edit(window, cx);
    }

    /// Closes the editor on the value the cell had.
    fn give_up(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |state| {
            if let Some(Editing { row, column, .. }) = &state.editing {
                state.refused.remove(&(row.clone(), column.clone()));
            }
        });
        self.end_edit(window, cx);
    }

    fn refuse(&self, why: Option<SharedString>, cx: &mut App) {
        self.update(cx, |state| {
            if let Some(editing) = &mut state.editing {
                editing.refusal = why;
            }
        });
    }

    fn show_picker(&self, open: bool, cx: &mut App) {
        self.update(cx, |state| {
            if let Some(editing) = &mut state.editing {
                editing.picks = open;
            }
        });
    }

    fn end_edit(&self, window: &mut Window, cx: &mut App) {
        let editing = self.state.update(cx, |state, cx| {
            cx.notify();
            state.editing.take()
        });
        let draft = editing.and_then(|editing| editing.draft);
        if draft.is_none_or(|draft| draft.is_focused(window, cx)) {
            window.focus(&self.focus, cx);
        }
    }

    /// Saves what was typed; `false` where it is refused and the editor stays.
    fn save_edit(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(Editing { row, column, draft, .. }) = &self.state.read(cx).editing else {
            return true;
        };
        let at = self.keys.iter().position(|key| key == row);
        let place = self.table.columns.iter().position(|each| each.id == *column);
        let edit = place.and_then(|place| self.table.columns[place].edit.as_ref());
        let (Some(draft), Some(at), Some(place), Some(edit)) = (draft, at, place, edit) else {
            self.end_edit(window, cx);
            return true;
        };
        let typed = draft.value(cx);
        let row = &self.table.rows[at];
        let clock = clock_format(edit.twelve, false, cx);
        let read = edit.editor.read(&typed, locale(cx), &edit.date, &clock);
        let read = read.map_err(|refusal| word(cx, refusal));
        let checked = read.and_then(|value| match edit.check.as_ref().and_then(|check| check(row, &value)) {
            Some(why) => Err(why),
            None => Ok(value),
        });
        let value = match checked {
            Ok(value) => value,
            Err(why) => {
                self.refuse(Some(why), cx);
                return false;
            }
        };
        self.give_up(window, cx);
        self.save(at, place, value, window, cx);
        true
    }

    /// Tells the app of a cell's value, where it is another.
    fn save(&self, row: usize, column: usize, value: SharedString, window: &mut Window, cx: &mut App) {
        let column = &self.table.columns[column];
        let Some(edit) = &column.edit else { return };
        if (edit.value)(&self.table.rows[row]) == value {
            return;
        }
        if let Some(save) = edit.save.clone() {
            let cell = SavedCell {
                row: self.keys[row].clone(),
                column: column.id.clone(),
                value,
            };
            save(&cell, window, cx);
        }
    }

    /// Saves and opens nothing: the active cell goes a `line` on or back, or to the next that edits.
    fn save_and_go(self: &Rc<Self>, line: bool, back: bool, window: &mut Window, cx: &mut App) {
        let at = self.active;
        if !self.save_edit(window, cx) {
            return;
        }
        if line {
            return self.go(if back { at.saturating_sub(1) } else { at + 1 }, cx);
        }
        self.step_cell(at, back, cx);
    }

    /// The next cell that edits, on the next row after a row's last.
    fn step_cell(&self, at: usize, back: bool, cx: &mut App) {
        let places = self.editable();
        let Some(now) = self.cell_place(cx) else { return };
        let takes = |(row, place): &(usize, usize)| self.takes_edit(&self.flat[*row], *place);
        let of = |row: usize| places.iter().map(move |place| (row, *place));
        let found = if back {
            let here = of(at).rev().filter(|(_, place)| *place < now);
            here.chain((0..at).rev().flat_map(|row| of(row).rev())).find(takes)
        } else {
            let here = of(at).filter(|(_, place)| *place > now);
            here.chain((at + 1..self.flat.len()).flat_map(of)).find(takes)
        };
        if let Some((row, place)) = found {
            self.to_cell(place, cx);
            self.go(row, cx);
        }
    }

    /// Makes the cell in the column at `place` the active one, and scrolls sideways to it, clear of
    /// the first column, which stays put.
    fn to_cell(&self, place: usize, cx: &mut App) {
        let id = self.column(place).id.clone();
        self.update(cx, |state| state.cell = Some(id));
        let layout = self.layout(self.scroll.bounds().size.width, cx);
        if place == 0 || layout.total <= layout.room {
            return;
        }
        let select = if self.table.selectable { super::SELECT } else { px(0.0) };
        let offset = self.scroll.offset();
        let from = select + layout.widths[..place].iter().copied().sum::<Pixels>() + offset.x;
        let past_first = select + layout.widths[0] - from;
        let past_end = from + layout.widths[place] - (layout.room - self.end);
        let by = if past_first > px(0.0) {
            past_first
        } else {
            (-past_end).min(px(0.0)).max(past_first)
        };
        self.scroll.set_offset(offset + point(by, px(0.0)));
    }

    /// Whether a key on the active row was the editing's.
    pub(super) fn edit_key(self: &Rc<Self>, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        let Some(place) = self.cell_place(cx) else {
            return false;
        };
        let held = event.keystroke.modifiers;
        if held.platform || held.control || held.alt {
            return false;
        }
        let entry = self.flat[self.active];
        let edit = self.column(place).edit.as_ref();
        let edit = edit.filter(|edit| edit.takes(self.data(&entry)));
        let edits = edit.is_some();
        let takes = |typed: &str| edit.is_some_and(|edit| edit.editor.takes(typed));
        match event.keystroke.key.as_str() {
            "left" | "right" if !self.opens => {
                let to = if event.keystroke.key == "left" {
                    place.saturating_sub(1)
                } else {
                    (place + 1).min(self.shown.len() - 1)
                };
                self.to_cell(to, cx);
                true
            }
            "enter" | "f2" if edits => {
                self.start_edit(&entry, place, None, window, cx);
                true
            }
            "backspace" | "delete" if takes("") => {
                self.start_edit(&entry, place, Some(String::new()), window, cx);
                true
            }
            _ => {
                let typed = event
                    .keystroke
                    .key_char
                    .clone()
                    .filter(|typed| !typed.trim().is_empty());
                match typed.filter(|typed| takes(typed)) {
                    Some(typed) => {
                        self.start_edit(&entry, place, Some(typed), window, cx);
                        true
                    }
                    None => false,
                }
            }
        }
    }

    #[expect(clippy::too_many_arguments)]
    pub(super) fn draw_edit_cell(
        self: &Rc<Self>,
        el: Div,
        place: usize,
        entry: &Entry,
        on: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let column = self.column(place);
        let marked = on && self.cell_place(cx) == Some(place);
        let (view, each, takes) = (self.clone(), *entry, self.takes_edit(entry, place));
        let id = column.id.clone();
        let el = el.relative().children(marked.then(|| mark(self.table.cell_focus, t)));
        if self.editing(entry, &id, cx).is_some() {
            return el.p_0().child(self.draw_editor(entry, place, false, t, window, cx));
        }
        let (content, refused) = self.draw_value(entry, place, t, window, cx);
        let content = row()
            .id(("cell", place))
            .size_full()
            .min_w_0()
            .when(takes, |el| el.cursor_text())
            .when(!self.table.list, |el| el.px(px(12.0)))
            .map(|el| match column.align {
                super::ColumnAlign::Start => el,
                super::ColumnAlign::Center => el.justify_center(),
                super::ColumnAlign::End => el.justify_end(),
            })
            .on_click(move |event, window, cx| {
                let held = event.modifiers();
                if held.shift || held.secondary(cx) {
                    return;
                }
                cx.stop_propagation();
                window.focus(&view.focus, cx);
                let state = view.state.read(cx);
                let was = state.active.as_ref() == Some(&view.keys[each.row]) && state.cell.as_ref() == Some(&id);
                if was || event.click_count() == 2 {
                    return view.start_edit(&each, place, None, window, cx);
                }
                view.update(cx, |state| {
                    state.head = None;
                    state.active = Some(view.keys[each.row].clone());
                    state.cell = Some(id.clone());
                });
            })
            .child(content)
            .child(crate::probe(format!("{} {}", self.row_name(entry), column.name())));
        let content = match refused {
            Some(why) => self.why(
                entry,
                content
                    .bg(t.color_at("critical", 0.08))
                    .child(foot(px(2.0), t.color("critical"))),
                why,
                window,
                cx,
            ),
            None => content.into_any_element(),
        };
        el.p_0().child(content)
    }

    /// A cell's value as it stands: saved, on its way, or refused and why.
    pub(super) fn draw_value(
        &self,
        entry: &Entry,
        place: usize,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> (Div, Option<SharedString>) {
        let column = self.column(place);
        let data = self.data(entry);
        let cell = (self.keys[entry.row].clone(), column.id.clone());
        if let Some(refused) = self.state.read(cx).refused.get(&cell) {
            let typed = div().min_w_0().truncate().child(refused.typed.clone());
            return (typed, Some(refused.why.clone()));
        }
        let state = column
            .edit
            .as_ref()
            .and_then(|edit| edit.state.as_ref())
            .map(|state| state(data));
        match state {
            Some(CellSave::Saving(value)) => {
                let choices = column.edit.as_ref().and_then(|edit| edit.choices(data));
                let mut choices = choices.into_iter().flatten();
                let label = choices.find_map(|(each, label)| (each == value).then_some(label));
                let on_its_way = spoken("saving", word(cx, "dataTable.saving")).around(spinner("spinner", px(12.0)));
                let said = div().min_w_0().truncate().child(label.unwrap_or(value));
                (row().min_w_0().gap(px(6.0)).child(said).child(on_its_way), None)
            }
            Some(CellSave::Refused(why)) => (draw_cell((column.cell)(data, window, cx), false, t), Some(why)),
            _ => (draw_cell((column.cell)(data, window, cx), false, t), None),
        }
    }

    /// The open editor, over its whole cell, or a `field` of its own on a card.
    pub(super) fn draw_editor(
        self: &Rc<Self>,
        entry: &Entry,
        place: usize,
        field: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let column = self.column(place);
        let (Some(edit), Some(editing)) = (&column.edit, self.editing(entry, &column.id, cx)) else {
            return div().into_any_element();
        };
        let (draft, refusal, open) = (editing.draft.clone(), editing.refusal.clone(), editing.picks);
        if let Some(options) = edit.choices(self.data(entry)) {
            let options = options
                .into_iter()
                .map(|(value, label)| SelectOption::new(value, label));
            let (view, away, at, column_at) = (self.clone(), self.clone(), entry.row, self.shown[place]);
            let (on, back) = (self.clone(), self.clone());
            return tabs(div().id("editor"), on, back, cx)
                .w_full()
                .px(px(4.0))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    Select::new("choice", column.name(), options)
                        .full()
                        .size(ControlSize::Sm)
                        .default_open(true)
                        .value((edit.value)(self.data(entry)))
                        .on_open_change(move |open, window, cx| {
                            if !open {
                                away.end_edit(window, cx);
                            }
                        })
                        .on_change(move |value, window, cx| {
                            view.save(at, column_at, value.clone(), window, cx);
                        }),
                )
                .into_any_element();
        }
        let Some(draft) = draft else {
            return div().into_any_element();
        };
        let paint = t.paint(if refusal.is_some() {
            "text-field.base.invalid.control"
        } else {
            "text-field.base.rest.control"
        });
        draft.style(column.name(), paint, t, cx);
        let color = if refusal.is_some() { "critical" } else { "ring" };
        let (keys, tab, back) = (self.clone(), self.clone(), self.clone());
        let pick = match (&draft, &edit.editor) {
            (Draft::Line(input), CellEditor::Date(starts)) => {
                Some(self.calendar(input, *starts, edit.date.clone(), open, t, cx))
            }
            (Draft::Line(input), CellEditor::Time) => {
                Some(self.times(input, clock_format(edit.twelve, false, cx), open, t, cx))
            }
            _ => None,
        };
        let (picks, lines) = (pick.is_some(), matches!(draft, Draft::Lines(_)));
        let editor = tabs(row().id("editor"), tab, back, cx)
            .aria_label(column.name())
            .relative()
            .w_full()
            .map(|el| if lines { el.py(px(8.0)) } else { el.h_full() })
            .px(px(if field { 10.0 } else { 12.0 }))
            .bg(paint.ground.unwrap_or(t.color("card")))
            .text_role(t, TextRole::Body)
            .when(field, |el| el.rounded(t.radius("control")))
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_key_down(move |event, window, cx| {
                let held = event.keystroke.modifiers;
                match event.keystroke.key.as_str() {
                    _ if open => return,
                    "escape" => keys.give_up(window, cx),
                    "down" if picks => keys.show_picker(true, cx),
                    "enter" if held.secondary(cx) => {
                        keys.save_edit(window, cx);
                    }
                    "enter" if !lines => keys.save_and_go(true, held.shift, window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            })
            .child(div().flex_1().min_w_0().map(|el| match &draft {
                Draft::Line(input) => el.child(Input::new(input)),
                Draft::Lines(input) => el.child(Textarea::new(input)),
            }))
            .children(pick.into_iter().flatten())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .border_2()
                    .border_color(t.color(color))
                    .when(field, |el| el.rounded(t.radius("control"))),
            );
        let editor = match refusal {
            Some(why) => crate::Tooltip::new(why)
                .open(true)
                .on("refused", true, editor, window, cx)
                .into_any_element(),
            None => editor.into_any_element(),
        };
        if lines {
            // several lines grow down over the rows under the cell
            let top = attach(div().w_full().h_0())
                .place(Place::new(Side::Bottom, Align::Start).gap(px(0.0)))
                .popup(move |room, _, _| div().w(room.trigger.size.width).child(editor));
            return div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .child(top)
                .into_any_element();
        }
        editor
    }

    /// The calendar a day's editor opens under the cell.
    fn calendar(
        self: &Rc<Self>,
        input: &Entity<InputState>,
        starts: crate::WeekStart,
        format: SharedString,
        open: bool,
        t: &Tokens,
        cx: &App,
    ) -> [AnyElement; 2] {
        let chosen = read_date(&input.read(cx).value(), &format);
        let (view, input) = (self.clone(), input.clone());
        let today = self.table.today.unwrap_or_else(|| crate::today(cx));
        self.picker("dateField.pick", open, t, cx, move |_, window, cx| {
            let t = crate::tokens(window, cx);
            let days = DayPicker::new("days", today, move |day, window, cx| {
                view.picked(&input, format_date(*day, &format), window, cx);
            });
            popup_surface(&t)
                .child(days.chosen(chosen).week_start(starts).autofocus())
                .into_any_element()
        })
    }

    /// The times of the day a time's editor opens under the cell.
    fn times(
        self: &Rc<Self>,
        input: &Entity<InputState>,
        clock: TimeFormat,
        open: bool,
        t: &Tokens,
        cx: &App,
    ) -> [AnyElement; 2] {
        let chosen = read_time_in(&input.read(cx).value(), &clock);
        let (view, input) = (self.clone(), input.clone());
        self.picker("timeField.pick", open, t, cx, move |handle, window, cx| {
            let t = crate::tokens(window, cx);
            let write = clock.clone();
            let times = TimeList {
                times: times_of_day(30),
                chosen: chosen.map(Into::into),
                format: clock,
                focus: handle.focus_handle(cx),
                fill: false,
                pick: Rc::new(move |time, window, cx| {
                    view.picked(&input, format_time(time, &write), window, cx);
                }),
            };
            popup_surface(&t).w(px(128.0)).child(times).into_any_element()
        })
    }

    /// Takes what was picked into the editor, which has the focus again.
    fn picked(&self, input: &Entity<InputState>, value: String, window: &mut Window, cx: &mut App) {
        input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.refuse(None, cx);
        self.show_picker(false, cx);
    }

    /// The chevron at an editor's end, and what it opens under the cell, from the cell's start.
    fn picker(
        self: &Rc<Self>,
        name: &'static str,
        open: bool,
        t: &Tokens,
        cx: &App,
        content: impl FnOnce(&PopoverHandle, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> [AnyElement; 2] {
        let (press, hears) = (self.clone(), self.clone());
        let chevron = div()
            .id("pick")
            .flex_none()
            .cursor_pointer()
            // the input keeps the focus until the picker takes it: left, it would be saved
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                press.show_picker(!open, cx);
            })
            .aria_label(word(cx, name))
            .child(icons::CHEVRON_DOWN.size(px(16.0)).ink(t.color("muted-foreground")))
            .child(crate::probe(word(cx, name)));
        let popup = Popover::new("picker")
            .place(Place::new(Side::Bottom, Align::Start))
            .open(open)
            .on_open_change(move |open, _, cx| hears.show_picker(*open, cx))
            .trigger(|_, _, _| div().size_full())
            .content(move |handle, _, window, cx| content(handle, window, cx));
        [
            chevron.into_any_element(),
            div().absolute().inset_0().child(popup).into_any_element(),
        ]
    }
}

/// Tab and Shift+Tab in an editor save it and go to the next cell that edits, or the one before.
fn tabs<R: 'static>(el: Stateful<Div>, on: Rc<View<R>>, back: Rc<View<R>>, cx: &App) -> Stateful<Div> {
    let next = cx.build_action("root::Tab", None);
    let previous = cx.build_action("root::TabPrev", None);
    el.when_some(next.ok(), |el, action| {
        el.on_boxed_action(action.as_ref(), move |_, window, cx| {
            on.save_and_go(false, false, window, cx);
        })
    })
    .when_some(previous.ok(), |el, action| {
        el.on_boxed_action(action.as_ref(), move |_, window, cx| {
            back.save_and_go(false, true, window, cx);
        })
    })
}

fn foot(tall: gpui::Pixels, color: gpui::Hsla) -> Div {
    div().absolute().left_0().right_0().bottom_0().h(tall).bg(color)
}

fn mark(focus: CellFocus, t: &Tokens) -> Div {
    let frame = || div().absolute().inset_0();
    match focus {
        CellFocus::Underline => foot(px(2.0), t.color("ring")),
        CellFocus::Ring => frame().border_2().border_color(t.color("ring")),
        CellFocus::Soft => frame()
            .bg(t.color("hover"))
            .border_1()
            .border_color(t.color("border-strong")),
        CellFocus::Row => foot(px(1.0), t.color("border-strong")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WeekStart;

    fn read(editor: &CellEditor, typed: &str) -> Result<SharedString, &'static str> {
        editor.read(typed, "en-US", ISO_DATE, &TimeFormat::default())
    }

    #[test]
    fn an_editor_keeps_what_it_can_read() {
        let day = CellEditor::Date(WeekStart::Monday);
        assert_eq!(read(&day, " 2026/12/3 "), Ok("2026-12-03".into()));
        assert_eq!(read(&day, "next week"), Err("dateField.unreadable"));
        assert_eq!(read(&CellEditor::Time, "730"), Ok("07:30".into()));
        assert_eq!(read(&CellEditor::Time, "noon"), Err("timeField.unreadable"));
        assert_eq!(read(&CellEditor::Number, "12 "), Ok("12".into()));
        for none in ["twelve", "NaN", "inf"] {
            assert_eq!(read(&CellEditor::Number, none), Err("dataTable.notNumber"));
        }
        assert_eq!(read(&CellEditor::Number, ""), Ok("".into()));
        assert_eq!(read(&CellEditor::Number, "1,250.5"), Ok("1250.5".into()));
    }

    #[test]
    fn a_number_is_typed_with_the_marks_of_the_locale() {
        let (number, clock) = (CellEditor::Number, TimeFormat::default());
        assert_eq!(number.write("1250.5".into(), "nb-NO", ISO_DATE, &clock), "1250,5");
        for typed in ["1250,5", "1 250,5", "1250.5"] {
            assert_eq!(number.read(typed, "nb-NO", ISO_DATE, &clock), Ok("1250.5".into()));
        }
        assert_eq!(
            number.read("1,5", "en-US", ISO_DATE, &clock),
            Err("dataTable.notNumber")
        );
    }

    #[test]
    fn a_day_and_a_time_are_typed_as_the_reader_writes_them() {
        let twelve = TimeFormat {
            twelve: true,
            ..TimeFormat::default()
        };
        let day = CellEditor::Date(WeekStart::Monday);
        assert_eq!(
            day.write("2026-12-03".into(), "en-US", "DD.MM.YYYY", &twelve),
            "03.12.2026"
        );
        assert_eq!(day.write("soon".into(), "en-US", "DD.MM.YYYY", &twelve), "soon");
        assert_eq!(
            day.read("4.1.2027", "en-US", "DD.MM.YYYY", &twelve),
            Ok("2027-01-04".into())
        );
        assert_eq!(
            CellEditor::Time.write("14:30".into(), "en-US", ISO_DATE, &twelve),
            "2:30 PM"
        );
        assert_eq!(
            CellEditor::Time.read("2:30 pm", "en-US", ISO_DATE, &twelve),
            Ok("14:30".into())
        );
        assert_eq!(CellEditor::Time.write("".into(), "en-US", ISO_DATE, &twelve), "");
    }

    #[test]
    fn a_day_or_a_time_opens_empty_but_not_on_a_character() {
        assert!(CellEditor::Text.takes("a") && CellEditor::Time.takes(""));
        assert!(!CellEditor::Time.takes("7") && !CellEditor::Choice(Vec::new()).takes(""));
    }
}
