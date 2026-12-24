use gpui::{Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Board, BoardAlign, BoardCard, BoardColumn, BoardItemPanel, BoardLane, BoardMove, Button, ControlSize, Day, Fact,
    Icon, IconButton, MenuItem, Moved, PaintExt, SortableGrid, SortableItem, TextExt, TextRole, Weight, col, icons,
    row, tokens,
};

use crate::{Story, page, still};

const TODAY: (i32, u32, u32) = (2026, 12, 3);

fn day(day: u32) -> Day {
    Day::from_ymd(2026, 12, day)
}

struct Task {
    id: &'static str,
    column: SharedString,
    lane: SharedString,
    card: fn(BoardCard) -> BoardCard,
    title: &'static str,
}

/// A board that moves its cards, as an app would.
struct Work {
    tasks: Vec<Task>,
    columns: Vec<(SharedString, &'static str, Icon)>,
    open: Option<SharedString>,
    laned: bool,
    folded: Vec<SharedString>,
}

impl Work {
    fn new(laned: bool) -> Self {
        let task = |id, column: &'static str, lane: &'static str, title, card| Task {
            id,
            column: column.into(),
            lane: lane.into(),
            card,
            title,
        };
        Self {
            tasks: vec![
                task(
                    "HRB-146",
                    "ready",
                    "harbor",
                    "Retry upload when the bucket times out",
                    |c| c.label("bug").comments(2).due(day(9)).assignee("linus"),
                ),
                task(
                    "JNP-88",
                    "ready",
                    "juniper",
                    "Show the last five runs on a job's page",
                    |c| c.label("feature").label("design").comments(4).assignee("margaret"),
                ),
                task("LRK-31", "ready", "larkspur", "A dark palette for the run graph", |c| c),
                task(
                    "HRB-142",
                    "doing",
                    "harbor",
                    "nightly-export fails when the orders feed is empty, and then every job after it waits for a file that never comes, all night",
                    |c| c.label("bug").due(day(1)).comments(7).checklist(3, 5).assignee("ada"),
                ),
                task(
                    "JNP-86",
                    "doing",
                    "juniper",
                    "Rebuild the search index without downtime",
                    |c| c.label("feature").due(day(3)).checklist(2, 6).assignee("linus"),
                ),
                task(
                    "LRK-30",
                    "doing",
                    "larkspur",
                    "Move sync-inventory to the new queue",
                    |c| c.assignee("grace"),
                ),
                task("JNP-84", "done", "juniper", "Upgrade the worker base image", |c| {
                    c.label("chore")
                        .due(day(2))
                        .done(true)
                        .checklist(3, 3)
                        .assignee("grace")
                }),
            ],
            columns: vec![
                ("ready".into(), "Ready", icons::CIRCLE_DASHED),
                ("doing".into(), "In progress", icons::CIRCLE_DOT),
                ("done".into(), "Done", icons::CIRCLE_CHECK),
                ("held".into(), "On hold", icons::PAUSE),
            ],
            open: Some("JNP-88".into()),
            laned,
            folded: vec!["larkspur".into()],
        }
    }

    fn cards(&self, column: &str, lane: Option<&str>, own: &Entity<Self>) -> Vec<BoardCard> {
        self.tasks
            .iter()
            .filter(|task| task.column == column && lane.is_none_or(|lane| task.lane == lane))
            .map(|task| {
                let (own, id) = (own.clone(), task.id);
                let card = (task.card)(BoardCard::new(id, task.title).code(id));
                card.selected(self.open.as_deref() == Some(id))
                    .on_select(move |_, _, cx| {
                        own.update(cx, |work, cx| {
                            work.open = Some(id.into());
                            cx.notify();
                        })
                    })
                    .menu([
                        MenuItem::action("Assign to ada", |_, _, _| {}).into(),
                        MenuItem::action("Archive", |_, _, _| {}).into(),
                    ])
            })
            .collect()
    }

    fn moved(&mut self, step: &BoardMove) {
        let Some(from) = self.tasks.iter().position(|task| step.id == task.id) else {
            return;
        };
        let mut task = self.tasks.remove(from);
        task.column = step.to.column.clone();
        if let Some(lane) = &step.to.lane {
            task.lane = lane.clone();
        }
        let mut before = self
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, other)| other.column == task.column && (!self.laned || other.lane == task.lane))
            .map(|(at, _)| at);
        let at = before.nth(step.to.index).unwrap_or(self.tasks.len());
        self.tasks.insert(at, task);
    }
}

impl Render for Work {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let own = cx.entity();
        let columns: Vec<_> = self
            .columns
            .iter()
            .map(|(id, title, icon)| {
                let column = BoardColumn::new(id.clone(), *title).icon(*icon);
                let column = match id.as_ref() {
                    "ready" => column.actions(IconButton::new("add", icons::PLUS, "Add a task").size(ControlSize::Xs)),
                    "doing" => column.limit(2),
                    "held" => column.empty("Nothing is held up"),
                    _ => column,
                };
                if self.laned {
                    return column;
                }
                let column = column.cards(self.cards(id, None, &own));
                if id.as_ref() == "ready" {
                    column.foot(
                        Button::new("add-item", "Add item")
                            .ghost()
                            .size(ControlSize::Sm)
                            .icon(icons::PLUS),
                    )
                } else {
                    column
                }
            })
            .collect();
        let lanes = ["harbor", "juniper", "larkspur"].map(|lane| {
            let folds = own.clone();
            let columns = self.columns.iter();
            columns.fold(
                BoardLane::new(lane, lane)
                    .collapsed(self.folded.contains(&lane.into()))
                    .on_collapsed_change(move |folded, _, cx| {
                        folds.update(cx, |work, cx| {
                            work.folded.retain(|own| own != lane);
                            if *folded {
                                work.folded.push(lane.into());
                            }
                            cx.notify();
                        })
                    }),
                |drawn, (id, ..)| drawn.cell(id.clone(), self.cards(id, Some(lane), &own)),
            )
        });
        let (moves, swaps) = (own.clone(), own);
        let board = Board::new("work", columns)
            .today(Day::from_ymd(TODAY.0, TODAY.1, TODAY.2))
            .on_move(move |step, _, cx| {
                moves.update(cx, |work, cx| {
                    work.moved(step);
                    cx.notify();
                })
            })
            .on_column_move(move |step, _, cx| {
                swaps.update(cx, |work, cx| {
                    let moved = work.columns.remove(step.from);
                    work.columns.insert(step.to, moved);
                    cx.notify();
                })
            });
        page().child(if self.laned { board.lanes(lanes) } else { board })
    }
}

/// An item whose steps tick, as an app would keep them.
struct Item(Vec<(&'static str, bool)>);

impl Render for Item {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let ground = |el: gpui::Div| el.w(px(340.0)).flex_none().bg(t.color("sidebar"));
        let own = cx.entity();
        let whole = BoardItemPanel::new("item", "nightly-export fails when the orders feed is empty")
            .code("HRB-142")
            .state("In progress", icons::CIRCLE_DOT)
            .label("bug")
            .label("exports")
            .description("With no new orders the feed is an empty file, and the export stops there. Every job after it then waits for a file that never comes.")
            .fields([
                Fact::new("Assignee", "ada"),
                Fact::new("Project", "harbor"),
                Fact::new("Due", "December 3"),
                Fact::missing("Estimate"),
            ])
            .checklist(self.0.clone())
            .on_checklist_change(move |tick, _, cx| {
                own.update(cx, |item, cx| {
                    item.0[tick.step].1 = tick.done;
                    cx.notify();
                })
            })
            .activity(div().child("grace moved it to In progress yesterday"));
        let read_only = BoardItemPanel::new("bare", "Upgrade the worker base image")
            .checklist([("Build the image", true), ("Roll it out", false)]);
        page()
            .flex_row()
            .child(ground(div()).child(whole))
            .child(ground(div()).child(read_only))
            .child(ground(div()).child(BoardItemPanel::new("least", "Only a title")))
    }
}

/// Dashboards the reader puts in order.
struct Shelf(Vec<(&'static str, &'static str)>);

impl Render for Shelf {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = |grips: bool| {
            self.0.iter().map(move |(name, words)| {
                let (name, words) = (*name, *words);
                SortableItem::new(name, name, move |cell, window, cx| {
                    let t = tokens(window, cx);
                    row()
                        .items_start()
                        .gap(px(8.0))
                        .size_full()
                        .p(px(12.0))
                        .border_1()
                        .border_color(t.color("border"))
                        .corner(&t, "surface")
                        .bg(t.color("card"))
                        .text_role(&t, TextRole::Sm)
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .child(div().weight(&t, Weight::Medium).child(name))
                                .child(div().text_color(t.color("muted-foreground")).child(words)),
                        )
                        .when(grips, |el| el.children(cell.grip()))
                })
            })
        };
        let moves = |own: Entity<Self>| {
            move |step: &Moved, _: &mut Window, cx: &mut gpui::App| {
                own.update(cx, |shelf, cx| {
                    let moved = shelf.0.remove(step.from);
                    shelf.0.insert(step.to, moved);
                    cx.notify();
                })
            }
        };
        page()
            .child(SortableGrid::new("whole", "Dashboards", items(false)).on_move(moves(cx.entity())))
            .child(
                SortableGrid::new("grips", "Dashboards, by a grip", items(true))
                    .by_grip()
                    .min_item_width(px(260.0))
                    .on_move(moves(cx.entity())),
            )
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("BoardItemPanel", "Whole and least", (1130.0, 700.0), |_, cx| {
            cx.new(|_| {
                Item(vec![
                    ("Reproduce it on an empty feed", true),
                    ("Write an empty file with its head", true),
                    ("Tell the jobs after it that there is nothing to wait for", false),
                    ("Run it for three nights", false),
                ])
            })
            .into()
        })
        .act("hover", |s| s.hover("Run it for three nights"))
        .act("ticked", |s| s.click("Run it for three nights"))
        .act("ticked_by_key", |s| s.keys("tab space")),
        Story::new("SortableGrid", "Dashboards", (900.0, 440.0), |_, cx| {
            cx.new(|_| {
                Shelf(vec![
                    ("Overview", "What runs now, and what failed today"),
                    ("Exports", "nightly-export over the last week"),
                    ("Inventory", "sync-inventory and the rows it wrote, project by project"),
                    ("Storage", "What harbor and juniper keep"),
                    ("People", "Who started what"),
                ])
            })
            .into()
        })
        .act("focus", |s| s.keys("tab tab"))
        .act("moved_by_key", |s| s.keys("tab right right"))
        .act("carried_by_key", |s| s.keys("tab space down down"))
        .act("put_back", |s| s.keys("tab space down down escape"))
        .act("carried", |s| {
            let (from, to) = (s.find("Overview").center(), s.find("Storage").center());
            s.drag_and_hold(from, to);
        })
        .act("dropped", |s| {
            let (from, to) = (s.find("Overview").center(), s.find("Storage").center());
            s.drag(from, to);
        })
        .act("carried_by_grip", |s| {
            let (from, to) = (s.find("Move Overview").center(), s.find("Move Storage").center());
            s.drag_and_hold(from, to);
        }),
        Story::new("Board", "Columns", (1000.0, 620.0), |_, cx| {
            cx.new(|_| Work::new(false)).into()
        })
        .act("hover", |s| s.hover("HRB-146"))
        .act("focus", |s| s.keys("tab tab tab"))
        .act("carried", |s| {
            let (from, to) = (s.find("HRB-146").center(), s.find("JNP-86").center());
            s.drag_and_hold(from, to + gpui::point(px(10.0), px(30.0)));
        })
        .act("dropped", |s| {
            let (from, to) = (s.find("HRB-146").center(), s.find("JNP-86").center());
            s.drag(from, to + gpui::point(px(10.0), px(30.0)));
        })
        .act("carried_by_key", |s| {
            s.keys("tab tab tab tab space");
            s.keys("right down");
        })
        .act("moved_by_key", |s| {
            s.keys("tab tab tab tab space");
            s.keys("right down");
            s.keys("space");
        })
        .act("column_carried", |s| {
            let from = s.find("Ready");
            let to = s.find("Done").center();
            s.drag_and_hold(from.origin + gpui::point(px(120.0), px(20.0)), to);
        })
        .act("column_by_key", |s| {
            s.keys("tab tab space");
            s.keys("right");
            s.keys("space");
        }),
        Story::new("Board", "Lanes", (1000.0, 460.0), |_, cx| {
            cx.new(|_| Work::new(true)).into()
        })
        .act("carried", |s| {
            let (from, to) = (s.find("HRB-146").center(), s.find("JNP-86").center());
            s.drag_and_hold(from, to - gpui::point(px(10.0), px(30.0)));
        })
        .act("folded", |s| s.click("Fold the lane"))
        .act("scrolled", |s| {
            let at = gpui::point(px(300.0), px(300.0));
            s.scroll(at, gpui::point(px(-150.0), px(0.0)), Default::default());
            s.scroll(at, gpui::point(px(0.0), px(-60.0)), Default::default());
        }),
        Story::new("Board", "Locked and start", (1000.0, 380.0), |_, cx| {
            still(cx, |_, _| {
                let card = |id: &'static str, title: &'static str| BoardCard::new(id, title);
                div().w_full().h(px(330.0)).child(
                    Board::new(
                        "locked",
                        [
                            BoardColumn::new("a", "Ready").cards([
                                card("1", "Only a title"),
                                card("2", "Stays where it is").locked(true),
                                card("3", "Chosen, and never cut short by the edge of its column")
                                    .selected(true)
                                    .on_select(|_, _, _| {}),
                            ]),
                            BoardColumn::new("b", "Locked, with a long title that is cut")
                                .locked(true)
                                .cards([card("4", "Neither leaves nor lets another in").code("HRB-9")]),
                            BoardColumn::new("c", "Empty").empty("Drop a task here"),
                        ],
                    )
                    .align(BoardAlign::Start)
                    .on_move(|_, _, _| {})
                    .on_column_move(|_, _, _| {}),
                )
            })
        })
        .act("over_empty", |s| {
            let (from, to) = (s.find("Only a title").center(), s.find("Empty").center());
            s.drag_and_hold(from, to);
        }),
    ]
}
