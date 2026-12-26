//! Keeps the results from many rows while the rows exist, so that a chart that is drawn on every
//! frame reads them only one time. For few rows, a new read is faster than a lookup.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::thread::LocalKey;

use crate::data::{Aggregate, Pivot, PivotSpec, Row, label_of, number_of, pivot};

/// From how many rows on a reading is kept.
pub(crate) const KEPT_FROM: usize = 1_000;
/// How many of a sort are kept at once: a full board, each chart with its legend.
const KEPT_AT_MOST: usize = 48;

/// Readings of one sort: the rows, how they were read and what that gave, the last asked for last.
pub(crate) type Shelf<K, T> = RefCell<Vec<(Weak<[Row]>, K, Rc<T>)>>;

/// What `make` gives for these rows, or gave before for a reading that `answers`.
pub(crate) fn kept<K: 'static, T: 'static>(
    shelf: &'static LocalKey<Shelf<K, T>>,
    rows: &Rc<[Row]>,
    answers: impl Fn(&K) -> bool,
    make: impl FnOnce() -> (K, T),
) -> Rc<T> {
    if rows.len() < KEPT_FROM {
        return Rc::new(make().1);
    }
    let found = shelf.with_borrow_mut(|shelf| {
        // the rows are held weakly, so an address is never taken for another's
        shelf.retain(|(rows, ..)| rows.strong_count() > 0);
        let same = |of: &Weak<[Row]>| std::ptr::eq(of.as_ptr(), Rc::as_ptr(rows));
        let at = shelf.iter().position(|(of, by, _)| same(of) && answers(by))?;
        let one = shelf.remove(at);
        let data = one.2.clone();
        shelf.push(one);
        Some(data)
    });
    found.unwrap_or_else(|| {
        let (by, data) = make();
        let data = Rc::new(data);
        shelf.with_borrow_mut(|shelf| {
            if shelf.len() == KEPT_AT_MOST {
                shelf.remove(0);
            }
            shelf.push((Rc::downgrade(rows), by, data.clone()));
        });
        data
    })
}

/// All a pivot is read by.
struct PivotBy {
    x: String,
    y: Vec<String>,
    series: Option<String>,
    aggregate: Vec<Aggregate>,
    order: Option<Vec<String>>,
    series_order: Option<Vec<String>>,
    count: Option<String>,
}

impl PivotBy {
    fn of(spec: &PivotSpec) -> Self {
        Self {
            x: spec.x.to_owned(),
            y: spec.y.to_vec(),
            series: spec.series.map(str::to_owned),
            aggregate: spec.aggregate.to_vec(),
            order: spec.order.map(<[String]>::to_vec),
            series_order: spec.series_order.map(<[String]>::to_vec),
            count: spec.count.map(str::to_owned),
        }
    }

    fn is(&self, spec: &PivotSpec) -> bool {
        self.x == spec.x
            && self.y == spec.y
            && self.series.as_deref() == spec.series
            && self.aggregate == spec.aggregate
            && self.order.as_deref() == spec.order
            && self.series_order.as_deref() == spec.series_order
            && self.count.as_deref() == spec.count
    }
}

/// A field of every row as a number, not a number where it has none.
pub(crate) type Numbers = Vec<f64>;

/// A field of every row as a label: the labels in the order the rows first give them, and which of
/// them each row has.
pub(crate) struct Labels {
    pub names: Vec<String>,
    pub of: Vec<u32>,
}

thread_local! {
    static PIVOTS: Shelf<PivotBy, Pivot> = const { RefCell::new(Vec::new()) };
    static NUMBERS: Shelf<String, Numbers> = const { RefCell::new(Vec::new()) };
    static LABELS: Shelf<String, Labels> = const { RefCell::new(Vec::new()) };
}

/// [`pivot`] over shared rows (`spec.rows` are `rows`).
pub(crate) fn kept_pivot(rows: &Rc<[Row]>, spec: &PivotSpec) -> Pivot {
    if rows.len() < KEPT_FROM {
        return pivot(spec);
    }
    let kept = kept(&PIVOTS, rows, |by| by.is(spec), || (PivotBy::of(spec), pivot(spec)));
    kept.as_ref().clone()
}

pub(crate) fn numbers(rows: &Rc<[Row]>, field: &str) -> Rc<Numbers> {
    let read = |row: &Row| number_of(row.get(field)).unwrap_or(f64::NAN);
    let make = || (field.to_owned(), rows.iter().map(read).collect());
    kept(&NUMBERS, rows, |by| by == field, make)
}

pub(crate) fn labels(rows: &Rc<[Row]>, field: &str) -> Rc<Labels> {
    let make = || {
        let mut places: HashMap<String, u32> = HashMap::new();
        let mut names = Vec::new();
        let of = rows.iter().map(|row| {
            let label = label_of(row.get(field));
            if let Some(at) = places.get(&label) {
                return *at;
            }
            let at = names.len() as u32;
            names.push(label.clone());
            places.insert(label, at);
            at
        });
        let of = of.collect();
        (field.to_owned(), Labels { names, of })
    };
    kept(&LABELS, rows, |by| by == field, make)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Aggregate, Cell};

    #[test]
    fn many_rows_are_read_once_and_let_go_with_the_last_to_hold_them() {
        let rows = || -> Rc<[Row]> {
            let row = |at: usize| {
                Row::of([
                    ("job", Cell::text(["a", "b"][at % 2])),
                    ("took", Cell::Number(at as f64)),
                ])
            };
            (0..KEPT_FROM).map(row).collect()
        };
        let one = rows();
        let took = numbers(&one, "took");
        assert!(Rc::ptr_eq(&took, &numbers(&one, "took")));
        assert!(!Rc::ptr_eq(&took, &numbers(&one, "job")), "another field is read anew");
        assert!(numbers(&one, "job").iter().all(|value| value.is_nan()));
        let other = rows();
        assert!(!Rc::ptr_eq(&took, &numbers(&other, "took")), "and so are other rows");
        let jobs = labels(&one, "job");
        assert_eq!((jobs.names.len(), jobs.of[3]), (2, 1));
        drop(one);
        numbers(&other, "job");
        assert_eq!(NUMBERS.with_borrow(Vec::len), 2);
    }

    #[test]
    fn a_pivot_of_many_rows_is_kept_until_they_are_read_otherwise() {
        let many = |by: f64| -> Rc<[Row]> {
            let row = |at: usize| Row::of([("job", Cell::from(["a", "b"][at % 2])), ("runs", Cell::Number(by))]);
            (0..KEPT_FROM).map(row).collect()
        };
        let y = ["runs".to_owned()];
        let read = |rows: &Rc<[Row]>, how: Aggregate| {
            let spec = PivotSpec {
                y: &y,
                aggregate: &[how],
                ..PivotSpec::new(rows, "job")
            };
            let data = kept_pivot(rows, &spec);
            assert_eq!(data.series, pivot(&spec).series);
            data.series[0].values[0]
        };
        let half = KEPT_FROM as f64 / 2.0;
        let rows = many(2.0);
        assert_eq!(read(&rows, Aggregate::Sum), Some(half * 2.0));
        assert_eq!(read(&rows, Aggregate::Sum), Some(half * 2.0));
        assert_eq!(read(&rows, Aggregate::Avg), Some(2.0));
        assert_eq!(PIVOTS.with_borrow(Vec::len), 2);
        // rows that are gone take what they gave with them
        drop(rows);
        assert_eq!(read(&many(3.0), Aggregate::Sum), Some(half * 3.0));
        assert_eq!(PIVOTS.with_borrow(Vec::len), 1);
    }
}
