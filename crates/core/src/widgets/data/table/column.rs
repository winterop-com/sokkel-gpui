//! The columns of a table: their content, their width, their sort, and their place on a stacked card.

use std::cmp::Ordering;
use std::rc::Rc;

use gpui::{AnyElement, App, Hsla, Pixels, SharedString, Window, prelude::*, px};

use crate::dates::ISO_DATE;
use crate::{Day, Icon, WeekStart};

/// The content of one cell.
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

    /// Text in the code face: an id or a path.
    pub fn code(text: impl Into<SharedString>) -> Self {
        Self {
            mono: true,
            ..Self::text(text)
        }
    }

    /// A component of its own, such as a chip.
    pub fn element(element: impl IntoElement) -> Self {
        Self::new(Inside::Element(element.into_any_element()))
    }

    /// The color of the text, by its token.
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

    /// A muted icon before the text, such as one for the kind of thing that a title names. The text is cut if the
    /// column does not have sufficient space.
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

/// The value that a column sorts by.
#[derive(Clone, Debug, PartialEq)]
pub enum SortValue {
    Number(f64),
    Text(SharedString),
    /// Always last, in both directions of the sort.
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

/// The place of a column on a stacked card. The title of the card is the first column that is not a lead or an end
/// value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackPlace {
    /// Before the title, at its own height: a mark or a cover.
    Lead,
    /// At the end of the title's line: a state or an amount.
    End,
    /// On a line of its own, after the name of the column.
    Line,
    /// Directly below the title, on one or two lines.
    Primary,
    /// One of the facts on the last line of the card.
    Secondary,
    /// Not on the card.
    None,
}

/// The name of a column's value on a stacked card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum StackLabel {
    /// The name of the column on a line of its own. A fact shows no name.
    #[default]
    Own,
    Unnamed,
    /// The name of the column after a fact, as for a unit: "3 runs".
    After,
    /// This word. It is before the value of a line, and after the value of a fact, as for a unit.
    Word(SharedString),
}

/// The background of a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellFill {
    pub color: Hsla,
    /// Uses the color itself, not a tint of it.
    pub solid: bool,
}

/// The editor of a cell.
#[derive(Clone, Debug, PartialEq)]
pub enum CellEditor {
    Text,
    /// More than one line. Cmd or Ctrl and Enter saves the text.
    Multiline,
    Number,
    /// A day, `YYYY-MM-DD`, with a calendar. The value is the first day of its weeks.
    Date(WeekStart),
    /// A time of day, `HH:mm`.
    Time,
    /// One of these options: the value and its label.
    Choice(Vec<(SharedString, SharedString)>),
}

/// The state of the save of a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CellSave {
    #[default]
    Saved,
    /// The save is in progress. This value shows, with a spinner.
    Saving(SharedString),
    /// The value was refused, for this reason.
    Refused(SharedString),
}

/// A cell with a new value: its row by key, and its column by id.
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

/// One column for rows of the type `R`.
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
    pub(super) head: Option<DrawnHead>,
}

/// A head with more than the name of the column: its height, and what it draws.
pub(super) struct DrawnHead {
    pub height: Pixels,
    pub draw: Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>,
}

impl<R> Column<R> {
    /// A column that shares the available width, and is at least 96 wide.
    pub fn new<C: Into<Cell>>(
        id: impl Into<SharedString>,
        header: impl Into<SharedString>,
        cell: impl Fn(&R) -> C + 'static,
    ) -> Self {
        Self::drawn(id, header, move |row, _, _| cell(row).into())
    }

    /// A column whose cells need the window or the app, as the chip of a status does.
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
            head: None,
        }
    }

    /// Draws the head in place of the name, for a part that has more to tell there. The head row is at least `height`.
    pub(in crate::widgets) fn draw_head(
        mut self,
        height: Pixels,
        draw: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        let draw = Rc::new(draw);
        self.head = Some(DrawnHead { height, draw });
        self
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

    /// As wide as its widest cell and its head, up to 320, and never narrower than `least`.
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

    /// Aligns the content at the end, for numbers.
    pub fn end(self) -> Self {
        self.align(ColumnAlign::End)
    }

    pub fn sort<V: Into<SortValue>>(mut self, value: impl Fn(&R) -> V + 'static) -> Self {
        self.sort = Some(Rc::new(move |row| value(row).into()));
        self
    }

    /// Leaves the column out of the columns menu, so that the user cannot hide it.
    pub fn always(mut self) -> Self {
        self.hideable = false;
        self
    }

    /// Hides the column at the start.
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn fixed(mut self) -> Self {
        self.resizable = false;
        self
    }

    /// A head above this column and the columns beside it that have the same band.
    pub fn band(mut self, band: impl Into<SharedString>) -> Self {
        self.band = Some(band.into());
        self
    }

    /// The value of a group in the head of the group.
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

    /// The full text of a line or a fact on a stacked card, with the value and its name. The name can thus change with
    /// the value: "1 run", "3 runs", "No runs". If it returns `None` for a fact, the card leaves the fact out.
    pub fn stack_says<S: Into<SharedString>>(mut self, says: impl Fn(&R) -> Option<S> + 'static) -> Self {
        self.stack_says = Some(Rc::new(move |row| says(row).map(Into::into)));
        self
    }

    /// The maximum number of lines for a [`StackPlace::Primary`] value on a stacked card. The default is 2.
    pub fn stack_lines(mut self, lines: usize) -> Self {
        self.stack_lines = lines.max(1);
        self
    }

    /// As the title of a stacked card, the cell keeps its own form, such as a name above its code. It is as high as it
    /// needs. Without this, the title is one line, and longer text is cut.
    pub fn free_title(mut self) -> Self {
        self.free_title = true;
        self
    }

    /// Lets the user edit the cells in their place, from this value. [`Column::on_save`] is called with the new value.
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

    /// The rows whose cells the user can edit. The default is all of them. Call this after [`Column::edit`], as for the
    /// methods below it.
    pub fn editable(mut self, enabled: impl Fn(&R) -> bool + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.enabled = Some(Rc::new(enabled));
        }
        self
    }

    /// The options of a row, in place of those of its [`CellEditor::Choice`].
    pub fn choices(mut self, choices: impl Fn(&R) -> Vec<(SharedString, SharedString)> + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.choices = Some(Rc::new(choices));
        }
        self
    }

    /// The format of a day in its editor, `DD.MM.YYYY`. The value stays `YYYY-MM-DD`.
    pub fn date_format(mut self, format: impl Into<SharedString>) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.date = format.into();
        }
        self
    }

    /// Shows a time on the 12-hour clock in its editor. The value stays `HH:mm`.
    pub fn twelve_hour(mut self) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.twelve = true;
        }
        self
    }

    /// Called with the new value of a cell.
    pub fn on_save(mut self, save: impl Fn(&SavedCell, &mut Window, &mut App) + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.save = Some(Rc::new(save));
        }
        self
    }

    /// Refuses a typed value with a reason before the save. The editor stays open.
    pub fn check(mut self, check: impl Fn(&R, &str) -> Option<SharedString> + 'static) -> Self {
        if let Some(edit) = &mut self.edit {
            edit.check = Some(Rc::new(check));
        }
        self
    }

    /// The state of the save of a row's cell.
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
