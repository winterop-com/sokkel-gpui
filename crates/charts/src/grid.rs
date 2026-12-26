//! Small multiples (sokkel-ui's `ChartGrid`): the same chart one time for each label of a field.

use std::rc::Rc;

use gpui::{App, ElementId, Pixels, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Columns, TextExt, TextRole, col, tokens};

use crate::axis::Scale;
use crate::chart::draw;
use crate::data::{distinct, label_of};
use crate::pen::{Painter, Rect, pos2, vec2};
use crate::sheet::{Axes, Sheet};
use crate::{Chart, ChartKind, ChartSpec, SERIES_ORDER};

/// A chart for each label of the field `facet`, from the rows with that label. The charts are side
/// by side, with their labels above them.
///
/// All charts have the same colors and orders, so one legend is sufficient. The kinds that draw
/// along categories have the same value axis, so bars of the same height have the same figure. For
/// kinds without such an axis, the end of the scale is `max` of the spec.
#[derive(IntoElement)]
pub struct ChartGrid {
    id: ElementId,
    kind: ChartKind,
    spec: ChartSpec,
    facet: String,
    order: Option<Vec<String>>,
    columns: u16,
    height: Pixels,
}

impl ChartGrid {
    pub fn new(
        id: impl Into<ElementId>,
        kind: ChartKind,
        spec: impl Into<ChartSpec>,
        facet: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            spec: spec.into(),
            facet: facet.into(),
            order: None,
            columns: 3,
            height: px(160.0),
        }
    }

    /// The first labels of the facet, in this order.
    pub fn facet_order(mut self, order: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.order = Some(order.into_iter().map(Into::into).collect());
        self
    }

    /// The number of charts side by side in a wide window. The default is 3.
    pub fn columns(mut self, columns: u16) -> Self {
        self.columns = columns;
        self
    }

    /// The height of each chart. The default is 160.
    pub fn height(mut self, height: impl Into<Pixels>) -> Self {
        self.height = height.into();
        self
    }
}

/// The spec of each label of `facet`, the names in all of them colored and ordered alike.
fn facets(spec: &ChartSpec, facet: &str, order: Option<&[String]>) -> Vec<(String, ChartSpec)> {
    let mut whole = spec.clone();
    if let Some(field) = &spec.series {
        whole.series_order = Some(distinct(&spec.rows, field, spec.series_order.as_deref()));
    }
    if let Some(field) = &spec.x {
        whole.order = Some(distinct(&spec.rows, field, spec.order.as_deref()));
    }
    let split = spec.series.as_ref().map(|_| &whole.series_order);
    let names = split.unwrap_or(&whole.order).clone().unwrap_or_default();
    let palette = spec.palette.clone().filter(|palette| !palette.is_empty());
    let palette = palette.unwrap_or_else(|| SERIES_ORDER.map(str::to_owned).to_vec());
    // several fields drawn are series of their own, the same ones in every chart
    if spec.series.is_some() || spec.y.len() < 2 {
        for (i, name) in names.into_iter().enumerate() {
            let own = spec.colors.iter().any(|(one, _)| *one == name) || spec.status_of(&name).is_some();
            if !own {
                whole.colors.push((name, palette[i % palette.len()].clone()));
            }
        }
    }
    let labels = distinct(&spec.rows, facet, order);
    let labels = labels.into_iter().filter(|label| !label.is_empty());
    labels
        .map(|label| {
            let rows = spec.rows.iter().filter(|row| label_of(row.get(facet)) == label);
            let one = ChartSpec {
                rows: rows.cloned().collect(),
                ..whole.clone()
            };
            (label, one)
        })
        .collect()
}

impl RenderOnce for ChartGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let facets = facets(&self.spec, &self.facet, self.order.as_deref());
        let room = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, self.height.into()));
        // drawn once unseen, for the axes each would take alone
        let axes = facets.iter().filter_map(|(_, spec)| {
            let sheet = Sheet::new(&t, Painter::new(window), room, None);
            draw(&sheet, self.kind, &spec.clone().said(cx));
            sheet.scales.get()
        });
        let axes: Vec<Axes> = axes.collect();
        let left = Scale::over(axes.iter().map(|axes| axes.0));
        let shared = left.map(|left| (left, Scale::over(axes.iter().filter_map(|axes| axes.1))));
        let charts = facets.into_iter().map(|(label, mut spec)| {
            let named = match spec.label.as_str() {
                "" => label.clone(),
                whole => format!("{whole}: {label}"),
            };
            spec.label = named;
            let mut chart = Chart::new((self.id.clone(), label.clone()), self.kind, Rc::new(spec)).height(self.height);
            chart.shared = shared;
            col()
                .min_w_0()
                .gap(px(4.0))
                .child(
                    div()
                        .truncate()
                        .text_role(&t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .child(SharedString::from(label)),
                )
                .child(chart)
        });
        Columns::new(self.columns).children(charts.collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Cell, Row};

    #[test]
    fn a_name_keeps_its_color_and_place_in_every_chart() {
        let row = |project: &str, state: &str| {
            Row::of([
                ("project", Cell::from(project)),
                ("state", Cell::from(state)),
                ("runs", Cell::Number(1.0)),
            ])
        };
        let rows = vec![row("harbor", "new"), row("harbor", "done"), row("juniper", "done")];
        let spec = ChartSpec::new(rows).x("state").y("runs");
        let facets = facets(&spec, "project", None);
        let labels: Vec<_> = facets
            .iter()
            .map(|(label, spec)| (label.as_str(), spec.rows.len()))
            .collect();
        assert_eq!(labels, [("harbor", 2), ("juniper", 1)]);
        let juniper = &facets[1].1;
        assert_eq!(
            juniper.order.as_deref(),
            Some(&["new".to_owned(), "done".to_owned()][..])
        );
        assert_eq!(juniper.colors[1], ("done".to_owned(), SERIES_ORDER[1].to_owned()));
    }
}
