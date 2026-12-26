use std::rc::Rc;

use gpui::{AnyView, App, Context, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, CellEditor, CellSave, Chip, Column, ControlSize, Day, ItemCard, PageState, ReadOutcome, RowAction,
    RowTone, Sort, SortValue, StackLabel, StackPlace, Table, TableGroup, TableView, TextExt, TextRole, Tokens,
    WeekStart, col, icons, row, tokens,
};
use sokkel_gpui_testkit::Stage;

use crate::{Story, page, still};

/// One run of a job.
struct Run {
    id: SharedString,
    job: &'static str,
    status: &'static str,
    project: &'static str,
    by: &'static str,
    seconds: Option<f64>,
    rows: usize,
}

const JOBS: [(&str, &str); 5] = [
    ("nightly-export", "harbor"),
    ("sync-inventory", "juniper"),
    ("weekly-report", "harbor"),
    ("rebuild-index", "larkspur"),
    ("archive-photos", "juniper"),
];

fn runs(count: usize) -> Rc<Vec<Run>> {
    let states = [
        "succeeded",
        "running",
        "succeeded",
        "failed",
        "succeeded",
        "queued",
        "succeeded",
    ];
    let run = |nth: usize| {
        let (job, project) = JOBS[nth % 5];
        let status = states[nth % 7];
        Run {
            id: format!("run-{}", 2418 - nth).into(),
            job,
            status,
            project,
            by: ["ada", "grace", "linus", "margaret"][nth * 7 % 4],
            seconds: (status != "queued").then_some((nth * 37 % 90) as f64 + 4.2),
            rows: nth * 7919 % 24_000,
        }
    };
    Rc::new((0..count).map(run).collect())
}

fn seconds(run: &Run) -> Cell {
    run.seconds.map_or(Cell::missing(), |s| format!("{s:.1} s").into())
}

fn status() -> Column<Run> {
    Column::drawn("status", "Status", |run: &Run, _, cx| {
        Cell::element(Chip::status("status", run.status, cx))
    })
    .sort(|run| run.status)
    .width(px(130.0))
    .stack(StackPlace::End)
}

fn thousands(count: usize) -> String {
    match count {
        0..1000 => count.to_string(),
        _ => format!("{},{:03}", count / 1000, count % 1000),
    }
}

fn columns() -> Vec<Column<Run>> {
    vec![
        Column::new("job", "Job", |run: &Run| Cell::text(run.job).strong())
            .sort(|run| run.job)
            .share(px(190.0), 2.0)
            .always(),
        Column::new("id", "Run", |run: &Run| Cell::code(run.id.clone()).muted()).width(px(110.0)),
        status(),
        Column::new("project", "Project", |run: &Run| run.project).sort(|run| run.project),
        Column::new("by", "Started by", |run: &Run| run.by),
        Column::new("time", "Duration", seconds)
            .sort(|run| run.seconds)
            .width(px(110.0))
            .end(),
        Column::new("rows", "Rows", |run: &Run| thousands(run.rows))
            .sort(|run| run.rows)
            .width(px(100.0))
            .end(),
    ]
}

fn actions(run: &Run) -> Vec<RowAction> {
    let queued = (run.status == "queued").then(|| "It has not run yet".into());
    vec![
        RowAction::new("Run again", |_, _| {})
            .icon(icons::ROTATE_CCW)
            .inline()
            .reason(queued),
        RowAction::new("Copy the id", |_, _| {}).icon(icons::COPY),
        RowAction::new("Delete", |_, _| {})
            .icon(icons::TRASH_2)
            .destructive()
            .apart(),
    ]
}

fn table(count: usize) -> Table<Run> {
    Table::new("runs", "Runs", runs(count), |run| run.id.clone(), columns()).named(|run| run.id.clone())
}

struct Order(Vec<&'static str>);

impl Render for Order {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let rows: Rc<Vec<&'static str>> = Rc::new(self.0.clone());
        let column = |id: &'static str, header: &'static str| Column::new(id, header, |job: &&'static str| *job);
        page().child(
            Table::new(
                "order",
                "Jobs in order",
                rows,
                |job| (*job).into(),
                [
                    column("job", "Job"),
                    Column::new("when", "Runs", |_| "after the one over it"),
                ],
            )
            .on_move(move |moved, _, cx| {
                let _ = view.update(cx, |order, cx| {
                    let job = order.0.remove(moved.from);
                    order.0.insert(moved.to, job);
                    cx.notify();
                });
            }),
        )
    }
}

fn order_story(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Order(JOBS.map(|(job, _)| job).to_vec())).into()
}

/// A tally of parcels by dock, typed into the table.
struct Tally {
    docks: Vec<(&'static str, &'static str, [SharedString; 3])>,
}

impl Render for Tally {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        type Dock = (usize, &'static str, &'static str, [SharedString; 3]);
        let docks: Vec<Dock> = self
            .docks
            .iter()
            .enumerate()
            .map(|(at, dock)| (at, dock.0, dock.1, dock.2.clone()))
            .collect();
        let day = |at: usize, header: &'static str, band: &'static str| {
            let view = cx.weak_entity();
            Column::new(header, header, move |dock: &Dock| Cell::text(dock.3[at].clone()))
                .band(band)
                .end()
                .aggregate(move |docks| {
                    let total: f64 = docks.iter().filter_map(|dock| dock.3[at].parse::<f64>().ok()).sum();
                    total.to_string()
                })
                .edit(CellEditor::Number, move |dock| dock.3[at].clone())
                .on_save(move |cell, _, cx| {
                    let _ = view.update(cx, |tally, cx| {
                        if let Some(dock) = tally.docks.iter_mut().find(|dock| cell.row == dock.0) {
                            dock.2[at] = cell.value.clone();
                        }
                        cx.notify();
                    });
                })
                .check(|_, value| value.starts_with('-').then(|| "A count is not negative".into()))
                .save_state(move |dock| match (dock.0, at) {
                    (1, 1) => CellSave::Saving(dock.3[at].clone()),
                    (3, 0) => CellSave::Refused("The harbor office closed this day".into()),
                    _ => CellSave::Saved,
                })
        };
        let columns = vec![
            Column::new("dock", "Dock", |dock: &Dock| dock.1).share(px(140.0), 1.5),
            day(0, "Mon", "Arrived"),
            day(1, "Tue", "Arrived"),
            day(2, "Wed", "Sent"),
        ];
        page().child(
            Table::new("tally", "Parcels", docks, |dock| dock.1.into(), columns)
                .group_by(|dock| dock.2)
                .min_width(None)
                .bar(false),
        )
    }
}

fn tally_story(_: &mut Window, cx: &mut App) -> AnyView {
    let dock = |name, side, counts: [&'static str; 3]| (name, side, counts.map(SharedString::from));
    let docks = vec![
        dock("Quay 1", "North shore", ["12", "9", "14"]),
        dock("Quay 2", "North shore", ["4", "17", "3"]),
        dock("Mill gate", "South shore", ["21", "8", "19"]),
        dock("Shed door", "South shore", ["2", "0", "6"]),
    ];
    cx.new(|_| Tally { docks }).into()
}

/// Jobs whose every fact is edited where it stands, each kind of editor once.
struct Plan {
    jobs: Vec<[SharedString; 5]>,
}

impl Render for Plan {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owners = ["ada", "grace", "linus", "margaret"].map(|name| (name.into(), name.into()));
        let column = |at: usize, header: &'static str, editor: CellEditor| {
            let view = cx.weak_entity();
            Column::new(header, header, move |job: &[SharedString; 5]| {
                Cell::text(job[at].clone())
            })
            .edit(editor, move |job| job[at].clone())
            .on_save(move |cell, _, cx| {
                let _ = view.update(cx, |plan, cx| {
                    if let Some(job) = plan.jobs.iter_mut().find(|job| job[0] == cell.row) {
                        job[at] = cell.value.clone();
                    }
                    cx.notify();
                });
            })
        };
        let columns = vec![
            column(0, "Job", CellEditor::Text).share(px(140.0), 1.2),
            column(1, "Starts", CellEditor::Date(WeekStart::Monday)),
            column(2, "At", CellEditor::Time),
            column(3, "Owner", CellEditor::Choice(owners.to_vec())),
            column(4, "Note", CellEditor::Multiline).share(px(160.0), 2.0),
        ];
        page().child(
            Table::new("plan", "Jobs", self.jobs.clone(), |job| job[0].clone(), columns)
                .bar(false)
                .today(Day::from_ymd(2026, 12, 3)),
        )
    }
}

fn plan_story(_: &mut Window, cx: &mut App) -> AnyView {
    let jobs = [
        [
            "nightly-export",
            "2026-12-04",
            "02:00",
            "ada",
            "Waits for the harbor archive",
        ],
        ["sync-inventory", "2026-12-07", "06:30", "grace", ""],
        [
            "rebuild-index",
            "2026-12-09",
            "22:00",
            "linus",
            "Off while larkspur moves",
        ],
        ["send-digest", "2027-01-04", "08:15", "margaret", ""],
        ["trim-logs", "2027-01-11", "23:45", "ada", "Keeps ninety days"],
    ];
    let jobs = jobs.map(|job| job.map(SharedString::from)).to_vec();
    cx.new(|_| Plan { jobs }).into()
}

/// A place and the one it lies in.
struct Place(&'static str, Option<&'static str>, usize);

fn places() -> Vec<Place> {
    vec![
        Place("North shore", None, 24),
        Place("Harbor", Some("North shore"), 12),
        Place("Harbor quay", Some("Harbor"), 7),
        Place("Juniper", Some("North shore"), 8),
        Place("South shore", None, 9),
        Place("West shore", None, 0),
    ]
}

fn tree() -> Table<Place> {
    let columns = [
        Column::new("name", "Place", |place: &Place| place.0).share(px(180.0), 2.0),
        Column::new("jobs", "Jobs", |place: &Place| match place.2 {
            0 => Cell::missing(),
            jobs => jobs.to_string().into(),
        })
        .sort(|place| {
            if place.2 == 0 {
                SortValue::Missing
            } else {
                place.2.into()
            }
        })
        .end(),
    ];
    Table::new("places", "Places", places(), |place| place.0.into(), columns)
        .list()
        .parent(|place| place.1.map(Into::into))
        .lazy(|place| place.0 == "West shore")
        .default_open(["North shore", "Harbor"])
        .stack_below(px(300.0))
        .selectable()
}

/// A few columns, for half a page.
fn short(id: &'static str, count: usize) -> Table<Run> {
    let columns = [
        Column::new("job", "Job", |run: &Run| run.job).share(px(150.0), 2.0),
        status(),
        Column::new("time", "Duration", seconds)
            .sort(|run| run.seconds)
            .width(px(100.0))
            .end()
            .aggregate(|runs| format!("{:.1} s", runs.iter().filter_map(|run| run.seconds).sum::<f64>())),
    ];
    Table::new(id, "Runs", runs(count), |run| run.id.clone(), columns)
        .min_width(None)
        .stack_below(px(300.0))
}

fn grouped(t: &Tokens) -> Table<Run> {
    let project = |key: &'static str, label: &'static str, color: &str| TableGroup::new(key, label).dot(t.color(color));
    short("grouped", 9)
        .list()
        .groups([
            project("larkspur", "Larkspur", "chart-3"),
            project("harbor", "Harbor", "chart-1"),
            project("juniper", "Juniper", "chart-2"),
        ])
        .group_by(|run| run.project)
        .detail(|run, _, _| div().child(format!("Started by {} and wrote {} rows.", run.by, thousands(run.rows))))
        .default_open(["run-2416"])
}

fn narrow(id: &'static str, count: usize) -> Table<Run> {
    let columns = vec![
        Column::new("job", "Job", |run: &Run| run.job),
        status(),
        Column::new("id", "Run", |run: &Run| Cell::code(run.id.clone())).stack(StackPlace::Secondary),
        Column::new("project", "Project", |run: &Run| run.project),
        Column::new("time", "Duration", seconds).sort(|run| run.seconds),
        Column::new("rows", "Rows", |run: &Run| thousands(run.rows))
            .stack(StackPlace::Secondary)
            .stack_label(StackLabel::Word("rows".into())),
    ];
    Table::new(id, "Runs", runs(count), |run| run.id.clone(), columns)
}

/// Rows stacked where each piece is of its own kind: covers, names over codes, whole facts said.
fn stacked(id: &'static str, count: usize) -> Table<Run> {
    let cover = |run: &Run, window: &mut Window, cx: &mut App| {
        let color = ["chart-1", "chart-2", "chart-3"][run.rows % 3];
        let t = tokens(window, cx);
        div().size(px(40.0)).rounded(px(6.0)).bg(t.color_at(color, 0.35))
    };
    let columns = vec![
        Column::drawn("cover", "Cover", move |run: &Run, window, cx| {
            Cell::element(cover(run, window, cx))
        })
        .width(px(60.0))
        .stack(StackPlace::Lead),
        Column::drawn("job", "Job", |run: &Run, window, cx| {
            let t = tokens(window, cx);
            let code = div()
                .code_role(&t, TextRole::Help)
                .text_color(t.color("muted-foreground"));
            Cell::element(col().child(run.job).child(code.child(run.id.clone())))
        })
        .free_title(),
        status(),
        Column::new("note", "Note", |run: &Run| {
            format!(
                "{} keeps the export for ninety days, then hands it to the {} archive",
                run.by, run.project
            )
        })
        .stack(StackPlace::Primary),
        Column::new("project", "Project", |run: &Run| run.project),
        Column::new("time", "Duration", seconds).stack(StackPlace::Secondary),
        Column::new("rows", "Rows", |run: &Run| thousands(run.rows))
            .stack(StackPlace::Secondary)
            .stack_says(|run| match run.rows {
                0 => Some("No rows".into()),
                rows => Some(format!("{} rows", thousands(rows))),
            }),
    ];
    Table::new(id, "Runs", runs(count), |run| run.id.clone(), columns).actions(actions)
}

fn slide(stage: &mut Stage, over: &str, x: f32, y: f32) {
    let at = stage.find(over).center();
    stage.scroll(at, point(px(x), px(y)), Default::default());
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Table", "Runs", (1120.0, 460.0), |_, cx| {
            still(cx, |_, _| {
                div().h(px(412.0)).child(
                    table(400)
                        .selectable()
                        .bulk(|_, _, _| Button::new("stop", "Stop").outline().size(ControlSize::Sm))
                        .search_by(|run| format!("{} {} {}", run.job, run.id, run.project))
                        .default_sort(Sort::down("time"))
                        .paging([50, 100])
                        .tone(|run| (run.status == "failed").then_some(RowTone::Critical))
                        .actions(actions)
                        .on_open(|_, _, _| {}),
                )
            })
        })
        .act("hover", |s| s.hover("run-2311"))
        .act("keys", |s| s.keys("tab tab tab down down"))
        .act("heads", |s| s.keys("tab tab tab up left"))
        .act("selected", |s| {
            s.click_with("run-2311", gpui::Modifiers::command());
            s.click_with("run-2131", gpui::Modifiers::shift());
        })
        .act("menu", |s| s.click_right("run-2311"))
        .act("menu_by_key", |s| s.keys("tab tab tab down shift-f10"))
        .act("columns", |s| s.click("Columns"))
        .act("found", |s| {
            s.click("Search");
            s.type_text("harbor week");
        })
        .act("scrolled", |s| slide(s, "run-2311", 0.0, -900.0)),
        Story::new("Table", "Wide", (560.0, 300.0), |_, cx| {
            still(cx, |_, _| {
                table(5).selectable().stack_below(None).actions(actions).bar(false)
            })
        })
        .light_only()
        .act("scrolled", |s| slide(s, "run-2417", -200.0, 0.0)),
        Story::new("Table", "Icons", (420.0, 290.0), |_, cx| {
            still(cx, |_, _| {
                let title = |run: &Run| {
                    let kind = if run.project == "harbor" {
                        icons::FILE_TEXT
                    } else {
                        icons::FOLDER
                    };
                    Cell::text(format!("{} in {}", run.job, run.project))
                        .icon(kind)
                        .strong()
                };
                Table::new(
                    "titles",
                    "Titles",
                    runs(5),
                    |run| run.id.clone(),
                    [
                        Column::new("title", "Title", title).share(px(120.0), 1.0),
                        Column::new("by", "By", |run: &Run| run.by).width(px(100.0)),
                        Column::new("time", "Duration", seconds).width(px(90.0)).end(),
                    ],
                )
                .stack_below(None)
                .min_width(px(320.0))
                .bar(false)
            })
        }),
        Story::new("Table", "Lists", (1000.0, 430.0), |_, cx| {
            still(cx, |window, cx| {
                row()
                    .w_full()
                    .items_start()
                    .gap(px(24.0))
                    .child(div().flex_1().child(grouped(&tokens(window, cx))))
                    .child(div().flex_1().child(tree().selected(["Harbor quay"])))
            })
        })
        .act("folded", |s| s.click("Harbor")),
        Story::new("Table", "Order", (680.0, 330.0), order_story)
            .light_only()
            .act("moved", |s| s.keys("tab tab down alt-up"))
            .act("dragged", |s| {
                let (from, to) = (s.find("Move nightly-export").center(), s.find("rebuild-index").center());
                s.drag_and_hold(from, to);
            }),
        Story::new("Table", "Tally", (640.0, 380.0), tally_story)
            .act("cell", |s| s.click("Quay 1 Arrived \u{b7} Mon"))
            .act("typed", |s| {
                s.click("Quay 1 Arrived \u{b7} Mon");
                s.type_text("37");
            })
            .act("saved", |s| {
                s.click("Quay 1 Arrived \u{b7} Mon");
                s.type_text("37");
                s.keys("tab");
            })
            .act("refused", |s| {
                s.click("Quay 1 Arrived \u{b7} Mon");
                s.type_text("-3");
                s.keys("enter");
            }),
        Story::new("Table", "Editors", (900.0, 440.0), plan_story)
            .act("calendar", |s| {
                s.click("sync-inventory Starts");
                s.keys("enter down");
            })
            .act("day_picked", |s| {
                s.click("sync-inventory Starts");
                s.keys("enter down right right enter enter");
            })
            .act("not_a_day", |s| {
                s.click("sync-inventory Starts");
                s.keys("backspace");
                s.type_text("next week");
                s.keys("enter");
            })
            .act("time", |s| {
                s.click("rebuild-index At");
                s.keys("enter");
                s.type_text("730");
            })
            .act("times", |s| {
                s.click("sync-inventory At");
                s.keys("enter down");
            })
            .act("lines", |s| {
                s.click("nightly-export Note");
                s.keys("enter enter");
                s.type_text("Then grace is told");
            })
            .act("lines_saved", |s| {
                s.click("sync-inventory Note");
                s.keys("enter");
                s.type_text("Counts every shelf");
                s.keys("cmd-enter");
            }),
        Story::new("Table", "Narrow", (1120.0, 560.0), |_, cx| {
            still(cx, |_, _| {
                row()
                    .w_full()
                    .items_start()
                    .gap(px(24.0))
                    .child(
                        div().w(px(340.0)).h(px(500.0)).child(
                            narrow("cards", 12)
                                .selectable()
                                .actions(actions)
                                .tone(|run| (run.status == "failed").then_some(RowTone::Critical))
                                .on_open(|_, _, _| {}),
                        ),
                    )
                    .child(
                        div()
                            .w(px(340.0))
                            .child(narrow("listed", 3).list().chevron().opened(Some("run-2417".into()))),
                    )
                    .child(div().w(px(340.0)).child(narrow("compact", 5).list().compact()))
            })
        })
        .act("selected", |s| s.click_with("run-2418", gpui::Modifiers::command())),
        Story::new("Table", "Stacked", (1120.0, 620.0), |_, cx| {
            still(cx, |_, _| {
                let third = |table: Table<Run>| div().w(px(340.0)).h(px(560.0)).child(table);
                row()
                    .w_full()
                    .items_start()
                    .gap(px(24.0))
                    .child(third(stacked("free", 3).inline_always().bar(false)))
                    .child(third(stacked("beside", 3).list().compact().no_action_button()))
                    .child(
                        col()
                            .w(px(340.0))
                            .gap(px(24.0))
                            .child(
                                tree()
                                    .stack_below(px(400.0))
                                    .min_width(px(400.0))
                                    .open(["North shore", "West shore"])
                                    .refused(|_| true),
                            )
                            .child(
                                div()
                                    .h(px(260.0))
                                    .child(narrow("coming", 0).loading(true).bar(false).fill()),
                            ),
                    )
            })
        }),
        Story::new("Table", "States", (1120.0, 640.0), |_, cx| {
            still(cx, |_, _| {
                let failed = PageState::failed("failure", "connection to `harbor-db` timed out")
                    .outcome(ReadOutcome::Status(503))
                    .on_retry(|_, _, _| {});
                let half = |table: Table<Run>| div().flex_1().min_w_0().child(table);
                col()
                    .w_full()
                    .gap(px(24.0))
                    .child(
                        row()
                            .w_full()
                            .items_start()
                            .gap(px(24.0))
                            .child(half(short("loading", 0).loading(true)))
                            .child(half(short("failed", 0).failed(failed))),
                    )
                    .child(
                        row()
                            .w_full()
                            .items_start()
                            .gap(px(24.0))
                            .child(half(short("empty", 0)))
                            .child(half(short("more", 2).total(90).on_more(|_, _, _| {}).more_button())),
                    )
            })
        }),
        Story::new("Table", "Grid", (900.0, 420.0), |_, cx| {
            still(cx, |_, _| {
                div().h(px(372.0)).child(table(20).selectable().actions(actions).card(
                    px(220.0),
                    px(96.0),
                    |run, window, cx| {
                        let t = tokens(window, cx);
                        let words = row()
                            .flex_1()
                            .justify_between()
                            .px(px(12.0))
                            .child(run.job)
                            .child(Chip::status("state", run.status, cx));
                        let corner = t.radius("surface") - px(1.0);
                        let cover = div().flex_1().rounded_t(corner).bg(t.color_at("chart-1", 0.2));
                        col().size_full().child(cover).child(words)
                    },
                ))
            })
        })
        .light_only()
        .act("cards", |s| {
            s.click("Grid");
            s.hover("run-2417");
        })
        .act("sorted", |s| {
            s.click("Grid");
            s.click("Sort");
        }),
        Story::new("Table", "Cards of its own", (900.0, 480.0), |_, cx| {
            still(cx, |_, _| {
                let cards = table(6).actions(actions).default_view(TableView::Grid).card(
                    px(240.0),
                    px(200.0),
                    |run, window, cx| {
                        let cover = div().bg(tokens(window, cx).color_at("chart-1", 0.2));
                        ItemCard::new(run.id.clone(), run.job)
                            .title_lines(1)
                            .description("By the harbor desk.")
                            .icon(icons::ACTIVITY)
                            .media(cover.size_full())
                            .on_select(|_, _, _| {})
                            .fill()
                    },
                );
                div().h(px(432.0)).child(cards.bare_cards())
            })
        }),
    ]
}
