use std::time::Duration;

use gpui::{AnyView, App, Context, Render, SharedString, Task, Window, div, prelude::*};
use sokkel_gpui::{
    Button, CommandPalette, DialogClose, DialogWidth, PaletteCommand, PaletteFilter, PaletteFoot, PaletteGroup,
    PaletteSearch, PaletteStep, StatusColor, icons,
};

use crate::Story;

struct Palettes {
    open: bool,
    chooser: bool,
    searches: bool,
}

/// Answers after ten seconds, as a server far away does.
fn slow(cx: &mut App) -> Task<Result<(), SharedString>> {
    let wait = cx.background_executor().timer(Duration::from_secs(10));
    cx.spawn(async move |_| {
        wait.await;
        Err("The server did not take the job.".into())
    })
}

fn commands() -> Vec<PaletteGroup> {
    let go = |id: &'static str, label: &'static str| PaletteCommand::new(id, label, |_, _| {});
    vec![
        PaletteGroup::new(
            "Go to",
            [
                go("overview", "Overview").icon(icons::HOUSE).keys("g o"),
                go("runs", "Runs").icon(icons::LAYERS).hint("Jobs").meta("118"),
                go("stations", "Stations")
                    .icon(icons::MAP_PIN)
                    .hint("Every buoy and pier")
                    .meta("2 late")
                    .meta_tone(StatusColor::Warning),
            ],
        ),
        PaletteGroup::new(
            "Jobs",
            [
                PaletteCommand::later("run", "Run nightly-export", |_, cx| slow(cx))
                    .icon(icons::PLAY)
                    .code("a91f3c")
                    .keys("mod-enter"),
                go("stop", "Stop sync-inventory")
                    .icon(icons::SQUARE)
                    .reason(SharedString::from("It is not running")),
                go("form", "New job").icon(icons::PLUS).kind("Form"),
            ],
        )
        .verb("Run"),
    ]
}

fn runs() -> Vec<PaletteGroup> {
    let run = |id: &'static str, label: &'static str, detail: &'static str| {
        PaletteCommand::new(id, label, |_, _| {})
            .detail(detail)
            .icon(icons::LAYERS)
    };
    vec![PaletteGroup::new(
        "Runs",
        [
            run("118", "Run 118", "Failed after 12 s")
                .tone(StatusColor::Critical)
                .meta("02:00"),
            run("117", "Run 117", "Succeeded in 1 min 12 s").meta("yesterday"),
            run("116", "Run 116", "Succeeded in 1 min 9 s").meta("Monday"),
        ],
    )]
}

impl Render for Palettes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = cx.listener(|this, _: &DialogClose, _, cx| {
            this.open = false;
            cx.notify();
        });
        let palette = if self.chooser {
            CommandPalette::new("chooser", runs())
                .on_close(close)
                .width(DialogWidth::Md)
                .description("Choose the run to compare with run 119.")
                .placeholder("Search runs")
                .title("Choose a run")
                .empty("No run is named that.")
                .foot(
                    PaletteFoot::new()
                        .mark(icons::WAVES)
                        .name("Tidevann")
                        .keys("mod-o")
                        .words("Runs"),
                )
        } else {
            CommandPalette::new("palette", commands())
                .on_close(close)
                .foot(PaletteFoot::new().mark(icons::WAVES).name("Tidevann"))
                .search(
                    self.searches
                        .then(|| PaletteSearch::new(found).on_see_all(|_, _, _| {})),
                )
        };
        crate::page()
            .child(Button::new("open", "Open").on_click(cx.listener(|this, _, _, cx| {
                this.open = true;
                cx.notify();
            })))
            .when(self.open, |p| p.child(palette))
    }
}

/// The palette as a launcher's window: what a row is comes first, then what happens to it.
#[derive(Default)]
struct Launcher {
    run: Option<SharedString>,
    folded: bool,
}

impl Render for Launcher {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on = |id: &'static str, label: &'static str, meta: &'static str| {
            let go = cx.listener(move |this: &mut Self, _: &(), _, cx| {
                this.run = Some(label.into());
                cx.notify();
            });
            PaletteCommand::new(id, label, |_, _| {})
                .icon(icons::LAYERS)
                .meta(meta)
                .tab("Go on", move |window, cx| go(&(), window, cx))
        };
        let steps = |id: &'static str, label: &'static str, icon| {
            PaletteCommand::new(id, label, |_, _| {}).icon(icon).verb("Do it")
        };
        let commands = if self.run.is_some() {
            vec![
                steps("again", "Run it again", icons::PLAY),
                steps("log", "Copy its log", icons::COPY),
                steps("compare", "Compare it with another run", icons::ROWS_3),
            ]
        } else {
            // by habit, which no spelling says
            vec![
                on("nightly", "nightly-export", "02:00"),
                on("sync", "sync-inventory", "every hour"),
                on("tides", "tide-tables", "Monday"),
                PaletteCommand::new("settings", "Settings", |_, _| {}).icon(icons::SETTINGS),
            ]
        };
        let back = cx.listener(|this, _: &(), _, cx| {
            this.run = None;
            cx.notify();
        });
        let unfold = cx.listener(|this, _: &(), _, cx| {
            this.folded = false;
            cx.notify();
        });
        let palette = CommandPalette::new(
            ("launcher", usize::from(self.run.is_some())),
            [PaletteGroup::new("", commands)],
        )
        .in_page()
        .filter(PaletteFilter::AsGiven)
        .mark(icons::WAVES)
        .title("Tidevann")
        .placeholder(if self.run.is_some() {
            "What should happen to it?"
        } else {
            "Search jobs and commands"
        })
        .foot(PaletteFoot::new().name("Two jobs run now").hint("Save", "mod-s"))
        .on_back(move |window, cx| back(&(), window, cx))
        .folded(self.folded, move |window, cx| unfold(&(), window, cx));
        let palette = match &self.run {
            Some(run) => palette
                .trail([
                    PaletteStep::new("Jobs").icon(icons::HOUSE),
                    PaletteStep::new(run.clone()).icon(icons::LAYERS),
                ])
                .trail_detail("Its last run took 1 min 12 s."),
            None => palette,
        };
        div().size_full().child(palette)
    }
}

/// Answers after half a second, and never for `down`.
fn found(query: &SharedString, cx: &mut App) -> Task<gpui::Result<Vec<PaletteGroup>>> {
    let query = query.to_lowercase();
    let down = query == "down";
    let timer = cx.background_executor().timer(Duration::from_millis(500));
    let all = [
        ("harbor", "Harbor", "12 jobs"),
        ("juniper", "Juniper", "4 jobs"),
        ("larkspur", "Larkspur", "No jobs"),
    ];
    let rows = all.into_iter().filter(move |(id, ..)| id.contains(&query));
    let rows: Vec<_> = rows
        .map(|(id, name, detail)| {
            PaletteCommand::new(id, name, |_, _| {})
                .detail(detail)
                .icon(icons::LAYERS)
        })
        .collect();
    cx.spawn(async move |_| {
        timer.await;
        if down {
            return Err(std::io::Error::other("no answer").into());
        }
        Ok(vec![PaletteGroup::new("Projects", rows)])
    })
}

pub fn stories() -> Vec<Story> {
    let palette = |_: &mut Window, cx: &mut App| -> AnyView {
        cx.new(|_| Palettes {
            open: true,
            chooser: false,
            searches: false,
        })
        .into()
    };
    vec![
        Story::new("command palette", "", (800.0, 620.0), palette)
            .act("keys", |s| s.keys("down down down"))
            .act("typed", |s| s.type_text("st"))
            .act("empty", |s| s.type_text("xyzzy"))
            .act("running", |s| s.click("Run nightly-export"))
            .act("released", |s| {
                s.click("Run nightly-export");
                s.advance(Duration::from_secs(6));
            })
            .act("refused", |s| {
                s.click("Run nightly-export");
                s.advance(Duration::from_secs(11));
            }),
        Story::new("command palette", "chooser", (800.0, 460.0), |_, cx| {
            cx.new(|_| Palettes {
                open: true,
                chooser: true,
                searches: false,
            })
            .into()
        })
        .act("empty", |s| s.type_text("xyzzy")),
        Story::new("command palette", "search", (800.0, 620.0), |_, cx| {
            cx.new(|_| Palettes {
                open: true,
                chooser: false,
                searches: true,
            })
            .into()
        })
        .act("waiting", |s| {
            s.type_text("harb");
            s.advance(Duration::from_millis(400));
        })
        .act("found", |s| {
            s.type_text("ju");
            s.advance(Duration::from_secs(2));
            s.keys("down");
        })
        .act("stale", |s| {
            s.type_text("ar");
            s.advance(Duration::from_secs(2));
            s.type_text("k");
            s.advance(Duration::from_millis(500));
        })
        .act("failed", |s| {
            s.type_text("down");
            s.advance(Duration::from_secs(2));
        })
        .act("empty", |s| {
            s.type_text("xyzzy");
            s.advance(Duration::from_secs(2));
        }),
        Story::new("command palette", "launcher", (720.0, 420.0), |_, cx| {
            cx.new(|_| Launcher::default()).into()
        })
        .act("moved", |s| s.keys("down down down"))
        .act("trail", |s| s.keys("down tab")),
        Story::new("command palette", "launcher folded", (720.0, 60.0), |_, cx| {
            cx.new(|_| Launcher {
                run: None,
                folded: true,
            })
            .into()
        }),
        Story::new("command palette", "phone", (390.0, 640.0), palette)
            .phone()
            .light_only(),
    ]
}
