use std::rc::Rc;

use gpui::{Context, Entity, Render, Subscription, Window, prelude::*, px};
use sokkel_gpui::{InputEvent, InputState, LogLevel, LogLine, LogView, col};

use crate::{Story, page, still};

fn lines() -> Vec<LogLine> {
    let line = |at: &'static str, level, source: &'static str, text: &'static str| {
        LogLine::new(text).at(at).level(level).source(source)
    };
    vec![
        line(
            "09:00:02.114",
            LogLevel::Info,
            "scheduler",
            "nightly-export queued by ada",
        )
        .plain_source(),
        line("09:00:02.390", LogLevel::Debug, "worker-2", "claimed the run").field("pid", "4117"),
        line("09:00:03.001", LogLevel::Info, "extract", "reading stations")
            .field("rows", "18204")
            .field("took", "812ms"),
        line(
            "09:00:09.420",
            LogLevel::Warning,
            "extract",
            "station 41 answered slowly, trying again",
        ),
        line(
            "09:00:12.420",
            LogLevel::Warning,
            "extract",
            "station 41 answered slowly, trying again",
        ),
        line(
            "09:00:15.420",
            LogLevel::Warning,
            "extract",
            "station 41 answered slowly, trying again",
        ),
        line(
            "09:00:41.007",
            LogLevel::Info,
            "transform",
            "joining readings with the tide tables",
        )
        .item("part 1"),
        line(
            "09:00:58.310",
            LogLevel::Info,
            "transform",
            "joining readings with the tide tables",
        )
        .item("part 2"),
        line(
            "09:02:10.552",
            LogLevel::Error,
            "transform",
            "a column is missing: depth_m, which the export of 17 November still wrote; the step stops here",
        ),
        LogLine::new("exit status 1"),
    ]
}

struct Console {
    search: Entity<InputState>,
    lines: Rc<Vec<LogLine>>,
    hidden: Vec<LogLevel>,
    collapse: bool,
    narrow: bool,
    _heard: Subscription,
}

impl Console {
    fn new(narrow: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let heard = cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify());
        Self {
            search,
            lines: Rc::new(lines()),
            hidden: Vec::new(),
            collapse: false,
            narrow,
            _heard: heard,
        }
    }
}

impl Render for Console {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let levels = cx.listener(|this, hidden: &Vec<LogLevel>, _, cx| {
            this.hidden = hidden.clone();
            cx.notify();
        });
        let collapse = cx.listener(|this, collapse, _, cx| {
            this.collapse = *collapse;
            cx.notify();
        });
        let console = cx.weak_entity();
        let log = LogView::new("log", self.lines.clone())
            .search(&self.search)
            .filter()
            .hidden(self.hidden.clone())
            .on_levels(levels)
            .collapse(self.collapse)
            .on_collapse(collapse)
            .on_source(|_, _, _| {})
            .on_clear(move |_, cx| {
                console
                    .update(cx, |console, cx| {
                        console.lines = Rc::default();
                        cx.notify();
                    })
                    .ok();
            });
        page().child(if self.narrow { log.wrap() } else { log })
    }
}

fn many() -> Rc<Vec<LogLine>> {
    let line = |nth: usize| {
        LogLine::new(format!("read station {nth} of 60"))
            .at(format!("09:00:{nth:02}.000"))
            .level(LogLevel::Info)
    };
    Rc::new((0..60).map(line).collect())
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Log view", "Console", (900.0, 320.0), |window, cx| {
            cx.new(|cx| Console::new(false, window, cx)).into()
        })
        .act("search", |s| {
            s.click("Filter");
            s.type_text("station");
        })
        .act("folded", |s| s.click("Collapse"))
        .act("levels", |s| {
            s.click("Info");
            s.click("Debug");
        })
        .act("cleared", |s| s.click("Clear"))
        .act("focus", |s| s.keys("shift-tab")),
        Story::new("Log view", "Narrow", (400.0, 620.0), |window, cx| {
            cx.new(|cx| Console::new(true, window, cx)).into()
        })
        .phone(),
        Story::new("Log view", "Following", (560.0, 260.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .size_full()
                    .child(LogView::new("log", many()).follow(true).wrap().unframed())
            })
        })
        .act("left", |s| {
            let at = gpui::point(px(200.0), px(120.0));
            s.scroll(at, gpui::point(px(0.0), px(300.0)), Default::default());
        }),
    ]
}
