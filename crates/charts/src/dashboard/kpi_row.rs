//! KPI row (sokkel-ui `KpiRow`): the key figures across a dashboard's top.

use gpui::{App, ElementId, IntoElement, Window, div, prelude::*, px};
use sokkel_gpui::parts::{own_width, side_fades};
use sokkel_gpui::{Stat, row, scroll_state, tokens};

/// Figures in one box with a rule between each two. On a phone they stand two to a line, the last of
/// an odd number across the whole of its own, unless the row scrolls there.
#[derive(IntoElement)]
pub struct KpiRow {
    figures: Vec<Stat>,
    scrolls: Option<ElementId>,
}

impl KpiRow {
    pub fn new(figures: impl IntoIterator<Item = Stat>) -> Self {
        Self {
            figures: figures.into_iter().collect(),
            scrolls: None,
        }
    }

    /// On a phone every figure on one short line, a size down and without its note or trend, that
    /// scrolls sideways under faded ends, so what stands under it starts high; the web's
    /// `phone="scroll"`. `id` is what its place is kept by.
    pub fn scroll_on_phone(mut self, id: impl Into<ElementId>) -> Self {
        self.scrolls = Some(id.into());
        self
    }
}

impl RenderOnce for KpiRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let count = self.figures.len();
        let rule = t.color("border");
        let radius = t.radius("surface");
        let frame = div()
            .w_full()
            .min_w_0()
            .border_1()
            .rounded(radius)
            .border_color(t.color("border-strong"))
            .bg(t.color("card"));
        if let Some(id) = self.scrolls.filter(|_| t.phone) {
            let area = scroll_state(id.clone(), window, cx);
            // what there is to scroll is known once the row has been laid out, and drawn a second time
            let (_, ruler) = own_width(id.clone(), window, cx);
            let figures = self.figures.into_iter().enumerate().map(|(at, figure)| {
                div()
                    .flex_none()
                    .px(t.px(12.0))
                    .py(t.px(8.0))
                    .border_color(rule)
                    .when(at + 1 < count, |cell| cell.border_r_1())
                    .child(figure.compact())
            });
            let line = row()
                .id(id)
                .items_stretch()
                .overflow_x_scroll()
                .track_scroll(&area)
                .children(figures);
            return frame.relative().child(line).child(ruler).children(side_fades(
                &area,
                t.color("card"),
                radius - px(1.0),
            ));
        }
        let columns = if t.phone { 2 } else { count };
        let lines = count.div_ceil(columns.max(1));
        frame
            .grid()
            .grid_cols(columns as u16)
            .children(self.figures.into_iter().enumerate().map(|(at, figure)| {
                let alone = at + 1 == count && at % columns == 0;
                let last = alone || at % columns + 1 == columns;
                div()
                    .min_w_0()
                    .p(t.px(16.0))
                    .border_color(rule)
                    .when(alone && columns > 1, |cell| cell.col_span(columns as u16))
                    .when(!last, |cell| cell.border_r_1())
                    .when(at / columns + 1 < lines, |cell| cell.border_b_1())
                    .child(figure)
            }))
    }
}
