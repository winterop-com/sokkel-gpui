use gpui::{prelude::*, px};
use sokkel_gpui::{Freshness, Meter, MeterOptimum, ProgressBar, col};

use super::NOW;
use crate::{Story, shelf, still};

const AGES: [(&str, i64); 6] = [
    ("Live", 1),
    ("Recent", 24),
    ("Stale", 150),
    ("Lost", 540),
    ("Hours", 7300),
    ("Days", 400_000),
];

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Meter", "Tones", (420.0, 330.0), |_, cx| {
            still(cx, |_, _| {
                col().w_full().gap(px(20.0)).children([
                    Meter::new("plain", 41.0).label("Rows exported").value_text("41 of 100"),
                    Meter::new("good", 38.0).label("Disk of harbor").bounds(70.0, 90.0),
                    Meter::new("warning", 82.0).label("Disk of juniper").bounds(70.0, 90.0),
                    Meter::new("critical", 96.0)
                        .label("Disk of larkspur")
                        .bounds(70.0, 90.0),
                    Meter::new("battery", 12.0)
                        .label("Battery")
                        .bounds(20.0, 50.0)
                        .optimum(MeterOptimum::High),
                    Meter::new("bare", 64.0).no_value(),
                ])
            })
        }),
        Story::new("Progress bar", "Shares", (420.0, 230.0), |_, cx| {
            still(cx, |_, _| {
                col().w_full().gap(px(20.0)).children([
                    ProgressBar::new("begun", 0.002).label("Loading tide-7b-instruct"),
                    ProgressBar::new("half", 0.46).label("Loading reef-8b"),
                    ProgressBar::new("quiet", 0.59).label("1.90 GB of 3.20 GB").quiet().sm(),
                    ProgressBar::new("bare", 0.8).no_value(),
                ])
            })
        }),
        Story::new("Freshness", "Ages", (460.0, 260.0), |_, cx| {
            still(cx, |window, cx| {
                col()
                    .gap(px(12.0))
                    .children(AGES.map(|(name, age)| {
                        shelf(name, window, cx)
                            .child(Freshness::new(name, Some(NOW - age * 1000)).now(NOW))
                            .child(Freshness::new((name, 1usize), Some(NOW - age * 1000)).now(NOW).no_dot())
                    }))
                    .child(shelf("Never", window, cx).child(Freshness::new("never", None)))
            })
        }),
    ]
}
