use gpui::{AnyElement, Pixels, Point, SharedString, point, prelude::*, px};
use sokkel_gpui::{col, row};
use sokkel_gpui_charts::data::{Cell, Row, format_value};
use sokkel_gpui_charts::{ChartKind, ChartPanel, ChartSpec};

use crate::Story;

mod categories;
mod dashboard;
mod flows;
mod panels;
mod round;
mod scores;
mod spreads;
mod stacked;
mod states;

pub fn stories() -> Vec<Story> {
    [
        categories::stories(),
        spreads::stories(),
        round::stories(),
        flows::stories(),
        stacked::stories(),
        states::stories(),
        panels::stories(),
        scores::stories(),
        dashboard::stories(),
    ]
    .concat()
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn figures() -> impl Fn(f64) -> String + 'static {
    |value| format_value(value, None)
}

fn job_runs(job: &str, runs: f64) -> Row {
    Row::of([("job", Cell::from(job)), ("runs", Cell::Number(runs))])
}

/// Rows of panels under each other, across the page.
fn board(rows: impl IntoIterator<Item = AnyElement>) -> impl IntoElement {
    col().w_full().gap(px(16.0)).children(rows)
}

fn pair(left: impl IntoElement, right: impl IntoElement) -> impl IntoElement {
    row().w_full().items_start().gap(px(16.0)).child(left).child(right)
}

fn three<const N: usize>(panels: [ChartPanel; N]) -> impl IntoElement {
    row().w_full().items_start().gap(px(16.0)).children(panels)
}

/// A chart in its frame, without the frame's own tools: the charts' stories are of the charts.
fn panel(title: &'static str, subtitle: &'static str, kind: ChartKind, spec: ChartSpec) -> ChartPanel {
    let id = SharedString::from(format!("{title} {subtitle}"));
    let panel = ChartPanel::new(id, title, kind, spec)
        .height(px(224.0))
        .expandable(false)
        .data(false);
    if subtitle.is_empty() {
        panel
    } else {
        panel.subtitle(subtitle)
    }
}
