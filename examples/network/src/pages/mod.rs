//! The pages, and what several of them draw with.

pub mod alerts;
pub mod connections;
pub mod host;
pub mod map;
pub mod traffic;

use gpui::{Div, IntoElement, SharedString, div, prelude::*};
use sokkel_gpui::{Segment, Segmented, Tokens, col};

use crate::app::{Hand, Network};

/// A name with a line about it in the muted ink, as a cell of a table has them.
fn two_lines(name: impl IntoElement, about: Div, t: &Tokens) -> Div {
    let about = about.truncate().text_color(t.color("muted-foreground"));
    col().min_w_0().child(div().truncate().child(name)).child(about)
}

/// A few choices beside each other: each value and its label, and what the one pressed sets.
pub fn choose<T: Copy + PartialEq + 'static>(
    id: &'static str,
    label: &'static str,
    options: impl IntoIterator<Item = (T, impl Into<SharedString>)>,
    chosen: T,
    put: impl Fn(&mut Network, T) + 'static,
    hand: &Hand,
) -> Segmented {
    let (values, labels): (Vec<T>, Vec<SharedString>) =
        options.into_iter().map(|(value, label)| (value, label.into())).unzip();
    let segments = labels.into_iter().enumerate();
    let segments = segments.map(|(at, label)| Segment::new(at.to_string(), label));
    let chosen = values.iter().position(|value| *value == chosen);
    Segmented::new(id, label, segments.collect::<Vec<_>>())
        .value(chosen.map(|at| SharedString::from(at.to_string())))
        .on_change(hand.hear(move |app, at: &SharedString, _, _| {
            if let Some(value) = at.parse().ok().and_then(|at: usize| values.get(at)) {
                put(app, *value);
            }
        }))
}
