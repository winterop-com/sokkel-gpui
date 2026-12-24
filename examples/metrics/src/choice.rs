//! What a control offers one of: each choice named by its word, which is its id there too.

use sokkel_gpui::{Segment, Segmented, SelectOption};

use crate::app::Hand;
use crate::app::Metrics;
use gpui::{Context, SharedString, Window};

/// One of a fixed few, by its word.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    fn word(self) -> &'static str;

    fn named(word: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.word() == word)
    }
}

/// The choices as a select's options.
pub fn options<T: Choice>(offered: &[T]) -> Vec<SelectOption> {
    offered
        .iter()
        .map(|one| SelectOption::new(one.word(), one.word()))
        .collect()
}

/// The choices side by side; `pick` hears the one pressed.
pub fn segments<T: Choice>(
    label: &'static str,
    offered: &[T],
    now: T,
    hand: &Hand,
    pick: impl Fn(&mut Metrics, T, &mut Window, &mut Context<Metrics>) + 'static,
) -> Segmented {
    let segments: Vec<Segment> = offered.iter().map(|one| Segment::new(one.word(), one.word())).collect();
    Segmented::new(label, label, segments)
        .value(SharedString::from(now.word()))
        .on_change(hand.hear(move |app, word: &SharedString, window, cx| {
            if let Some(one) = T::named(word) {
                pick(app, one, window, cx);
            }
        }))
}
