//! KPI row (sokkel-ui `KpiRow`): the key figures across a dashboard's top.

use gpui::{App, IntoElement, Window, div, prelude::*, px};
use sokkel_gpui::{Stat, tokens};

/// Figures in one box with a rule between each two. On a phone they stand two to a line, the last of
/// an odd number across the whole of its own.
#[derive(IntoElement)]
pub struct KpiRow {
    figures: Vec<Stat>,
}

impl KpiRow {
    pub fn new(figures: impl IntoIterator<Item = Stat>) -> Self {
        Self {
            figures: figures.into_iter().collect(),
        }
    }
}

impl RenderOnce for KpiRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let count = self.figures.len();
        let columns = if t.phone { 2 } else { count };
        let lines = count.div_ceil(columns.max(1));
        let rule = t.color("border");
        div()
            .grid()
            .grid_cols(columns as u16)
            .w_full()
            .min_w_0()
            .border_1()
            .rounded(t.radius("surface"))
            .border_color(t.color("border-strong"))
            .bg(t.color("card"))
            .children(self.figures.into_iter().enumerate().map(|(at, figure)| {
                let alone = at + 1 == count && at % columns == 0;
                let last = alone || at % columns + 1 == columns;
                div()
                    .min_w_0()
                    .p(px(16.0))
                    .border_color(rule)
                    .when(alone && columns > 1, |cell| cell.col_span(columns as u16))
                    .when(!last, |cell| cell.border_r_1())
                    .when(at / columns + 1 < lines, |cell| cell.border_b_1())
                    .child(figure)
            }))
    }
}
