//! A table's columns: what they hold, how wide they are, how they are sorted, and where they go on
//! a stacked card.

use std::cmp::Ordering;
use std::rc::Rc;

use gpui::{AnyElement, App, Hsla, Pixels, SharedString, Window, prelude::*, px};

use crate::dates::ISO_DATE;
use crate::{Day, Icon, WeekStart};

/// What one cell holds.
pub struct Cell {
    pub(super) inside: Inside,
    pub(super) ink: Option<&'static str>,
    pub(super) mono: bool,
    pub(super) strong: bool,
    pub(super) lead: Option<Icon>,
}

pub(super) enum Inside {
    /// No value, drawn as a quiet dash.
    Missing,
    Text(SharedString),
    Element(AnyElement),
}

impl Cell {
    fn new(inside: Inside) -> Self {
        Self {
            inside,
            ink: None,
            mono: false,
            strong: false,
            lead: None,
        }
    }

    pub fn missing() -> Self {
        Self::new(Inside::Missing)
    }

    pub fn text(text: impl Into<SharedString>) -> Self {
        Self::new(Inside::Text(text.into()))
    }

    /// Text in the code face: an id, a path.
    pub fn code(text: impl Into<SharedString>) -> Self {
        Self {
            mono: true,
            ..Self::text(text)
        }
    }

    /// A part of its own, such as a chip.
    pub fn element(element: impl IntoElement) -> Self {
        Self::new(Inside::Element(element.into_any_element()))
    }

    /// Its ink by token.
    pub fn ink(mut self, ink: &'static str) -> Self {
        self.ink = Some(ink);
        self
    }

    pub fn muted(self) -> Self {
        self.ink("muted-foreground")
    }

    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }

    /// A quiet icon before its text, such as what kind of thing a title names; the text is cut
    /// where the column has no room.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.lead = icon.into();
        self
    }
}

impl<T: Into<SharedString>> From<T> for Cell {
    fn from(text: T) -> Self {
        Self::text(text)
    }
}

/// What a column is sorted by.
#[derive(Clone, Debug, PartialEq)]
pub enum SortValue {
    Number(f64),
    Text(SharedString),
    /// Last, whichever way the column is sorted.
    Missing,
}

macro_rules! numbers {
    ($($number:ty),*) => {$(
        impl From<$number> for SortValue {
            fn from(value: $number) -> Self {
                Self::Number(value as f64)
            }
        }
    )*};
}

numbers!(f64, f32, i64, u64, isize, usize, i32, u32, i16, u16, i8, u8);

/// No before yes.
impl From<bool> for SortValue {
    fn from(value: bool) -> Self {
        Self::Number(value.into())
    }
}

impl From<Day> for SortValue {
    fn from(day: Day) -> Self {
        Self::Number(day.0.into())
    }
}

impl From<&str> for SortValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned().into())
    }
}

impl From<String> for SortValue {
    fn from(value: String) -> Self {
        Self::Text(value.into())
    }
}

impl From<SharedString> for SortValue {
    fn from(value: SharedString) -> Self {
        Self::Text(value)
    }
}

impl<T: Into<SortValue>> From<Option<T>> for SortValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Missing, Into::into)
    }
}

impl SortValue {
    /// As it is compared: a text's case is nothing to its order.
    pub(in crate::widgets::data) fn lower(self) -> Self {
        match self {
            Self::Text(text) => Self::Text(text.to_lowercase().into()),
            other => other,
        }
    }

    /// The order of two values made [`SortValue::lower`].
    pub(in crate::widgets::data) fn order(&self, other: &Self, ascending: bool) -> Ordering {
        let along = |order: Ordering| if ascending { order } else { order.reverse() };
        match (self, other) {
            (Self::Missing, Self::Missing) => Ordering::Equal,
            (Self::Missing, _) => Ordering::Greater,
            (_, Self::Missing) => Ordering::Less,
            (Self::Number(a), Self::Number(b)) => along(a.total_cmp(b)),
            (Self::Text(a), Self::Text(b)) => along(natural(a, b)),
            (Self::Number(_), Self::Text(_)) => along(Ordering::Less),
            (Self::Text(_), Self::Number(_)) => along(Ordering::Greater),
        }
    }
}

/// Text in the order a reader looks for it, the numbers in it by value.
fn natural(a: &str, b: &str) -> Ordering {
    /// The digits or the other characters a text starts with, and what follows them.
    fn part(text: &str) -> Option<(bool, &str, &str)> {
        let digit = text.starts_with(|ch: char| ch.is_ascii_digit());
        let end = text.find(|ch: char| ch.is_ascii_digit() != digit).unwrap_or(text.len());
        let (part, rest) = text.split_at(end);
        (!part.is_empty()).then_some((digit, part, rest))
    }
    let (mut left, mut right) = (a, b);
    loop {
        match (part(left), part(right)) {
            (Some((true, a, a_rest)), Some((true, b, b_rest))) => {
                let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
                let order = a.len().cmp(&b.len()).then_with(|| a.cmp(b));
                if order != Ordering::Equal {
                    return order;
                }
                (left, right) = (a_rest, b_rest);
            }
            (Some((_, a, a_rest)), Some((_, b, b_rest))) => {
                if a != b {
                    return a.cmp(b);
                }
                (left, right) = (a_rest, b_rest);
            }
            (None, None) => return a.cmp(b),
            (a, b) => return a.is_some().cmp(&b.is_some()),
        }
    }
}

/// How wide a column is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ColumnWidth {
    Fixed(Pixels),
    /// A share of the room the others leave, and never less than `least`.
    Share {
        least: Pixels,
        share: f32,
    },
    /// As wide as its widest cell, between these.
    Content {
        least: Pixels,
        most: Pixels,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Where a column goes on a stacked card. The first that is neither a lead nor an end value is its
/// title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackPlace {
    /// Before the title, at its own height: a mark, a cover.
    Lead,
    /// At the end of the title's line: a state, an amount.
    End,
    /// A line of its own, after the column's name.
    Line,
    /// Right under the title, over a line or two.
    Primary,
    /// One of the facts on the card's last line.
    Secondary,
    /// Left out.
    None,
}

/// How a column's value is named on a stacked card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum StackLabel {
    /// By the column's name on a line of its own, not at all among the facts.
    #[default]
    Own,
    Unnamed,
    /// By the column's name, after a fact as a unit stands: "3 runs".
    After,
    /// By this word: before a line's value, after a fact's, as a unit stands.
    Word(SharedString),
}

/// A cell's own ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellFill {
    pub color: Hsla,
    /// The color itself, not a tint of it.
    pub solid: bool,
}

/// How a cell is edited.
#[derive(Clone, Debug, PartialEq)]
pub enum CellEditor {
    Text,
    /// Several lines, saved with Cmd or Ctrl and Enter.
    Multiline,
    Number,
    /// A day, `YYYY-MM-DD`, with a calendar whose weeks start then.
    Date(WeekStart),
    /// A time of day, `HH:mm`.
    Time,
    /// One of these: the value and its label.
    Choice(Vec<(SharedString, SharedString)>),
}

/// How saving a cell stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CellSave {
    #[default]
    Saved,
    /// On its way: this value, with a spinner.
    Saving(SharedString),
    /// Refused, and why.
    Refused(SharedString),
}

/// A cell given a new value: its row by key, its column by id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedCell {
    pub row: SharedString,
    pub column: SharedString,
    pub value: SharedString,
}

type Save = Rc<dyn Fn(&SavedCell, &mut Window, &mut App)>;

/// A column's choices for one row: each value and its label.
type Choices<R> = Rc<dyn Fn(&R) -> Vec<(SharedString, SharedString)>>;

pub(super) struct CellEdit<R> {
    pub editor: CellEditor,
    pub value: Rc<dyn Fn(&R) -> SharedString>,
    pub enabled: Option<Rc<dyn Fn(&R) -> bool>>,
    pub choices: Option<Choices<R>>,
    /// How a day is written and read in its editor.
    pub date: SharedString,
    /// Whether a time is, on the 12-hour clock.
    pub twelve: bool,
    pub save: Option<Save>,
    pub check: Option<Rc<dyn Fn(&R, &str) -> Option<SharedString>>>,
    pub state: Option<Rc<dyn Fn(&R) -> CellSave>>,
}

impl<R> CellEdit<R> {
    pub fn takes(&self, row: &R) -> bool {
        self.enabled.as_ref().is_none_or(|enabled| enabled(row))
    }

    /// What a row's cell is chosen from, for a column of choices.
    pub fn choices(&self, row: &R) -> Option<Vec<(SharedString, SharedString)>> {
        match (&self.editor, &self.choices) {
            (CellEditor::Choice(_), Some(own)) => Some(own(row)),
            (CellEditor::Choice(all), None) => Some(all.clone()),
            _ => None,
        }
    }
}

/// One column over rows of `R`.
pub struct Column<R> {
    pub(super) id: SharedString,
    pub(super) header: SharedString,
    pub(super) cell: Rc<dyn Fn(&R, &mut Window, &mut App) -> Cell>,
    pub(super) width: ColumnWidth,
    pub(super) align: ColumnAlign,
    pub(super) sort: Option<Rc<dyn Fn(&R) -> SortValue>>,
    pub(super) hideable: bool,
    pub(super) hidden: bool,
    pub(super) resizable: bool,
    pub(super) band: Option<SharedString>,
    pub(super) aggregate: Option<Rc<dyn Fn(&[&R]) -> Cell>>,
    pub(super) fill: Option<Rc<dyn Fn(&R) -> Option<CellFill>>>,
    pub(super) stack: Option<StackPlace>,
    pub(super) stack_label: StackLabel,
    pub(super) stack_says: Option<Rc<dyn Fn(&R) -> Option<SharedString>>>,
    pub(super) stack_lines: usize,
    pub(super) free_title: bool,
    pub(super) edit: Option<CellEdit<R>>,
}

impl<R> Column<R> {
    /// A column that shares the room, at least 96 wide.
    pub fn new<C: Into<Cell>>(
        id: impl Into<SharedString>,
        header: impl Into<SharedString>,
        cell: impl Fn(&R) -> C + 'static,
    ) -> Self {
        Self::drawn(id, header, move |row, _, _| cell(row).into())
    }

    /// One whose cells need the window or the app, as a status chip does.
    pub fn drawn(
        id: impl Into<SharedString>,
        header: impl Into<SharedString>,
        cell: impl Fn(&R, &mut Window, &mut App) -> Cell + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            cell: Rc::new(cell),
            width: ColumnWidth::Share {
                least: px(96.0),
                share: 1.0,
            },
            align: ColumnAlign::default(),
            sort: None,
            hideable: true,
            hidden: false,
            resizable: true,
            band: None,
            aggregate: None,
            fill: None,
            stack: None,
            stack_label: StackLabel::default(),
            stack_says: None,
            stack_lines: 2,
            free_title: false,
            edit: None,
        }
    }

    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = ColumnWidth::Fixed(width.into());
        self
    }

    pub fn share(mut self, least: impl Into<Pixels>, share: f32) -> Self {
        self.width = ColumnWidth::Share {
            least: least.into(),
            share,
        };
        self
    }

    /// As wide as its widest cell and its head, up to 320.
    pub fn content(self) -> Self {
        self.content_up_to(px(320.0))
    }

    /// As wide as its widest cell and its head, up to `most`.
    pub fn content_up_to(mut self, most: impl Into<Pixels>) -> Self {
        let least = match self.width {
            ColumnWidth::Content { least, .. } => least,
            _ => px(0.0),
        };
        let most = most.into();
        self.width = ColumnWidth::Content { least, most };
        self
    }

    /// As wide as its widest cell and its head, up to 320, and never narrower than this.
    pub fn content_from(mut self, least: impl Into<Pixels>) -> Self {
        let most = match self.width {
            ColumnWidth::Content { most, .. } => most,
            _ => px(320.0),
        };
        let least = least.into();
        self.width = ColumnWidth::Content { least, most };
        self
    }

    pub fn align(mut self, align: ColumnAlign) -> Self {
        self.align = align;
        self
    }

    /// At the end, for figures.
    pub fn end(self) -> Self {
        self.align(ColumnAlign::End)
    }

    pub fn sort<V: Into<SortValue>>(mut self, value: impl Fn(&R) -> V + 'static) -> Self {
        self.sort = Some(Rc::new(move |row| value(row).into()));
        self
    }

    /// Kept out of the columns menu.
    pub fn always(mut self) -> Self {
        self.hideable = false;
        self
    }

    /// Hidden from the start.
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn fixed(mut self) -> Self {
        self.resizable = false;
        self
    }

    /// The head it stands under with the neighbors that share it.
    pub fn band(mut self, band: impl Into<SharedString>) -> Self {
        self.band = Some(band.into());
        self
    }

    /// What it says of a group in the group's head.
    pub fn aggregate<C: Into<Cell>>(mut self, aggregate: impl Fn(&[&R]) -> C + 'static) -> Self {
        self.aggregate = Some(Rc::new(move |rows| aggregate(rows).into()));
        self
    }

    pub fn fill(mut self, fill: impl Fn(&R) -> Option<CellFill> + 'static) -> Self {
        self.fill = Some(Rc::new(fill));
        self
    }

    pub fn stack(mut self, place: StackPlace) -> Self {
        self.stack = Some(place);
        self
    }

    pub fn stack_label(mut self, label: StackLabel) -> Self {
        self.stack_label = label;
        self
    }

    /// Says a stacked card's whole line or fact, the value and its name, so that the name can
    /// follow the value: "1 run", "3 runs", "No runs". A fact it says nothing for is left out.
    pub fn stack_says<S: Into<SharedString>>(mut self, says: impl Fn(&R) -> Option<S> + 'static) -> Self {
        self.stack_says = Some(Rc::new(move |row| says(row).map(Into::into)));
        self
    }

    /// The most lines a [`StackPlace::Primary`] value takes on a stacked card, 2 without it.
    pub fn stack_lines(mut self, lines: usize) -> Self {
        self.stack_lines = lines.max(1);
        self
    }

    /// As a stacked card's title it is drawn as it is, as tall as it needs, in place of one line cut
    /// short: a name over its code.
    pub fn free_title(mut self) -> Self {
        self.free_title = true;
        self
    }

    /// Lets its cells be edited in place, from this value; [`Column::on_save`] hears a new one.
    pub fn edit(mut self, editor: CellEditor, value: impl Fn(&R) -> SharedString + 'static) -> Self {
        self.edit = Some(CellEdit {
            editor,
            value: Rc::new(value),
            enabled: None,
            choices: None,
            date: ISO_DATE.into(),
            twelve: false,
            save: None,
            check: None,
            state: None,
        });
        self
    }

    /// Which rows' cells may be edited; all of them without it. After [`Column::edit`], as those
    /// under it.
    pub fn editable(mut self, enabled: impl Fn(&R) -> bool + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.enabled = Some(Rc::new(enabled));
        }
        self
    }

    /// A row's own choices, in place of those of its [`CellEditor::Choice`].
    pub fn choices(mut self, choices: impl Fn(&R) -> Vec<(SharedString, SharedString)> + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.choices = Some(Rc::new(choices));
        }
        self
    }

    /// How a day is written and read in its editor, `DD.MM.YYYY`; the value stays `YYYY-MM-DD`.
    pub fn date_format(mut self, format: impl Into<SharedString>) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.date = format.into();
        }
        self
    }

    /// Writes a time on the 12-hour clock in its editor; the value stays `HH:mm`.
    pub fn twelve_hour(mut self) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.twelve = true;
        }
        self
    }

    /// Hears a cell's new value.
    pub fn on_save(mut self, save: impl Fn(&SavedCell, &mut Window, &mut App) + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.save = Some(Rc::new(save));
        }
        self
    }

    /// Refuses a typed value with a reason before it is saved; the editor stays open.
    pub fn check(mut self, check: impl Fn(&R, &str) -> Option<SharedString> + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.check = Some(Rc::new(check));
        }
        self
    }

    /// How the save of a row's cell stands.
    pub fn save_state(mut self, state: impl Fn(&R) -> CellSave + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.state = Some(Rc::new(state));
        }
        self
    }

    /// Its name where it stands alone: its band before its header.
    pub(super) fn name(&self) -> SharedString {
        match &self.band {
            Some(band) => format!("{band} \u{b7} {}", self.header).into(),
            None => self.header.clone(),
        }
    }
}

/// What a column asks of the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Track {
    Fixed(Pixels),
    Share(Pixels, f32),
}

impl Track {
    pub fn least(self) -> Pixels {
        match self {
            Self::Fixed(width) | Self::Share(width, _) => width,
        }
    }
}

/// The columns' widths in `room`: the fixed ones as they are, the others sharing what is left,
/// none under its least.
pub(super) fn widths(tracks: &[Track], room: Pixels) -> Vec<Pixels> {
    let mut held: Vec<bool> = tracks.iter().map(|track| matches!(track, Track::Fixed(_))).collect();
    loop {
        let taken: Pixels = tracks
            .iter()
            .zip(&held)
            .filter(|(_, held)| **held)
            .map(|(track, _)| track.least())
            .sum();
        let shares: f32 = tracks
            .iter()
            .zip(&held)
            .map(|(track, held)| match track {
                Track::Share(_, share) if !held => *share,
                _ => 0.0,
            })
            .sum();
        let one = if shares > 0.0 {
            (room - taken).max(px(0.0)) / shares
        } else {
            px(0.0)
        };
        let wide = |track: &Track| match track {
            Track::Fixed(width) => *width,
            Track::Share(least, share) => (one * *share).max(*least),
        };
        let tight = tracks
            .iter()
            .zip(&held)
            .position(|(track, held)| matches!(track, Track::Share(least, share) if !held && one * *share < *least));
        match tight {
            Some(at) => held[at] = true,
            None => {
                return tracks
                    .iter()
                    .zip(&held)
                    .map(|(track, held)| if *held { track.least() } else { wide(track) })
                    .collect();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_sort_naturally_and_missing_ones_stay_last() {
        let order = |a: SortValue, b: SortValue, up| a.lower().order(&b.lower(), up);
        assert_eq!(order("run 9".into(), "Run 10".into(), true), Ordering::Less);
        assert_eq!(order("run 9".into(), "run 10".into(), false), Ordering::Greater);
        assert_eq!(order(2.0.into(), 10.0.into(), true), Ordering::Less);
        assert_eq!(order(SortValue::Missing, 1.0.into(), true), Ordering::Greater);
        assert_eq!(order(SortValue::Missing, 1.0.into(), false), Ordering::Greater);
    }

    #[test]
    fn codes_have_one_order_whichever_pair_is_asked_first() {
        let codes = [
            "a01", "a1a", "a1b", "a1", "a", "", "INV-07", "INV-7b", "inv-7", "INV-7", "7", "07x", "x7",
        ];
        let codes = codes.map(|code| SortValue::from(code).lower());
        let order = |a: &SortValue, b: &SortValue| a.order(b, true);
        for a in &codes {
            for b in &codes {
                assert_eq!(order(a, b), order(b, a).reverse());
                for c in &codes {
                    if order(a, b).is_le() && order(b, c).is_le() {
                        assert!(order(a, c).is_le(), "{a:?} {b:?} {c:?}");
                    }
                }
            }
        }
        // sort panics where it sees an order that is none
        let mut many: Vec<SortValue> = (0..200)
            .map(|n: usize| format!("INV-{}{}", ["", "0"][n % 2], n * 37 % 23) + ["", "a", "b"][n % 3])
            .map(|code| SortValue::from(code).lower())
            .collect();
        many.sort_by(order);
    }

    #[test]
    fn columns_share_what_the_fixed_ones_leave_and_keep_their_least() {
        let tracks = [
            Track::Fixed(px(100.0)),
            Track::Share(px(50.0), 1.0),
            Track::Share(px(50.0), 3.0),
        ];
        assert_eq!(widths(&tracks, px(500.0)), [px(100.0), px(100.0), px(300.0)]);
        assert_eq!(widths(&tracks, px(260.0)), [px(100.0), px(50.0), px(110.0)]);
        assert_eq!(widths(&tracks, px(100.0)), [px(100.0), px(50.0), px(50.0)]);
    }
}
