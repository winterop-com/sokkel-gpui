//! A queue. It has the items in the order of the list, as in an album or a playlist. The play order
//! is separate, and has indexes into the list.
//!
//! - Shuffle changes only the play order, with the current item first. When shuffle goes off, the
//!   queue continues from the place of the current item in the list.
//! - Repeat sets what happens at the end of the order.
//! - After every change, the current item stays the current item.
//!
//! The saved format is the same as that of the queue on the web, so a queue saved there can be read
//! here. The position of the current item is `-1` in an empty queue. An order or a start that is
//! not an index is ignored.

use serde::{Deserialize, Serialize};

use crate::artwork::seed_hash;

/// How a queue repeats: not at all, the full queue, or only the current item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    /// The mode after this one: off, then the full queue, then the one item, then off again.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    /// The name of the mode in a saved queue: `off`, `all` or `one`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::All => "all",
            Self::One => "one",
        }
    }
}

/// The seed of a shuffle. The same seed gives the same order. It is a number, as in JavaScript
/// (used as `seed >>> 0`), or a text that is hashed first.
#[derive(Clone, Debug, PartialEq)]
pub enum Seed {
    Number(f64),
    Text(String),
}

impl From<u32> for Seed {
    fn from(n: u32) -> Self {
        Self::Number(f64::from(n))
    }
}

impl From<f64> for Seed {
    fn from(n: f64) -> Self {
        Self::Number(n)
    }
}

impl From<&str> for Seed {
    fn from(s: &str) -> Self {
        Self::Text(s.to_owned())
    }
}

impl From<String> for Seed {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}

/// A number as `value >>> 0` makes it: whole, then wrapped into 32 bits; 0 when not finite.
fn to_uint32(value: f64) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    value.trunc().rem_euclid(4_294_967_296.0) as u32
}

/// A generator of numbers from 0 up to 1 that gives the same run for the same seed (mulberry32), so
/// a shuffle can be told again. A text seed is hashed first.
pub fn seeded_random(seed: impl Into<Seed>) -> impl FnMut() -> f64 {
    let mut state = match seed.into() {
        Seed::Number(n) => to_uint32(n.floor()),
        Seed::Text(s) => seed_hash(&s),
    };
    move || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut mixed = (state ^ (state >> 15)).wrapping_mul(1 | state);
        mixed ^= mixed.wrapping_add((mixed ^ (mixed >> 7)).wrapping_mul(61 | mixed));
        f64::from(mixed ^ (mixed >> 14)) / 4_294_967_296.0
    }
}

/// A generator seeded from the clock.
fn clock_random() -> impl FnMut() -> f64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9e37_79b9, |since| since.subsec_nanos() ^ since.as_secs() as u32);
    seeded_random(nanos)
}

/// The random a seed draws from, or the clock's without one.
fn random_of(seed: Option<Seed>) -> Box<dyn FnMut() -> f64> {
    match seed {
        Some(seed) => Box::new(seeded_random(seed)),
        None => Box::new(clock_random()),
    }
}

/// The indexes 0 up to `count`, in order.
fn in_order(count: usize) -> Vec<usize> {
    (0..count).collect()
}

/// A shuffled play order of `count` items with `first` leading it (floored and held to the list)
/// and the rest in a Fisher-Yates shuffle drawn from `random`: shuffle says what comes after the
/// item playing, not what plays.
pub fn shuffled_order(count: usize, first: f64, random: &mut dyn FnMut() -> f64) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }
    let lead = if first.is_finite() {
        first.floor().max(0.0).min((count - 1) as f64) as usize
    } else {
        0
    };
    let mut rest: Vec<usize> = (0..count).filter(|index| *index != lead).collect();
    for index in (1..rest.len()).rev() {
        let other = ((random() * (index + 1) as f64).floor() as usize).min(index);
        rest.swap(index, other);
    }
    let mut order = Vec::with_capacity(count);
    order.push(lead);
    order.extend(rest);
    order
}

/// The order given, when it holds each index from 0 up to `count` once.
fn as_order(order: &[i64], count: usize) -> Option<Vec<usize>> {
    if order.len() != count {
        return None;
    }
    let mut seen = vec![false; count];
    for &index in order {
        if index < 0 || index as usize >= count || seen[index as usize] {
            return None;
        }
        seen[index as usize] = true;
    }
    Some(order.iter().map(|index| *index as usize).collect())
}

fn is_in_order(order: &[usize]) -> bool {
    order.iter().enumerate().all(|(position, index)| *index == position)
}

/// Where `index` stands in `order`, or -1.
fn position_of(order: &[usize], index: i64) -> i64 {
    order
        .iter()
        .position(|one| index >= 0 && *one as i64 == index)
        .map_or(-1, |at| at as i64)
}

/// The start options of a new queue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueueOptions {
    /// The index in the list of the first item to play. The default is the first in the play order.
    /// The number is rounded down and limited to the list.
    pub start: Option<f64>,
    /// Whether the queue is shuffled. By default, it is shuffled when `order` is different from the
    /// order of the list.
    pub shuffle: Option<bool>,
    pub repeat: RepeatMode,
    /// The seed of a shuffle. The same seed gives the same order. The default comes from the clock.
    pub seed: Option<Seed>,
    /// A complete play order, such as a saved one. Each entry is an index into the list.
    pub order: Option<Vec<i64>>,
}

/// The options for a shuffle with [`Queue::shuffled`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShuffleOptions {
    pub seed: Option<Seed>,
    /// A complete shuffled order.
    pub order: Option<Vec<i64>>,
}

/// The place for new items from [`Queue::add`]: immediately after the current item, or at the end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueWhere {
    Next,
    #[default]
    End,
}

/// One item of a queue, with its index in the list and its position in the play order.
#[derive(Clone, Debug, PartialEq)]
pub struct QueueEntry<T> {
    pub item: T,
    pub index: usize,
    pub position: usize,
}

/// The items in the order of the list, and their play order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Kept<T>")]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Queue<T> {
    items: Vec<T>,
    /// Each index into `items` once, by the list's own order unless shuffled.
    order: Vec<usize>,
    /// Where the current item stands in `order`, or -1 in an empty queue.
    at: i64,
    shuffle: bool,
    repeat: RepeatMode,
}

/// A queue as it was kept, which something else may have cut or changed since.
#[derive(Deserialize)]
struct Kept<T> {
    items: Vec<T>,
    #[serde(default)]
    order: Vec<i64>,
    #[serde(default)]
    at: i64,
    #[serde(default)]
    shuffle: bool,
    #[serde(default)]
    repeat: RepeatMode,
}

impl<T> From<Kept<T>> for Queue<T> {
    /// Reads a saved queue. An entry of the order that is not an item is ignored, and an item that
    /// is not in the order plays last.
    fn from(kept: Kept<T>) -> Self {
        let count = kept.items.len();
        let named = usize::try_from(kept.at).ok().and_then(|at| kept.order.get(at));
        let current = named.and_then(|index| usize::try_from(*index).ok());
        let current = current.filter(|index| *index < count).unwrap_or(0);
        let order = match kept.shuffle {
            true => {
                let mut seen = vec![false; count];
                let kept = kept.order.iter().filter_map(|index| usize::try_from(*index).ok());
                kept.chain(0..count)
                    .filter(|index| *index < count && !std::mem::replace(&mut seen[*index], true))
                    .collect()
            }
            false => in_order(count),
        };
        Self {
            at: position_of(&order, current as i64),
            items: kept.items,
            order,
            shuffle: kept.shuffle,
            repeat: kept.repeat,
        }
    }
}

impl<T: Clone> Queue<T> {
    /// A queue of `items`. When it is shuffled, the play order comes from `seed`, with the `start`
    /// item first, unless `order` gives a complete order. If the given order is not an order of the
    /// items, the queue makes a new one.
    pub fn new(items: Vec<T>, options: QueueOptions) -> Self {
        let count = items.len();
        let repeat = options.repeat;
        if count == 0 {
            return Self {
                items,
                order: Vec::new(),
                at: -1,
                shuffle: options.shuffle.unwrap_or(false),
                repeat,
            };
        }
        let given = options.order.as_deref().and_then(|order| as_order(order, count));
        let shuffle = options
            .shuffle
            .unwrap_or_else(|| given.as_deref().is_some_and(|order| !is_in_order(order)));
        let start = options
            .start
            .filter(|start| start.is_finite())
            .map(|start| start.floor().max(0.0).min((count - 1) as f64) as usize);
        if shuffle {
            let order = given.unwrap_or_else(|| {
                let mut random = random_of(options.seed);
                shuffled_order(count, start.unwrap_or(0) as f64, &mut random)
            });
            let at = start.map_or(0, |start| position_of(&order, start as i64));
            return Self {
                items,
                order,
                at,
                shuffle,
                repeat,
            };
        }
        Self {
            items,
            order: in_order(count),
            at: start.unwrap_or(0) as i64,
            shuffle,
            repeat,
        }
    }

    /// The items in the order of the list.
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// The play order. Each entry is an index into the items. It is the order of the list unless
    /// the queue is shuffled.
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    /// The position of the current item in the play order, or -1 in an empty queue.
    pub fn at(&self) -> i64 {
        self.at
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    /// The index of the current item in the list, or -1 in an empty queue.
    pub fn index(&self) -> i64 {
        if self.at < 0 {
            return -1;
        }
        self.order.get(self.at as usize).map_or(-1, |index| *index as i64)
    }

    /// The current item. It is `None` in an empty queue.
    pub fn item(&self) -> Option<&T> {
        usize::try_from(self.index())
            .ok()
            .and_then(|index| self.items.get(index))
    }

    /// The items in the play order, for a list of the next items. For only the items after the
    /// current one, skip the items up to and including `at`.
    pub fn ordered(&self) -> Vec<QueueEntry<T>> {
        self.order
            .iter()
            .enumerate()
            .map(|(position, &index)| QueueEntry {
                item: self.items[index].clone(),
                index,
                position,
            })
            .collect()
    }

    /// The items after the current item, in the play order.
    pub fn up_next(&self) -> Vec<QueueEntry<T>> {
        let skip = (self.at + 1).max(0) as usize;
        self.ordered().into_iter().skip(skip).collect()
    }

    fn with_at(&self, at: i64) -> Self {
        Self { at, ..self.clone() }
    }

    /// The queue with the item at `index` in the list as the current item. The play order does not
    /// change.
    pub fn play(&self, index: usize) -> Self {
        let at = position_of(&self.order, index as i64);
        if at < 0 || at == self.at {
            self.clone()
        } else {
            self.with_at(at)
        }
    }

    /// The queue after a press on next: the next item in the play order. At the end, it starts
    /// again when it repeats all or one. Without repeat, the result is `None`. With repeat of one
    /// item, next also goes to the next item, because the press shows that the user wants another
    /// item.
    pub fn next(&self) -> Option<Self> {
        if self.at < 0 {
            return None;
        }
        if ((self.at + 1) as usize) < self.order.len() {
            return Some(self.with_at(self.at + 1));
        }
        (self.repeat != RepeatMode::Off).then(|| self.with_at(0))
    }

    /// The queue after a press on previous: the item before this one in the play order. At the
    /// start, it goes to the end only when it repeats all. Otherwise the result is `None`, and a
    /// player then starts the current item again.
    pub fn previous(&self) -> Option<Self> {
        if self.at < 0 {
            return None;
        }
        if self.at > 0 {
            return Some(self.with_at(self.at - 1));
        }
        (self.repeat == RepeatMode::All).then(|| self.with_at(self.order.len() as i64 - 1))
    }

    /// The queue after the current item has played to its end.
    ///
    /// - With repeat of one item, it is the same item again.
    /// - Otherwise it is the next item in the play order.
    /// - At the end, it is the first item when the queue repeats all, and `None` when the queue is
    ///   complete.
    pub fn ended(&self) -> Option<Self> {
        if self.at < 0 {
            return None;
        }
        if self.repeat == RepeatMode::One {
            return Some(self.clone());
        }
        if ((self.at + 1) as usize) < self.order.len() {
            return Some(self.with_at(self.at + 1));
        }
        (self.repeat == RepeatMode::All).then(|| self.with_at(0))
    }

    /// The queue with shuffle on or off. The current item continues to play.
    ///
    /// With shuffle, the current item is first in an order from the seed, unless `order` gives a
    /// complete order. Without shuffle, the order is that of the list, and the current item keeps
    /// its place in it.
    pub fn shuffled(&self, shuffle: bool, options: ShuffleOptions) -> Self {
        let count = self.items.len();
        let current = self.index();
        if !shuffle {
            return Self {
                order: in_order(count),
                at: current,
                shuffle,
                ..self.clone()
            };
        }
        if count == 0 {
            return Self {
                shuffle,
                ..self.clone()
            };
        }
        let given = options.order.as_deref().and_then(|order| as_order(order, count));
        let order = given.unwrap_or_else(|| {
            let mut random = random_of(options.seed);
            shuffled_order(count, current as f64, &mut random)
        });
        let at = position_of(&order, current);
        Self {
            order,
            at,
            shuffle,
            ..self.clone()
        }
    }

    /// The queue with the repeat mode `repeat`.
    pub fn repeating(&self, repeat: RepeatMode) -> Self {
        Self { repeat, ..self.clone() }
    }

    /// The queue with the new items `added`. For [`QueueWhere::Next`], they are immediately after
    /// the current item, in the list and in the play order. Otherwise they are at the end of both.
    /// In an empty queue, the first new item becomes the current item.
    pub fn add(&self, added: &[T], place: QueueWhere) -> Self {
        let count = added.len();
        if count == 0 {
            return self.clone();
        }
        let current = self.index();
        let next = place == QueueWhere::Next && current >= 0;
        let at_list = if next { current as usize + 1 } else { self.items.len() };
        let mut items: Vec<T> = self.items[..at_list].to_vec();
        items.extend_from_slice(added);
        items.extend_from_slice(&self.items[at_list..]);
        // what is added goes after the current item, so it keeps its place; an empty queue starts
        // on the first added
        let at = self.at.max(0);
        if !self.shuffle {
            return Self {
                order: in_order(items.len()),
                items,
                at,
                ..self.clone()
            };
        }
        let moved: Vec<usize> = self
            .order
            .iter()
            .map(|&index| if index >= at_list { index + count } else { index })
            .collect();
        let fresh = (0..count).map(|index| at_list + index);
        let order = if next {
            let cut = (self.at + 1) as usize;
            let mut order = moved[..cut].to_vec();
            order.extend(fresh);
            order.extend_from_slice(&moved[cut..]);
            order
        } else {
            let mut order = moved;
            order.extend(fresh);
            order
        };
        Self {
            items,
            order,
            at,
            ..self.clone()
        }
    }

    /// The queue without the items at `indexes` in the list. An index that is not in the list is
    /// ignored. The current item stays the current item. If it is removed, the next item in the
    /// play order replaces it, or the previous one at the end.
    pub fn remove(&self, indexes: &[i64]) -> Self {
        let count = self.items.len();
        let gone: std::collections::BTreeSet<usize> = indexes
            .iter()
            .filter(|index| **index >= 0 && (**index as usize) < count)
            .map(|index| *index as usize)
            .collect();
        if gone.is_empty() {
            return self.clone();
        }
        // each kept index moves down by the removed ones before it
        let mut shift = Vec::with_capacity(count);
        let mut removed = 0;
        for index in 0..count {
            shift.push(index - removed);
            if gone.contains(&index) {
                removed += 1;
            }
        }
        let items: Vec<T> = self
            .items
            .iter()
            .enumerate()
            .filter(|(index, _)| !gone.contains(index))
            .map(|(_, item)| item.clone())
            .collect();
        let order: Vec<usize> = self
            .order
            .iter()
            .filter(|index| !gone.contains(index))
            .map(|index| shift[*index])
            .collect();
        if order.is_empty() {
            return Self {
                items,
                order,
                at: -1,
                ..self.clone()
            };
        }
        let current = self.index();
        if current < 0 || !gone.contains(&(current as usize)) {
            let at = if current < 0 {
                -1
            } else {
                position_of(&order, shift[current as usize] as i64)
            };
            return Self {
                items,
                order,
                at,
                ..self.clone()
            };
        }
        let before = self.order[..self.at.max(0) as usize]
            .iter()
            .filter(|index| !gone.contains(index))
            .count();
        let at = before.min(order.len() - 1) as i64;
        Self {
            items,
            order,
            at,
            ..self.clone()
        }
    }

    /// The queue after the item at position `from` in the play order moves to position `to`, as in
    /// a list of the next items. In the order of the list, the list changes also. With shuffle,
    /// only the play order changes. The current item stays the current item.
    pub fn moved(&self, from: usize, to: usize) -> Self {
        let count = self.order.len();
        if from == to || from >= count || to >= count {
            return self.clone();
        }
        let current = self.index();
        if self.shuffle {
            let order = moved(&self.order, from, to);
            let at = position_of(&order, current);
            return Self {
                order,
                at,
                ..self.clone()
            };
        }
        let places = moved(&in_order(count), from, to);
        Self {
            items: places.iter().map(|&index| self.items[index].clone()).collect(),
            at: position_of(&places, current),
            ..self.clone()
        }
    }
}

/// `list` with the entry at `from` taken out and put back at `to`.
pub fn moved<V: Clone>(list: &[V], from: usize, to: usize) -> Vec<V> {
    let mut next = list.to_vec();
    let entry = next.remove(from);
    next.insert(to.min(next.len()), entry);
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: [&str; 5] = ["a", "b", "c", "d", "e"];

    fn items() -> Vec<&'static str> {
        ITEMS.to_vec()
    }

    fn queue(options: QueueOptions) -> Queue<&'static str> {
        Queue::new(items(), options)
    }

    fn start(at: usize) -> QueueOptions {
        QueueOptions {
            start: Some(at as f64),
            ..Default::default()
        }
    }

    fn given(order: [usize; 5], at: usize) -> QueueOptions {
        QueueOptions {
            order: Some(order.iter().map(|i| *i as i64).collect()),
            start: Some(at as f64),
            ..Default::default()
        }
    }

    #[test]
    fn a_kept_queue_whose_order_no_longer_fits_reads_back_whole() {
        let read = |order: &[i64], at: i64, shuffle: bool| {
            Queue::from(Kept {
                items: items(),
                order: order.to_vec(),
                at,
                shuffle,
                repeat: RepeatMode::Off,
            })
        };
        let cut = read(&[9, 2, 2, -1, 0], 1, true);
        assert_eq!((cut.order(), cut.item()), ([2, 0, 1, 3, 4].as_slice(), Some(&"c")));
        assert_eq!(cut.ordered().len(), 5);
        assert_eq!(read(&[4, 3], 7, true).item(), Some(&"a"));
        assert_eq!(read(&[0, 1, 2], 2, false).index(), 2);
        let none = Queue::<&str>::from(Kept {
            items: Vec::new(),
            order: vec![3],
            at: 0,
            shuffle: true,
            repeat: RepeatMode::All,
        });
        assert_eq!((none.at(), none.ended().is_none()), (-1, true));
    }

    /// The items in the order they play.
    fn played(queue: &Queue<&str>) -> String {
        queue.order.iter().map(|&i| queue.items[i]).collect()
    }

    fn joined(queue: &Queue<&str>) -> String {
        queue.items.concat()
    }

    #[test]
    fn repeat_steps_from_off_to_all_to_one_and_back() {
        assert_eq!(RepeatMode::Off.next(), RepeatMode::All);
        assert_eq!(RepeatMode::All.next(), RepeatMode::One);
        assert_eq!(RepeatMode::One.next(), RepeatMode::Off);
    }

    #[test]
    fn a_seeded_shuffle_gives_the_same_run_for_the_same_seed() {
        let mut first = seeded_random("harbor");
        let mut second = seeded_random("harbor");
        for _ in 0..4 {
            let (one, two) = (first(), second());
            assert_eq!(one, two);
            assert!((0.0..1.0).contains(&one));
        }
        assert_ne!(seeded_random("juniper")(), seeded_random("harbor")());
    }

    #[test]
    fn a_seeded_shuffle_puts_the_given_item_first_and_every_other_once_after_it() {
        let order = shuffled_order(8, 5.0, &mut seeded_random(7));
        assert_eq!(order[0], 5);
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(sorted, (0..8).collect::<Vec<_>>());
        assert_eq!(shuffled_order(8, 5.0, &mut seeded_random(7)), order);
        assert!(shuffled_order(0, 0.0, &mut seeded_random(1)).is_empty());
        assert_eq!(shuffled_order(3, 9.0, &mut seeded_random(1))[0], 2);
    }

    #[test]
    fn a_new_queue_plays_the_list_in_its_own_order_from_the_start() {
        let q = queue(start(2));
        assert_eq!(q.order, [0, 1, 2, 3, 4]);
        assert_eq!(q.index(), 2);
        assert_eq!(q.item(), Some(&"c"));
    }

    #[test]
    fn a_new_queue_shuffled_leads_with_the_start_and_leaves_the_list_alone() {
        let options = || QueueOptions {
            start: Some(3.0),
            shuffle: Some(true),
            seed: Some("harbor".into()),
            ..Default::default()
        };
        let q = queue(options());
        assert_eq!(q.at, 0);
        assert_eq!(q.item(), Some(&"d"));
        assert_eq!(q.items, ITEMS);
        assert_eq!(queue(options()).order, q.order);
    }

    #[test]
    fn a_new_queue_takes_an_order_given_whole_and_draws_one_in_place_of_an_order_that_is_not() {
        let kept = queue(given([4, 2, 0, 1, 3], 0));
        assert!(kept.shuffle);
        assert_eq!(kept.at, 2);
        let plain = queue(QueueOptions {
            order: Some(vec![0, 1, 2, 3, 4]),
            ..Default::default()
        });
        assert!(!plain.shuffle);
        let broken = queue(QueueOptions {
            order: Some(vec![0, 0, 1]),
            shuffle: Some(true),
            start: Some(1.0),
            seed: Some(1.into()),
            ..Default::default()
        });
        assert_eq!(broken.order.len(), 5);
        assert_eq!(broken.item(), Some(&"b"));
    }

    #[test]
    fn a_new_queue_starts_from_the_first_item_without_a_start() {
        assert_eq!(queue(QueueOptions::default()).at, 0);
        let shuffled = Queue::new(
            vec!["a", "b"],
            QueueOptions {
                shuffle: Some(true),
                seed: Some(1.into()),
                ..Default::default()
            },
        );
        let mut sorted = shuffled.order.clone();
        sorted.sort();
        assert_eq!(sorted, [0, 1]);
        assert_eq!(shuffled.at, 0);
    }

    #[test]
    fn an_empty_queue_holds_nothing() {
        let q = Queue::<&str>::new(Vec::new(), QueueOptions::default());
        assert_eq!(q.at, -1);
        assert_eq!(q.item(), None);
        assert!(q.next().is_none());
        assert!(q.previous().is_none());
        assert!(q.ended().is_none());
    }

    #[test]
    fn steps_along_the_play_order() {
        let q = queue(QueueOptions {
            order: Some(vec![2, 0, 4, 1, 3]),
            ..Default::default()
        });
        assert_eq!(q.next().unwrap().item(), Some(&"a"));
        assert_eq!(q.next().unwrap().next().unwrap().item(), Some(&"e"));
        assert_eq!(q.next().unwrap().previous().unwrap().item(), Some(&"c"));
    }

    #[test]
    fn stops_at_the_ends_without_repeat() {
        let last = queue(start(4));
        assert!(last.next().is_none());
        assert!(last.ended().is_none());
        assert!(queue(QueueOptions::default()).previous().is_none());
    }

    #[test]
    fn goes_round_the_order_while_it_repeats_all() {
        let last = queue(QueueOptions {
            start: Some(4.0),
            repeat: RepeatMode::All,
            ..Default::default()
        });
        assert_eq!(last.next().unwrap().index(), 0);
        assert_eq!(last.ended().unwrap().index(), 0);
        let first = queue(QueueOptions {
            repeat: RepeatMode::All,
            ..Default::default()
        });
        assert_eq!(first.previous().unwrap().index(), 4);
    }

    fn one(at: usize) -> QueueOptions {
        QueueOptions {
            start: Some(at as f64),
            repeat: RepeatMode::One,
            ..Default::default()
        }
    }

    #[test]
    fn plays_one_item_again_at_its_end_but_moves_on_at_a_press_of_next() {
        let q = queue(one(1));
        assert_eq!(q.ended().unwrap(), q);
        assert_eq!(q.next().unwrap().index(), 2);
        assert_eq!(queue(one(4)).next().unwrap().index(), 0);
    }

    #[test]
    fn repeating_one_steps_back_within_the_order_but_not_round_from_the_first_item() {
        assert_eq!(queue(one(2)).previous().unwrap().index(), 1);
        assert!(queue(one(0)).previous().is_none());
        let shuffled = queue(QueueOptions {
            repeat: RepeatMode::One,
            ..given([2, 0, 4, 1, 3], 2)
        });
        assert!(shuffled.previous().is_none());
    }

    #[test]
    fn jumps_to_an_item_where_it_stands_in_the_play_order() {
        let q = queue(QueueOptions {
            order: Some(vec![2, 0, 4, 1, 3]),
            ..Default::default()
        });
        let jumped = q.play(1);
        assert_eq!(jumped.at, 3);
        assert_eq!(jumped.next().unwrap().item(), Some(&"d"));
        assert_eq!(q.play(9), q);
    }

    #[test]
    fn keeps_the_current_item_and_puts_it_first_when_shuffled() {
        let q = queue(start(3)).shuffled(
            true,
            ShuffleOptions {
                seed: Some(4.into()),
                order: None,
            },
        );
        assert_eq!(q.at, 0);
        assert_eq!(q.item(), Some(&"d"));
        assert_eq!(q.items, ITEMS);
    }

    #[test]
    fn carries_on_from_the_item_in_the_list_once_unshuffled() {
        let back = queue(given([2, 0, 4, 1, 3], 4)).shuffled(false, ShuffleOptions::default());
        assert_eq!(back.order, [0, 1, 2, 3, 4]);
        assert_eq!(back.item(), Some(&"e"));
        assert_eq!(back.at, 4);
    }

    #[test]
    fn takes_a_shuffled_order_given_whole() {
        let q = queue(start(1)).shuffled(
            true,
            ShuffleOptions {
                seed: None,
                order: Some(vec![3, 1, 0, 2, 4]),
            },
        );
        assert_eq!(q.at, 1);
        assert_eq!(q.item(), Some(&"b"));
    }

    #[test]
    fn changes_how_it_repeats_and_nothing_else() {
        let q = queue(QueueOptions::default());
        assert_eq!(q.repeating(RepeatMode::Off), q);
        let all = q.repeating(RepeatMode::All);
        assert_eq!(all.repeat, RepeatMode::All);
        assert_eq!(all.order, q.order);
        assert_eq!(all.at, q.at);
    }

    #[test]
    fn adding_in_order_puts_items_after_the_current_one_or_at_the_end() {
        let q = queue(start(1));
        let next = q.add(&["x", "y"], QueueWhere::Next);
        assert_eq!(joined(&next), "abxycde");
        assert_eq!(next.item(), Some(&"b"));
        assert_eq!(next.next().unwrap().item(), Some(&"x"));
        assert_eq!(joined(&q.add(&["x"], QueueWhere::End)), "abcdex");
        assert_eq!(q.add(&[], QueueWhere::End), q);
    }

    #[test]
    fn adding_shuffled_plays_the_added_next_or_last_keeping_the_current_item() {
        let q = queue(given([2, 0, 4, 1, 3], 0));
        let next = q.add(&["x"], QueueWhere::Next);
        assert_eq!(joined(&next), "axbcde");
        assert_eq!(played(&next), "caxebd");
        assert_eq!(next.item(), Some(&"a"));
        let last = q.add(&["x"], QueueWhere::End);
        assert_eq!(played(&last), "caebdx");
        assert_eq!(last.item(), Some(&"a"));
    }

    #[test]
    fn adding_starts_an_empty_queue_on_the_first_added() {
        let q = Queue::new(Vec::new(), QueueOptions::default()).add(&["x", "y"], QueueWhere::End);
        assert_eq!(q.at, 0);
        assert_eq!(q.item(), Some(&"x"));
    }

    #[test]
    fn removing_keeps_the_current_item_current() {
        let q = queue(start(3)).remove(&[0, 4]);
        assert_eq!(joined(&q), "bcd");
        assert_eq!(q.item(), Some(&"d"));
        assert_eq!(q.order, [0, 1, 2]);
    }

    #[test]
    fn removing_the_current_item_moves_on_to_the_next_in_the_play_order() {
        let removed = queue(given([2, 0, 4, 1, 3], 0)).remove(&[0]);
        assert_eq!(played(&removed), "cebd");
        assert_eq!(removed.item(), Some(&"e"));
        let last_gone = queue(start(4)).remove(&[4]);
        assert_eq!(last_gone.item(), Some(&"d"));
    }

    #[test]
    fn removing_everything_holds_nothing_and_unknown_indexes_are_ignored() {
        let q = queue(QueueOptions::default());
        assert_eq!(q.remove(&[0, 1, 2, 3, 4]).at, -1);
        assert_eq!(q.remove(&[9]), q);
    }

    #[test]
    fn moving_in_order_moves_the_list_with_the_play_order() {
        let q = queue(start(2)).moved(4, 1);
        assert_eq!(joined(&q), "aebcd");
        assert_eq!(q.item(), Some(&"c"));
        assert_eq!(q.at, 3);
    }

    #[test]
    fn moving_shuffled_moves_only_the_play_order() {
        let m = queue(given([2, 0, 4, 1, 3], 0)).moved(4, 2);
        assert_eq!(m.items, ITEMS);
        assert_eq!(played(&m), "cadeb");
        assert_eq!(m.item(), Some(&"a"));
    }

    #[test]
    fn moving_the_current_item_keeps_it_current() {
        let q = queue(start(0)).moved(0, 3);
        assert_eq!(joined(&q), "bcdae");
        assert_eq!(q.item(), Some(&"a"));
        assert_eq!(q.moved(1, 9), q);
    }

    #[test]
    fn lists_what_plays_with_its_place_in_the_list_and_in_the_order() {
        let q = queue(given([2, 0, 4, 1, 3], 0));
        assert_eq!(
            q.up_next(),
            [
                QueueEntry {
                    item: "e",
                    index: 4,
                    position: 2
                },
                QueueEntry {
                    item: "b",
                    index: 1,
                    position: 3
                },
                QueueEntry {
                    item: "d",
                    index: 3,
                    position: 4
                },
            ]
        );
    }
}
