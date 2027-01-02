//! The drawing area of a kind: the room, the pen and the position of the pointer. A kind returns to
//! its chart the figures at the pointer, the places for the keyboard, and the reactions to a drag
//! or a press.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::Hsla;
use sokkel_gpui::Tokens;

use crate::axis::Scale;
use crate::pen::{Painter, Pos2, Rect};

/// One row of a chart's tooltip: its swatch (none for a figure that is not a series'), its name
/// and its figure as written.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TipRow {
    pub color: Option<Hsla>,
    pub label: String,
    pub value: String,
}

impl TipRow {
    pub fn new(color: Option<Hsla>, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            color,
            label: label.into(),
            value: value.into(),
        }
    }
}

impl From<(Hsla, String, String)> for TipRow {
    /// A row from its swatch, name and figure. A transparent color gives no swatch.
    fn from((color, label, value): (Hsla, String, String)) -> Self {
        Self::new((color.a > 0.0).then_some(color), label, value)
    }
}

/// The figures at one place of a chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tip {
    pub title: String,
    pub rows: Vec<TipRow>,
}

impl Tip {
    /// The tip in one line, as it is read out.
    pub fn said(&self) -> String {
        std::iter::once(self.title.clone())
            .filter(|title| !title.is_empty())
            .chain(
                self.rows
                    .iter()
                    .map(|row| format!("{} {}", row.label, row.value).trim().to_owned()),
            )
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn hash(name: &String) -> u64 {
    use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
    BuildHasherDefault::<DefaultHasher>::default().hash_one(name)
}

/// The part of a category axis in view, in places from 0 to the last.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct View {
    pub from: f64,
    pub to: f64,
    pub last: f64,
    /// The place of the last category in view when the chart was drawn, and its name's hash.
    pub mark: (usize, u64),
}

impl View {
    pub fn mark(categories: &[String], to: f64) -> (usize, u64) {
        let at = (to.round() as usize).min(categories.len().saturating_sub(1));
        (at, categories.get(at).map_or(0, hash))
    }

    /// The same part of the axis over `categories`, some of which may have come or gone since: where
    /// it held them all or stood at the end it still does. `None` over others altogether.
    pub fn over(self, categories: &[String]) -> Option<Self> {
        let last = categories.len().checked_sub(1)? as f64;
        let (at, name) = self.mark;
        if self.last == last && categories.get(at).is_some_and(|one| hash(one) == name) {
            return Some(self);
        }
        let now = categories.iter().rposition(|one| hash(one) == name)?;
        let whole = self.from < 0.5 && self.to > self.last - 0.5;
        if whole {
            return Some(Self {
                from: 0.0,
                to: last,
                last,
                ..self
            });
        }
        let shift = if self.to > self.last - 0.5 {
            last - self.to
        } else {
            now as f64 - at as f64
        };
        let span = (self.to - self.from).min(last);
        let from = (self.from + shift).clamp(0.0, last - span);
        Some(Self {
            from,
            to: from + span,
            last,
            ..self
        })
    }

    /// Moved along by `shift` places, kept on the axis.
    pub fn moved(self, shift: f64) -> Self {
        let span = self.to - self.from;
        let from = (self.from + shift).clamp(0.0, (self.last - span).max(0.0));
        Self {
            from,
            to: from + span,
            ..self
        }
    }

    /// `by` times as close, with the place `anchor` (0 to 1) of the way along held still.
    pub fn zoomed(self, by: f64, anchor: f64) -> Self {
        let span = self.to - self.from;
        let next = (span / by).clamp(1.0_f64.min(self.last), self.last);
        let from = (self.from + (span - next) * anchor).clamp(0.0, (self.last - next).max(0.0));
        Self {
            from,
            to: from + next,
            ..self
        }
    }

    /// One end put at `place`, at least a place from the other.
    pub fn end_at(self, end: End, place: f64) -> Self {
        let place = place.clamp(0.0, self.last);
        let least = 1.0_f64.min(self.last);
        match end {
            End::From => Self {
                from: place.min(self.to - least),
                ..self
            },
            End::To => Self {
                to: place.max(self.from + least),
                ..self
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    From,
    To,
}

/// What a drag that starts in a place of the chart does to its view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grip {
    /// Moves it, by this many places for each pixel across.
    Pan(f64),
    /// Puts one end where the pointer is: the axis' start, and its places for each pixel.
    End { end: End, left: f32, per: f64 },
}

/// Where the categories are along the axis, so that a press finds the one under it.
#[derive(Clone, Debug)]
pub(crate) struct Places {
    /// The room that a press counts in.
    pub over: Rect,
    /// Where the axis starts, and the length of one category on it.
    pub start: f32,
    pub band: f32,
    /// The categories are on the ends of the axis, and not in the middle of their bands.
    pub edge: bool,
    pub sideways: bool,
    /// The first and the last category in view.
    pub first: usize,
    pub end: usize,
}

impl Places {
    /// The category at `at`: the nearest one on the ends, the band's own in bands.
    pub fn at(&self, at: Pos2) -> Option<usize> {
        if !self.over.contains(at) {
            return None;
        }
        let along = (if self.sideways { at.y } else { at.x }) - self.start;
        let place = along / self.band.max(f32::EPSILON);
        let place = if self.edge { place.round() } else { place.floor() };
        Some((self.first + place.max(0.0) as usize).min(self.end))
    }
}

pub(crate) struct Sheet<'a> {
    pub t: &'a Tokens,
    pub painter: Painter,
    pub rect: Rect,
    pub pointer: Option<Pos2>,
    /// What is being dragged, drawn as held.
    pub held: Option<Grip>,
    /// The part of the axis in view, of a kind that zooms; a kind with none yet opens one.
    pub view: Cell<Option<View>>,
    /// The group a sunburst has opened, by its path.
    pub opened: &'a [String],
    pub tip: RefCell<Option<Tip>>,
    /// What the chart says with no pointer over it.
    pub said: RefCell<String>,
    pub stops: RefCell<Vec<Pos2>>,
    pub grips: RefCell<Vec<(Rect, Grip)>>,
    /// What a press at the pointer opens.
    pub press: RefCell<Option<Vec<String>>>,
    /// Whether the app hears of a press on a category, so that `places` is kept.
    pub hears: bool,
    /// The categories along the axis, and their names.
    pub places: RefCell<Option<(Places, Rc<[String]>)>>,
    /// The value axes drawn along categories, the left and the right one.
    pub scales: Cell<Option<Axes>>,
    /// The value axes to draw on in place of the rows' own.
    pub shared: Option<Axes>,
}

pub(crate) type Axes = (Scale, Option<Scale>);

impl<'a> Sheet<'a> {
    pub fn new(t: &'a Tokens, painter: Painter, rect: Rect, pointer: Option<Pos2>) -> Self {
        Self {
            t,
            painter,
            rect,
            pointer,
            held: None,
            view: Cell::new(None),
            opened: &[],
            tip: RefCell::default(),
            said: RefCell::default(),
            stops: RefCell::default(),
            grips: RefCell::default(),
            press: RefCell::default(),
            hears: false,
            places: RefCell::default(),
            scales: Cell::new(None),
            shared: None,
        }
    }

    /// Says the figures under the pointer.
    pub fn tip(&self, title: &str, rows: Vec<TipRow>) {
        *self.tip.borrow_mut() = Some(Tip {
            title: title.to_owned(),
            rows,
        });
    }

    pub fn say(&self, words: String) {
        *self.said.borrow_mut() = words;
    }

    /// A place the arrow keys put the pointer at, in the order they are named.
    pub fn stop(&self, at: Pos2) {
        self.stops.borrow_mut().push(at);
    }

    /// Keeps where the categories are, if the app hears of a press on one.
    pub fn places(&self, places: Places, names: &[String]) {
        if self.hears {
            *self.places.borrow_mut() = Some((places, names.into()));
        }
    }

    pub fn grip(&self, over: Rect, grip: Grip) {
        self.grips.borrow_mut().push((over, grip));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: View = View {
        from: 10.0,
        to: 20.0,
        last: 30.0,
        mark: (20, 0),
    };

    #[test]
    fn a_view_stays_on_its_axis() {
        assert_eq!((VIEW.moved(5.0).from, VIEW.moved(5.0).to), (15.0, 25.0));
        assert_eq!((VIEW.moved(50.0).from, VIEW.moved(50.0).to), (20.0, 30.0));
        assert_eq!((VIEW.moved(-50.0).from, VIEW.moved(-50.0).to), (0.0, 10.0));
        let close = VIEW.zoomed(2.0, 0.5);
        assert_eq!((close.from, close.to), (12.5, 17.5));
        let far = VIEW.zoomed(0.1, 0.5);
        assert_eq!((far.from, far.to), (0.0, 30.0));
    }

    #[test]
    fn a_view_follows_its_categories() {
        let days = |over: std::ops::Range<i32>| over.map(|day| format!("day {day}")).collect::<Vec<_>>();
        let at = |from: f64, to: f64| View {
            from,
            to,
            last: 29.0,
            mark: View::mark(&days(0..30), to),
        };
        let ends = |view: Option<View>| view.map(|view| (view.from, view.to));
        assert_eq!(
            ends(at(5.0, 9.0).over(&days(0..31))),
            Some((5.0, 9.0)),
            "one more at the end"
        );
        assert_eq!(
            ends(at(5.0, 9.0).over(&days(2..32))),
            Some((3.0, 7.0)),
            "two gone at the start"
        );
        assert_eq!(
            ends(at(20.0, 29.0).over(&days(0..31))),
            Some((21.0, 30.0)),
            "it stood at the end"
        );
        assert_eq!(
            ends(at(0.0, 29.0).over(&days(0..31))),
            Some((0.0, 30.0)),
            "it held them all"
        );
        assert_eq!(at(5.0, 9.0).over(&days(100..130)), None);
        assert_eq!(at(5.0, 9.0).over(&[]), None);
    }

    #[test]
    fn a_views_ends_never_meet() {
        assert_eq!(VIEW.end_at(End::From, 40.0).from, 19.0);
        assert_eq!(VIEW.end_at(End::To, 0.0).to, 11.0);
        assert_eq!(VIEW.end_at(End::To, 25.0).to, 25.0);
    }
}
