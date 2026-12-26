//! Dashboard grid (sokkel-design `parts/dashboard-grid`): twelve columns. The width of each panel
//! is the share of its span of the grid's own width, and never of the window's width.

use gpui::{AnyElement, App, ElementId, IntoElement, Pixels, Window, div, prelude::*, px};
use sokkel_gpui::parts::own_width;
use sokkel_gpui::tokens;

/// The share of the dashboard's width for a panel. In a narrow grid, a panel gets more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PanelSpan {
    Sixth,
    Quarter,
    #[default]
    Third,
    Half,
    TwoThirds,
    Full,
}

impl PanelSpan {
    pub const ALL: [Self; 6] = [
        Self::Sixth,
        Self::Quarter,
        Self::Third,
        Self::Half,
        Self::TwoThirds,
        Self::Full,
    ];

    /// How many of the twelve columns it takes in a grid `width` wide.
    pub(super) fn columns(self, width: Pixels) -> u16 {
        let (wide, tablet) = (width >= px(896.0), width >= px(672.0));
        match self {
            Self::Sixth if wide => 2,
            Self::Sixth if tablet => 4,
            Self::Quarter if wide => 3,
            Self::Sixth | Self::Quarter => 6,
            Self::Third if wide => 4,
            Self::Half if wide => 6,
            Self::TwoThirds if wide => 8,
            _ => 12,
        }
    }

    /// The name of the span in a saved layout, and in the ids of the words.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sixth => "sixth",
            Self::Quarter => "quarter",
            Self::Third => "third",
            Self::Half => "half",
            Self::TwoThirds => "two-thirds",
            Self::Full => "full",
        }
    }
}

struct Cell {
    span: PanelSpan,
    gauge: bool,
    panel: AnyElement,
}

/// Panels in their order. All panels in a row have the height of the tallest one.
#[derive(IntoElement)]
pub struct DashboardGrid {
    id: ElementId,
    dense: bool,
    cells: Vec<Cell>,
}

impl DashboardGrid {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            dense: false,
            cells: Vec::new(),
        }
    }

    /// Sets a space of 6 between the panels, in place of the gap of a section.
    pub fn dense(mut self, dense: bool) -> Self {
        self.dense = dense;
        self
    }

    pub fn panel(self, span: PanelSpan, panel: impl IntoElement) -> Self {
        self.cell(span, false, panel)
    }

    /// Adds a dial. On a phone, there are two dials in a row.
    pub fn gauge(self, span: PanelSpan, panel: impl IntoElement) -> Self {
        self.cell(span, true, panel)
    }

    pub(super) fn cell(mut self, span: PanelSpan, gauge: bool, panel: impl IntoElement) -> Self {
        self.cells.push(Cell {
            span,
            gauge,
            panel: panel.into_any_element(),
        });
        self
    }

    pub(super) fn len(&self) -> usize {
        self.cells.len()
    }
}

impl RenderOnce for DashboardGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let gap = if self.dense { px(6.0) } else { t.density("section-gap") };
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let width = width.unwrap_or(window.viewport_size().width);
        let cells = self.cells.into_iter().map(|cell| {
            let columns = match cell.span {
                span if cell.gauge && span != PanelSpan::Full && width < px(672.0) => 6,
                span => span.columns(width),
            };
            div().flex().min_w_0().col_span(columns).child(cell.panel)
        });
        div()
            .id(self.id)
            .relative()
            .grid()
            .grid_cols(12)
            .w_full()
            .min_w_0()
            .gap(gap)
            .children(cells)
            .child(div().absolute().inset_0().child(ruler))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_takes_more_columns_in_a_narrow_grid() {
        let across = |width: f32| PanelSpan::ALL.map(|span| span.columns(px(width)));
        assert_eq!(across(960.0), [2, 3, 4, 6, 8, 12]);
        assert_eq!(across(700.0), [4, 6, 12, 12, 12, 12]);
        assert_eq!(across(390.0), [6, 6, 12, 12, 12, 12]);
    }
}
