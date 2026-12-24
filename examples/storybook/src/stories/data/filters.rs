use std::rc::Rc;

use gpui::{prelude::*, px};
use sokkel_gpui::{
    Chip, ChosenOrder, Day, Filter, FilterBar, FilterChip, FilterField, FilterOperator, FilterType, FilterValue,
    SelectOption, icons, row, status_look, tokens,
};

use crate::{Story, still};

struct Run {
    job: &'static str,
    state: &'static str,
    owner: &'static str,
    rows: f64,
    day: Day,
}

fn fields(cx: &gpui::App, window: &gpui::Window) -> Rc<Vec<FilterField<Run>>> {
    let t = tokens(window, cx);
    let states = [
        ("queued", "Queued", "muted-foreground"),
        ("running", "Running", "primary"),
        ("succeeded", "Succeeded", "good"),
        ("warned", "Warned", "warning"),
        ("failed", "Failed", "critical"),
    ];
    Rc::new(vec![
        FilterField::new("job", "Job", FilterType::Text, |run: &Run| {
            FilterValue::Text(run.job.into())
        })
        .icon(icons::BRIEFCASE),
        FilterField::new("state", "State", FilterType::Set, |run: &Run| {
            FilterValue::Text(run.state.into())
        })
        .icon(icons::CIRCLE_DOT)
        .options(states.map(|(value, label, color)| SelectOption::new(value, label).dot(t.color(color)))),
        FilterField::new("owner", "Owner", FilterType::Set, |run: &Run| {
            FilterValue::Text(run.owner.into())
        })
        .icon(icons::USER)
        .options(["ada", "grace", "linus", "margaret"]),
        FilterField::new("rows", "Rows", FilterType::Number, |run: &Run| {
            FilterValue::Number(run.rows)
        })
        .icon(icons::HASH)
        .unit("rows"),
        FilterField::new("started", "Started", FilterType::Date, |run: &Run| {
            FilterValue::Day(run.day)
        })
        .icon(icons::CALENDAR),
    ])
}

fn bar(cx: &gpui::App, window: &gpui::Window, filters: Vec<Filter>) -> FilterBar<Run> {
    FilterBar::new("filters", fields(cx, window))
        .default_filters(filters)
        .today(Day::from_ymd(2026, 12, 3))
}

fn set() -> Vec<Filter> {
    vec![
        Filter::new("state", FilterOperator::OneOf, ["running", "warned", "failed"]),
        Filter::new("rows", FilterOperator::Between, ["1200", "90000"]),
        Filter::new("started", FilterOperator::Between, ["2026-11-02", ""]),
    ]
}

const JOBS: [&str; 10] = [
    "nightly-export",
    "sync-inventory",
    "send-invoices",
    "rebuild-index",
    "import-orders",
    "check-backups",
    "rotate-keys",
    "refresh-prices",
    "close-month",
    "archive-logs",
];

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("FilterChip", "States", (640.0, 330.0), |_, cx| {
            still(cx, |_, cx| {
                row()
                    .items_start()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        FilterChip::new("owner", "Owner")
                            .icon(icons::USER)
                            .options(["ada", "grace", "linus", "margaret"]),
                    )
                    .child(
                        FilterChip::new("state", "State")
                            .options(["queued", "running", "failed"].map(|state| {
                                let look = status_look(state, cx);
                                SelectOption::from(state).row(move || Chip::look(state, look.clone()).no_dot())
                            }))
                            .default_selected(["failed"]),
                    )
                    .child(
                        FilterChip::new("project", "Project")
                            .multiple()
                            .order(ChosenOrder::Picked)
                            .options(["harbor", "juniper", "larkspur"])
                            .default_selected(["larkspur", "harbor", "juniper"]),
                    )
                    .child(
                        FilterChip::new("job", "Job")
                            .operator(Some("is".into()))
                            .value(Some("rebuild-search-index-of-every-project".into()))
                            .on_clear(|_, _| {}),
                    )
                    .child(
                        FilterChip::new("jobs", "Jobs")
                            .multiple()
                            .options(JOBS)
                            .default_selected(["rotate-keys"]),
                    )
            })
        })
        .act("menu", |s| s.click("Owner"))
        .act("drawn", |s| s.click("State failed"))
        .act("several", |s| {
            s.click("Project larkspur +2");
            s.keys("down enter");
        })
        .act("search", |s| {
            s.click("Jobs rotate-keys");
        })
        .act("found", |s| {
            s.click("Jobs rotate-keys");
            s.type_text("ex");
            s.keys("enter");
        })
        .act("focus", |s| s.keys("tab tab"))
        .act("remove", |s| s.keys("tab tab tab")),
        Story::new("FilterBar", "Set", (760.0, 380.0), |_, cx| {
            still(cx, |window, cx| bar(cx, window, set()))
        })
        .act("values", |s| s.click("State is any of Running +2"))
        .act("range", |s| s.click("Rows 1,200 \u{2013} 90,000 rows"))
        .act("dates", |s| s.click("Started from Nov 2"))
        .act("removed", |s| s.keys("tab tab enter")),
        Story::new("FilterBar", "Empty", (520.0, 330.0), |_, cx| {
            still(cx, |window, cx| bar(cx, window, Vec::new()))
        })
        .act("fields", |s| s.click("Filter"))
        .act("added", |s| {
            s.keys("tab enter");
            s.type_text("ow");
            s.keys("enter");
        })
        .act("typed", |s| {
            s.keys("tab enter enter");
            s.type_text("export");
        })
        .act("dropped", |s| s.keys("tab enter enter escape")),
    ]
}
