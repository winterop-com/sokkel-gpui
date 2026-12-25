//! A chart opened from a link: rebuilt from the data and the view the link carries, then kept here
//! if wanted.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Task, Window, prelude::*, px};
use sokkel_gpui::{Button, Cell, Column, ControlSize, PageHeader, PageState, Section, Table, col, icons, now, tokens};
use tidevann_shared::Demo as _;

use crate::app::{Hand, Visualizer, say};
use crate::chart_view::{ChartView, Paper};
use crate::files::{save_dataset, save_picture};
use crate::js;
use crate::model::{ColumnType, Dataset, SavedChart, ViewSpec, counted};
use crate::pages::Page;
use crate::share::unpack;

/// What a link's page holds.
pub struct Opened {
    chart: Option<Result<Shared, SharedString>>,
    paper: Paper,
    _reading: Task<()>,
}

struct Shared {
    name: String,
    spec: ViewSpec,
    dataset: Dataset,
}

impl Visualizer {
    /// Unpacks the chart of the link last opened, away from the window.
    pub fn read_link(&mut self, cx: &mut Context<Self>) -> Opened {
        let packed = self.link.take().unwrap_or_default();
        let read = cx.background_spawn(async move { unpack(&packed) });
        let reading = cx.spawn(async move |app, cx| {
            let read = read.await;
            app.update(cx, |app, cx| {
                let at = now(cx);
                let Page::Shared(opened) = &mut app.page else { return };
                let shared = read.map(|chart| Shared {
                    name: chart.name.clone(),
                    spec: chart.spec.clone(),
                    dataset: chart.dataset("shared", at),
                });
                opened.chart = Some(shared.map_err(SharedString::from));
                cx.notify();
            })
            .ok();
        });
        Opened {
            chart: None,
            paper: Paper::default(),
            _reading: reading,
        }
    }

    fn keep_shared(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Shared(opened) = &self.page else { return };
        let Some(Ok(shared)) = &opened.chart else { return };
        let (name, spec, dataset) = (shared.name.clone(), shared.spec.clone(), shared.dataset.clone());
        let updated_at = now(cx);
        let made = self.datasets.create(|id| Dataset {
            id,
            updated_at,
            ..dataset
        });
        let Some(dataset) = self.frame.follow(made, cx) else {
            return;
        };
        let made = self.charts.create(|id| SavedChart {
            id,
            name,
            dataset_id: dataset.id,
            spec,
            updated_at,
        });
        if let Some(chart) = self.frame.follow(made, cx) {
            say(format!("{} and its data kept here", chart.name), window, cx);
            self.go(&format!("charts/{}", chart.id));
        }
    }
}

type Line = crate::model::DataRow;

fn columns(dataset: &Dataset) -> Vec<Column<Line>> {
    let columns = dataset.columns.iter().enumerate().map(|(at, column)| {
        let text = move |row: &Line| row.cells.get(at).cloned().unwrap_or_default();
        let drawn = Column::new(column.id.clone(), column.name.clone(), move |row: &Line| {
            Cell::text(text(row))
        });
        if column.kind == ColumnType::Number {
            drawn
                .width(px(128.0))
                .end()
                .sort(move |row| js::number_of_text(&text(row)))
        } else {
            drawn.share(px(144.0), 1.0).sort(text)
        }
    });
    columns.collect()
}

pub fn draw(app: &Visualizer, opened: &Opened, hand: &Hand, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let shared = match &opened.chart {
        Some(Ok(shared)) => shared,
        unread => {
            let state = match unread {
                Some(Err(why)) => PageState::failed("shared", why.clone()),
                _ => PageState::loading("shared"),
            };
            return vec![
                PageHeader::new("header", "Shared chart").into_any_element(),
                state.into_any_element(),
            ];
        }
    };
    let (dataset, spec) = (&shared.dataset, &shared.spec);
    let rows = counted(dataset.rows.len(), "row");
    let drawing = app.drawing("shared", dataset, spec, &[]);
    let mut header = PageHeader::new("header", shared.name.clone()).description(format!(
        "Opened from a link, which carries the chart and the {rows} of {} it draws. Nothing here is saved until you \
         keep it.",
        dataset.name
    ));
    if spec.view.chart().is_some() {
        let (drawing, title, paper) = (drawing.clone(), shared.name.clone(), opened.paper.clone());
        header = header.action(
            Button::new("png", "PNG")
                .outline()
                .size(ControlSize::Sm)
                .icon(icons::DOWNLOAD)
                .on_click(move |_, window, cx| {
                    if let Some(picture) = drawing.picture(&title, paper.get(), window, cx) {
                        save_picture(&title, &picture, window, cx);
                    }
                }),
        );
    }
    let saved = dataset.clone();
    let header = header
        .action(
            Button::new("csv", "CSV")
                .outline()
                .size(ControlSize::Sm)
                .icon(icons::DOWNLOAD)
                .on_click(move |_, window, cx| save_dataset(&saved, window, cx)),
        )
        .action(
            Button::new("keep", "Keep a copy")
                .size(ControlSize::Sm)
                .icon(icons::SAVE)
                .on_click(hand.press(Visualizer::keep_shared)),
        );
    let phone = tokens(window, cx).phone;
    let chart = ChartView::new("chart", shared.name.clone(), dataset.name.clone(), drawing)
        .height(px(if phone { 320.0 } else { 384.0 }))
        .on_page(&opened.paper);
    let table = Table::new(
        "data",
        "Data",
        Rc::clone(&dataset.rows),
        |row: &Line| row.id.clone().into(),
        columns(dataset),
    )
    .unframed()
    .min_width(None)
    .fill();
    let mut data = Section::new("data", "Data").meta(rows).flush();
    if !dataset.description.is_empty() {
        data = data.description(dataset.description.clone());
    }
    let data = data.child(col().h(px(320.0)).child(table));
    vec![
        header.into_any_element(),
        chart.into_any_element(),
        data.into_any_element(),
    ]
}
