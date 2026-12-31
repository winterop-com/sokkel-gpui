//! Scorecards: rows against periods or measures, with the color of the step of each value.

use std::rc::Rc;

use gpui::{App, prelude::*, px};
use sokkel_gpui::col;
use sokkel_gpui_charts::{
    ChartStep, DashboardGrid, DashboardPanel, PanelSpan, ScoreColumn, ScoreFill, ScoreRow, ScoreTable, ThresholdLegend,
};

use crate::{Story, still};

type Rows = Rc<Vec<ScoreRow>>;

/// The success rate of each site in each month of the first half, in percent.
fn sites() -> Rows {
    let site = |name: &str, region: &str, rates: [Option<f64>; 6]| {
        ScoreRow::new(name.to_owned(), rates).group(region.to_owned())
    };
    let all = |rates: [f64; 6]| rates.map(Some);
    Rc::new(vec![
        site("Oslo", "Europe", all([98.4, 98.9, 97.2, 98.1, 99.0, 99.2])),
        site("Lisbon", "Europe", all([96.1, 95.4, 96.8, 97.3, 97.1, 98.0])),
        site("Vienna", "Europe", all([99.1, 99.3, 99.0, 98.7, 99.4, 99.5])),
        site("Toronto", "Americas", all([93.8, 92.1, 89.6, 91.4, 94.2, 95.7])),
        site(
            "Lima",
            "Americas",
            [None, Some(88.2), Some(90.5), Some(92.8), Some(93.1), Some(96.4)],
        ),
        site("Osaka", "Asia", all([97.8, 98.2, 98.6, 97.9, 98.8, 99.1])),
        site("Pune", "Asia", all([91.2, 93.6, 95.1, 94.4, 96.2, 97.4])),
    ])
}

/// Success, p90, failures and freshness of each job this week.
fn jobs() -> Rows {
    Rc::new(vec![
        ScoreRow::new("nightly-export", [97.2, 48.1, 14.0, 22.0]),
        ScoreRow::new("sync-inventory", [94.8, 12.4, 182.0, 6.0]),
        ScoreRow::new("rebuild-index", [81.4, 210.5, 41.0, 95.0]),
        ScoreRow::new("send-digest", [Some(99.4), Some(3.2), Some(12.0), None]),
        ScoreRow::new("import-orders", [97.4, 27.8, 96.0, 11.0]),
    ])
}

fn success() -> [ChartStep; 3] {
    [
        ChartStep::new(None).color("critical").label("Behind"),
        ChartStep::new(Some(90.0)).color("warning").label("Close"),
        ChartStep::new(Some(97.0)).color("good").label("On target"),
    ]
}

/// A scale on which more is worse.
fn at_most(close: f64, behind: f64) -> [ChartStep; 3] {
    [
        ChartStep::new(None).color("good").label("On target"),
        ChartStep::new(Some(close)).color("warning").label("Close"),
        ChartStep::new(Some(behind)).color("critical").label("Behind"),
    ]
}

fn periods(rows: &Rows) -> ScoreTable {
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"].map(ScoreColumn::new);
    ScoreTable::new("sites", "Success rate by site", months, rows.clone())
        .name_header("Site")
        .steps(success())
        .unit("%")
        .decimals(1)
}

fn measures(rows: &Rows) -> ScoreTable {
    let columns = [
        ScoreColumn::new("Success").unit("%").decimals(1).steps(success()),
        ScoreColumn::new("p90")
            .format(|value| format!("{value:.1}s"))
            .steps(at_most(30.0, 120.0)),
        ScoreColumn::new("Failures").steps(at_most(25.0, 100.0)),
        ScoreColumn::new("Freshness").unit(" min").steps(at_most(15.0, 60.0)),
    ];
    ScoreTable::new("jobs", "Jobs, this week", columns, rows.clone()).name_header("Job")
}

fn months(cx: &mut App) -> gpui::AnyView {
    let rows = sites();
    still(cx, move |_, _| {
        let legend = ThresholdLegend::new("scale", success()).unit("%").no_data();
        col().w_full().gap(px(12.0)).child(periods(&rows).trend()).child(legend)
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Scorecard", "Periods", (900.0, 530.0), |_, cx| months(cx)).act("folded", |s| s.click("Europe")),
        Story::new("Scorecard", "Measures", (900.0, 300.0), |_, cx| {
            let rows = jobs();
            still(cx, move |_, _| measures(&rows).fill(ScoreFill::Dot))
        }),
        Story::new("Scorecard", "Solid", (900.0, 580.0), |_, cx| {
            let rows = sites();
            still(cx, move |_, _| {
                let legend = ThresholdLegend::new("scale", success())
                    .unit("%")
                    .bar()
                    .title("Success rate");
                col()
                    .w_full()
                    .gap(px(12.0))
                    .child(periods(&rows).fill(ScoreFill::Solid))
                    .child(gpui::div().w(px(448.0)).child(legend))
            })
        }),
        Story::new("Scorecard", "In a panel", (1100.0, 330.0), |_, cx| {
            let rows = jobs();
            still(cx, move |_, _| {
                let panel = DashboardPanel::new("jobs", "Jobs")
                    .subtitle("this week")
                    .flush()
                    .child(measures(&rows).unframed());
                DashboardGrid::new("board").panel(PanelSpan::Half, panel)
            })
        })
        .light_only(),
        Story::new("Scorecard", "Phone", (390.0, 560.0), |_, cx| months(cx))
            .light_only()
            .phone(),
    ]
}
