//! A list that is added to from its top, and the parts such an app needs around it.

use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Board, BoardCard, BoardColumn, Cell, Column, Day, DueText, Empty, InputState, NotFound, QuickAdd, Segment,
    Segmented, Table, Toolbar, icons, tokens,
};

use crate::{Story, page, shelf, still};

fn today() -> Day {
    Day::from_ymd(2026, 11, 18)
}

struct Listing {
    typed: Entity<InputState>,
    tasks: Vec<SharedString>,
    adding: bool,
}

impl Render for Listing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let listing = cx.weak_entity();
        let add = QuickAdd::new(&self.typed)
            .placeholder("Add a task")
            .adding(self.adding)
            .check(|task| (task.len() > 24).then_some("Keep it to 24 letters."))
            .on_add(move |task, _, cx| {
                listing
                    .update(cx, |listing, cx| {
                        listing.tasks.push(task.clone());
                        cx.notify();
                    })
                    .ok();
            });
        let view = Segmented::new(
            "view",
            "View",
            [Segment::new("list", "List"), Segment::new("board", "Board")],
        )
        .value(SharedString::from("list"));
        let columns = [
            Column::new("task", "Task", |task: &SharedString| task.clone()),
            Column::drawn("due", "Due", |_, _, _| {
                Cell::element(DueText::new("due", today()).today(today()))
            }),
        ];
        let table = Table::new("tasks", "Tasks", self.tasks.clone(), |task| task.clone(), columns)
            .list()
            .empty_element(
                Empty::new("nothing", "Nothing to do")
                    .icon(icons::SUN)
                    .description("Add one above, and it lands here."),
            );
        page()
            .child(Toolbar::new("tools", []).search(add).end(view))
            .child(div().w_full().child(table))
    }
}

fn listing(typed: &'static str, adding: bool, window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let typed = cx.new(|cx| InputState::new(window, cx).default_value(typed));
    cx.new(|_| Listing {
        typed,
        tasks: Vec::new(),
        adding,
    })
    .into()
}

pub fn stories() -> Vec<Story> {
    let size = (640.0, 300.0);
    vec![
        Story::new("Quick add", "List", size, |window, cx| listing("", false, window, cx))
            .act("typed", |s| {
                s.activate();
                s.click("Add a task");
                s.type_text("Rotate the keys");
            })
            .act("added", |s| {
                s.activate();
                s.click("Add a task");
                s.type_text("Rotate the keys");
                s.keys("enter");
            })
            .act("refused", |s| {
                s.activate();
                s.click("Add a task");
                s.type_text("Rotate the keys of every project");
                s.keys("enter");
            }),
        Story::new("Quick add", "Adding", size, |window, cx| {
            listing("Rotate the keys", true, window, cx)
        })
        .light_only(),
        Story::new("Quick add", "Phone", (390.0, 340.0), |window, cx| {
            listing("", false, window, cx)
        })
        .phone()
        .light_only(),
        Story::new("Due text", "Days", (520.0, 220.0), |_, cx| {
            still(cx, |window, cx| {
                let due = |id: &'static str, day: Day| DueText::new(id, day).today(today());
                let day = |day| Day::from_ymd(2026, 11, day);
                page()
                    .p_0()
                    .child(
                        shelf("Due", window, cx)
                            .child(due("passed", day(17)))
                            .child(due("today", today()))
                            .child(due("later", day(27)))
                            .child(DueText::new("none", None)),
                    )
                    .child(
                        shelf("Near", window, cx)
                            .child(due("near", day(20)).near(3))
                            .child(due("alert", day(17)).alert())
                            .child(due("icon", day(27)).icon(icons::CALENDAR_DAYS)),
                    )
                    .child(shelf("Done", window, cx).child(due("done", day(17)).done(true)))
                    .child(
                        shelf("Expiry", window, cx)
                            .child(due("expired", day(2)).expiry().alert())
                            .child(due("expires", Day::from_ymd(2028, 3, 1)).expiry()),
                    )
            })
        })
        .act("hover", |s| {
            s.move_to(gpui::point(px(268.0), px(34.0)));
            s.advance(std::time::Duration::from_secs(1));
        }),
        Story::new("Not found", "Address", (520.0, 240.0), |_, cx| {
            still(cx, |_, _| {
                div()
                    .w_full()
                    .child(NotFound::new("missing", "#/jobs/nightly-exprot").on_home(|_, _, _| {}))
            })
        }),
        Story::new("Board", "Inked heads", (680.0, 240.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                let columns = [
                    ("doing", "Doing", icons::CIRCLE_DOT, "status-running"),
                    ("done", "Done", icons::CIRCLE_CHECK, "status-succeeded"),
                ]
                .map(|(id, title, icon, ink)| {
                    BoardColumn::new(id, title)
                        .icon(icon)
                        .icon_ink(t.color(ink))
                        .cards([BoardCard::new(id, "Speed up rebuild-index")])
                });
                div()
                    .w_full()
                    .h(px(190.0))
                    .child(Board::new("inked", columns).on_move(|_, _, _| {}))
            })
        }),
    ]
}
