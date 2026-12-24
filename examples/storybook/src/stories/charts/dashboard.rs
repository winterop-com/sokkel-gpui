//! The dashboard around its panels: rows, variables, the reader's own arrangement, and the question
//! a change to a repeating event asks.

use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, SelectOption, SeriesAction, SeriesScope, SeriesScopeDialog, TextExt, TextRole,
    TimeRangePicker, col, icons, row, tokens,
};
use sokkel_gpui_charts::{
    DashboardArrange, DashboardEdit, DashboardEditActions, DashboardGrid, DashboardItem, DashboardPanel, DashboardRow,
    DashboardWidget, PanelSeries, PanelSpan, StatPanel, TimeSeriesPanel, Variable, VariablesBar,
};

use super::at;
use super::panels::Busiest;
use crate::{Story, page, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Dashboard grid", "Widths", (1040.0, 290.0), |_, cx| {
            still(cx, |_, _| widths())
        }),
        Story::new("Dashboard grid", "Tablet", (760.0, 560.0), |_, cx| {
            still(cx, |_, _| widths())
        })
        .light_only(),
        Story::new("Dashboard row", "Rows", (1040.0, 430.0), |_, cx| {
            still(cx, |_, _| rows())
        })
        .act("hover", |s| s.hover("Overview"))
        .act("collapsed", |s| s.keys("tab space")),
        Story::new("Variables bar", "Bar", (900.0, 190.0), |_, cx| {
            cx.new(|_| Bar::default()).into()
        })
        .act("open", |s| s.click("project"))
        .act("focus", |s| s.keys("tab"))
        .act("chosen", |s| s.keys("tab down up enter")),
        Story::new("Variables bar", "Phone", (390.0, 150.0), |_, cx| {
            cx.new(|_| Bar::default()).into()
        })
        .phone(),
        Story::new("Dashboard arrange", "Arranged", (1040.0, 740.0), arranged)
            .act("dragged", |s| {
                let from = s.find("Move Runs today").center();
                let to = s.find("Move Queued").center();
                s.drag_and_hold(from, at(to.x.as_f32() - 180.0, to.y.as_f32() + 20.0));
            })
            .act("dropped", |s| {
                let from = s.find("Move Runs today").center();
                let to = s.find("Move Latency").center();
                s.drag(from, at(40.0, to.y.as_f32() + 40.0));
            })
            .act("widget dragged", |s| {
                let from = s.find("Add Note").center();
                let to = s.find("Move Queued").center();
                s.drag_and_hold(from, at(to.x.as_f32() - 60.0, to.y.as_f32() + 125.0));
            })
            .act("size", |s| s.click("Size of Latency"))
            .act("sized", |s| {
                s.click("Size of Latency");
                s.click("Full width");
            })
            .act("moved", |s| s.keys("tab tab tab tab tab tab tab tab right"))
            .act("picked up", |s| {
                s.keys("tab tab tab tab tab tab tab tab space right right right")
            })
            .act("widget placed", |s| s.keys("tab tab tab tab space left left enter"))
            .act("removed", |s| {
                s.click("Remove Latency");
                s.click("Done");
            }),
        Story::new("Dashboard arrange", "Phone", (390.0, 900.0), arranged).phone(),
        Story::new("Series scope dialog", "Change", (520.0, 420.0), |_, cx| {
            asking(SeriesAction::Change, cx)
        })
        .act("following", |s| s.keys("down")),
        Story::new("Series scope dialog", "Delete", (520.0, 420.0), |_, cx| {
            asking(SeriesAction::Delete, cx)
        }),
        Story::new("Series scope dialog", "Phone", (390.0, 520.0), |_, cx| {
            asking(SeriesAction::Change, cx)
        })
        .phone(),
    ]
}

fn stat(id: &'static str, title: &'static str, value: f64) -> StatPanel {
    StatPanel::new(id, title, value)
}

fn widths() -> impl IntoElement {
    [
        ("sixth", PanelSpan::Sixth),
        ("sixth-2", PanelSpan::Sixth),
        ("sixth-3", PanelSpan::Sixth),
        ("quarter", PanelSpan::Quarter),
        ("quarter-2", PanelSpan::Quarter),
        ("two-thirds", PanelSpan::TwoThirds),
        ("third", PanelSpan::Third),
    ]
    .into_iter()
    .fold(DashboardGrid::new("widths"), |grid, (id, span)| {
        grid.panel(span, stat(id, span.name(), f64::from(id.len() as u32)))
    })
}

fn rows() -> impl IntoElement {
    let trend = [12.0, 18.0, 15.0, 24.0, 21.0, 30.0];
    col()
        .w_full()
        .gap(px(8.0))
        .child(
            DashboardRow::new("overview", "Overview")
                .panel(
                    PanelSpan::Third,
                    stat("rate", "Success rate", 99.3).unit("%").sparkline(trend),
                )
                .panel(
                    PanelSpan::Third,
                    stat("runs", "Runs", 3526.0).color("chart-1").sparkline(trend),
                )
                .panel(PanelSpan::Third, stat("failed", "Failed now", 0.0)),
        )
        .child(
            DashboardRow::new("workers", "Workers")
                .default_open(false)
                .panel(PanelSpan::Half, stat("busy", "Busy", 4.0))
                .panel(PanelSpan::Half, stat("idle", "Idle", 2.0)),
        )
        .child(
            DashboardRow::new("latency", "Latency")
                .dense(false)
                .action(
                    Button::new("add", "Add panel")
                        .ghost()
                        .size(ControlSize::Xs)
                        .icon(icons::PLUS),
                )
                .panel(PanelSpan::Half, stat("p95", "api latency p95", 271.0).unit("ms"))
                .panel(PanelSpan::Half, stat("p50", "api latency p50", 74.0).unit("ms")),
        )
        .child(
            div().w(px(260.0)).child(
                DashboardRow::new("queues", "Nightly export and what it feeds")
                    .open(false)
                    .count(1200),
            ),
        )
}

/// A bar over nothing, its variables turned in place.
struct Bar {
    project: SharedString,
    live: bool,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            project: "larkspur".into(),
            live: true,
        }
    }
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picks = cx.entity();
        let turns = cx.entity();
        let jobs = [
            SelectOption::new("all", "All"),
            "nightly-export".into(),
            "send-digest".into(),
        ];
        page().child(
            VariablesBar::new(
                "variables",
                [
                    Variable::select(
                        "project",
                        "project",
                        ["harbor", "juniper", "larkspur"],
                        self.project.clone(),
                        move |project, _, cx| {
                            picks.update(cx, |bar, cx| {
                                bar.project = project.clone();
                                cx.notify();
                            });
                        },
                    ),
                    Variable::select("job", "job", jobs, "all", |_, _, _| {}),
                    Variable::toggle("live", "live", self.live, move |live, _, cx| {
                        turns.update(cx, |bar, cx| {
                            bar.live = *live;
                            cx.notify();
                        });
                    }),
                ],
            )
            .end(TimeRangePicker::new("range"))
            .end(
                Button::new("refresh", "Refresh")
                    .outline()
                    .size(ControlSize::Sm)
                    .icon(icons::REFRESH_CW),
            ),
        )
    }
}

fn arranged(_: &mut Window, cx: &mut App) -> AnyView {
    let kept: Vec<DashboardItem> = [
        ("latency", PanelSpan::Half),
        ("busiest", PanelSpan::Half),
        ("runs", PanelSpan::Third),
        ("failed", PanelSpan::Third),
        ("queued", PanelSpan::Third),
    ]
    .map(|(id, span)| DashboardItem::new(id, span))
    .to_vec();
    let mut edit = DashboardEdit::default();
    edit.edit(&kept);
    cx.new(|_| Arranged { kept, edit }).into()
}

/// A dashboard in its edit mode.
struct Arranged {
    kept: Vec<DashboardItem>,
    edit: DashboardEdit,
}

fn title(item: &DashboardItem) -> SharedString {
    match item.id.as_ref() {
        "latency" => "Latency",
        "busiest" => "Busiest jobs",
        "runs" => "Runs today",
        "failed" => "Failed",
        "queued" => "Queued",
        _ => "Note",
    }
    .into()
}

fn draw(item: &DashboardItem, _: &mut Window, _: &mut App) -> gpui::AnyElement {
    let (id, title) = (item.id.clone(), title(item));
    match item.id.as_ref() {
        "latency" => TimeSeriesPanel::new(
            id,
            title,
            (0..6).map(|minute| format!("08:{minute}0")),
            [
                PanelSeries::new("p95", [184.0, 171.0, 190.0, 176.0, 188.0, 172.0]),
                PanelSeries::new("p50", [78.0, 74.0, 79.0, 73.0, 77.0, 75.0]),
            ],
        )
        .subtitle("in milliseconds")
        .unit("ms")
        .into_any_element(),
        "busiest" => DashboardPanel::new(id, title).child(Busiest).into_any_element(),
        "runs" => StatPanel::new(id, title, 148.0).into_any_element(),
        "failed" => StatPanel::new(id, title, 3.0).into_any_element(),
        "queued" => StatPanel::new(id, title, 12.0).into_any_element(),
        _ => DashboardPanel::new(id, title)
            .child("The export moves to 02:00 from Monday.")
            .into_any_element(),
    }
}

impl Render for Arranged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let widgets = [
            DashboardWidget::new("note", "Note").icon(icons::STICKY_NOTE),
            DashboardWidget::new("runs", "Runs today").icon(icons::ACTIVITY),
        ];
        let edit = cx.listener(|this, edit: &DashboardEdit, _, cx| {
            this.edit = edit.clone();
            cx.notify();
        });
        let save = cx.listener(|this, layout: &[DashboardItem], _, _| this.kept = layout.to_vec());
        let change = cx.listener(|this, layout: &[DashboardItem], _, cx| {
            this.edit.change(layout);
            cx.notify();
        });
        let adds = cx.entity();
        page()
            .child(
                row().w_full().justify_end().child(
                    DashboardEditActions::new("edit", &self.edit, &self.kept)
                        .default_layout(&self.kept)
                        .on_change(edit)
                        .on_save(save),
                ),
            )
            .child(
                DashboardArrange::new("dashboard", self.edit.layout(&self.kept), title, draw)
                    .arranging(self.edit.editing())
                    .palette(widgets, move |widget, index, _, cx| {
                        adds.update(cx, |this, cx| {
                            let mut layout = this.edit.layout(&this.kept).to_vec();
                            let id = format!("{}-{}", widget.id, layout.len());
                            layout.insert(index, DashboardItem::new(id, widget.span));
                            this.edit.change(&layout);
                            cx.notify();
                        });
                    })
                    .on_configure(|_, _, _| {})
                    .configurable(|item| item.id == "latency")
                    .on_change(change),
            )
    }
}

fn asking(action: SeriesAction, cx: &mut App) -> AnyView {
    still(cx, move |window, cx| {
        let t = tokens(window, cx);
        div()
            .size_full()
            .text_role(&t, TextRole::Body)
            .child("Planning, every Monday at 09:00")
            .child(
                SeriesScopeDialog::new("scope", action, "Planning")
                    .default_scope(SeriesScope::This)
                    .on_select(|_, _, _| {})
                    .on_close(|_, _, _| {}),
            )
    })
}
