use gpui::{AnyView, App, Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Cell, Chip, Column, Columns, ControlField, Fielded as _, MetaLine, Section, Segment, Segmented, Sort, Table,
    TableLayout, col,
};

use crate::{Story, page, shelf, still};

fn parts(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let chip = Chip::status("state", "failed", cx).no_dot();
    let facts = MetaLine::new()
        .item(chip)
        .item("at fetch")
        .item("19s")
        .item_if(None::<&str>)
        .item("by schedule");
    let words = || {
        MetaLine::new()
            .item("Daily at 02:00 UTC")
            .item("Owned by ada")
            .item("5 runs")
    };
    let project = |id: &'static str| {
        Segmented::new(
            id,
            "Project",
            ["harbor", "juniper", "larkspur"].map(|name| Segment::new(name, name)),
        )
        .value(SharedString::from("juniper"))
        .fill()
    };
    let columns = Columns::new(2)
        .from(px(400.0))
        .align_start()
        .child(
            Section::new("one", "nightly-export")
                .mono()
                .child(ControlField::new("project", "Project", project("projects")).hint("where its runs are kept")),
        )
        .child(Section::new("two", "Refused").child(
            ControlField::new("refused", "Project", project("refusing")).error(Some("The project is archived.")),
        ));
    page()
        .child(shelf("Meta line", window, cx).child(facts))
        .child(shelf("Words", window, cx).child(col().gap(px(8.0)).child(words()).child(words().sm())))
        .child(columns)
}

struct Kept {
    layout: TableLayout,
}

struct Job(&'static str, &'static str, f64);

impl Render for Kept {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let jobs = vec![
            Job("nightly-export", "harbor", 263.0),
            Job("sync-inventory", "larkspur", 19.0),
            Job("rebuild-index", "harbor", 912.0),
        ];
        let kept = [("all", "As it comes"), ("slow", "Slowest first")].map(|(value, label)| Segment::new(value, label));
        let slow = TableLayout {
            sort: Some(Sort {
                column: "took".into(),
                ascending: false,
            }),
            hidden: vec!["project".into()],
            ..TableLayout::default()
        };
        let now = match &self.layout {
            layout if *layout == TableLayout::default() => Some("all"),
            layout if *layout == slow => Some("slow"),
            _ => None,
        };
        let pick = Segmented::new("kept", "Kept layout", kept)
            .value(now.map(SharedString::from))
            .on_change(cx.listener(move |kept, value: &SharedString, _, cx| {
                kept.layout = if value == "slow" {
                    slow.clone()
                } else {
                    TableLayout::default()
                };
                cx.notify();
            }));
        let columns = vec![
            Column::new("job", "Job", |job: &Job| Cell::code(job.0))
                .share(px(160.0), 1.0)
                .sort(|job| job.0),
            Column::new("project", "Project", |job: &Job| Cell::text(job.1)).width(px(128.0)),
            Column::new("took", "Took", |job: &Job| Cell::text(format!("{} s", job.2)))
                .width(px(112.0))
                .end()
                .sort(|job| job.2),
        ];
        page().child(pick).child(
            Table::new("jobs", "Jobs", jobs, |job: &Job| job.0.into(), columns)
                .fill()
                .min_width(px(480.0))
                .row_words(|count| format!("{count} jobs"))
                .layout(self.layout.clone())
                .on_layout(cx.listener(|kept, layout: &TableLayout, _, cx| {
                    kept.layout = layout.clone();
                    cx.notify();
                })),
        )
    }
}

fn kept(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Kept {
        layout: TableLayout::default(),
    })
    .into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Page parts", "Facts and columns", (760.0, 320.0), |_, cx| {
            still(cx, parts)
        }),
        Story::new("Table layout", "Kept", (640.0, 360.0), kept)
            .act("chosen", |s| s.click("Slowest first"))
            .act("told", |s| {
                s.click("Slowest first");
                s.click("Job");
            }),
    ]
}
