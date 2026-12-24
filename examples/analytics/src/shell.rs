//! What stands around the pages: the rail, the palette with everything saved and every team, the
//! trail, and the live stream's state at the foot.

use std::cmp::Reverse;

use gpui::{App, Context, IntoElement, Render, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    ConfirmDialog, ControlSize, Crumb, DialogClose, Icon, IconButton, NotFound, PageState, PaletteCommand,
    PaletteFilter, PaletteGroup, PaletteSearch, Rail, RailEntry, RailGroup, Shell, ShellPage, StatusItem, StatusLine,
    StatusTone, TopBar, icons, place_commands,
};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Analytics, Hand};
use crate::days::counted;
use crate::model::{Money, Pace, TeamStatus};
use crate::stream::StreamState;
use crate::view::{PRESETS, Range};
use crate::world::standing;
use crate::{dialogs, pages, settings};

/// How many teams the palette finds.
const FOUND: usize = 8;

impl Analytics {
    /// The page's label in the trail.
    fn label(&self) -> &'static str {
        match self.frame.page() {
            "" | "overview" => "Overview",
            "revenue" => "Revenue",
            "customers" => "Customers",
            "funnels" => "Funnels",
            "reports" => "Reports",
            "goals" => "Goals",
            _ => "Not found",
        }
    }

    /// The part of the address after the page.
    pub fn second(&self) -> Option<&str> {
        self.frame.path.get(1).map(String::as_str)
    }

    fn places(&self, paying: usize, hand: &Hand) -> [RailGroup; 4] {
        let here = self.label();
        let entry = |id: &'static str, label: &'static str, icon: Icon, says: &'static str| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .icon(icon)
                .description(says)
                .active(here == label)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let home = entry(
            "overview",
            "Overview",
            icons::LAYOUT_DASHBOARD,
            "Key figures and the live feed",
        );
        let sales = [
            entry("revenue", "Revenue", icons::BANKNOTE, "MRR, breakdowns and invoices"),
            entry("customers", "Customers", icons::USERS, "Every team and what it pays").count(paying),
        ];
        let explore = [
            entry(
                "funnels",
                "Funnels",
                icons::LIST_FILTER,
                "How far teams get, step by step",
            ),
            entry("reports", "Reports", icons::FILE_TEXT, "Panels put together, as CSV"),
            entry("goals", "Goals", icons::TARGET, "Targets read live"),
        ];
        let settings = entry("settings", "Settings", icons::SETTINGS, "Preferences and demo data");
        [
            RailGroup::new("home", [home]),
            RailGroup::new("sales", sales).title("Sales"),
            RailGroup::new("explore", explore).title("Explore"),
            RailGroup::new("system", [settings]).title("System"),
        ]
    }

    /// What pauses the stream or starts it again: its words and its icon.
    pub fn turn_stream(&self) -> (&'static str, Icon) {
        if self.prefs.pace == Pace::Off {
            ("Resume the live stream", icons::PLAY)
        } else {
            ("Pause the live stream", icons::PAUSE)
        }
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let saved = |kind: &'static str, id: &str, name: &str, icon| {
            let act = match kind {
                "Invoices" => {
                    let view = id.to_owned();
                    let open = hand.act(move |app, _, _| {
                        app.open_view(&view);
                        app.go("revenue/invoices");
                    });
                    PaletteCommand::new(format!("view-{id}"), name.to_owned(), open)
                }
                _ => {
                    let page = if kind == "Funnel" { "funnels" } else { "reports" };
                    PaletteCommand::new(format!("{page}-{id}"), name.to_owned(), hand.go(format!("{page}/{id}")))
                }
            };
            act.icon(icon).hint(kind).keywords([kind.to_lowercase()])
        };
        let views = self.invoice_views.rows().iter();
        let views =
            views.map(|one| saved("Invoices", &one.id, &one.name, icons::FILTER).keywords(["view", "invoices"]));
        let funnels = self.funnels.rows().iter();
        let funnels = funnels.map(|one| saved("Funnel", &one.id, &one.name, icons::LIST_FILTER));
        let reports = self.reports.rows().iter();
        let reports = reports.map(|one| saved("Report", &one.id, &one.name, icons::FILE_TEXT));
        let kept: Vec<_> = views.chain(funnels).chain(reports).collect();

        let new_goal = hand.act(|app, window, cx| {
            app.go("goals");
            app.ask_goal(None, window, cx);
        });
        let create = [
            PaletteCommand::new("new-funnel", "New funnel", hand.go("funnels/new")).icon(icons::PLUS),
            PaletteCommand::new("new-report", "New report", hand.go("reports/new")).icon(icons::PLUS),
            PaletteCommand::new("new-goal", "New goal", new_goal).icon(icons::PLUS),
        ];

        let ranges = PRESETS.iter().map(|preset| {
            let show = hand.act(|app, _, _| app.range = Some(Range::Preset(preset.id)));
            PaletteCommand::new(
                format!("range-{}", preset.id),
                format!("Show {}", preset.label.to_lowercase()),
                show,
            )
            .icon(icons::CALENDAR_RANGE)
            .keywords(["range", "period"])
        });
        let comparing = self.compare.unwrap_or(self.prefs.compare);
        let compare = if comparing {
            "Stop comparing with the period before"
        } else {
            "Compare with the period before"
        };
        let compare = PaletteCommand::new(
            "compare",
            compare,
            hand.act(move |app, _, _| app.compare = Some(!comparing)),
        );
        let (words, icon) = self.turn_stream();
        let stream = PaletteCommand::new("stream", words, hand.act(|app, _, _| app.toggle_stream()));
        let view = ranges.chain([
            compare.icon(icons::GIT_COMPARE_ARROWS),
            stream.icon(icon).keywords(["live", "events"]),
        ]);
        place_commands(places, cx)
            .into_iter()
            .chain([
                PaletteGroup::new("Saved", kept).rank(5),
                PaletteGroup::new("Create", create).rank(6),
                PaletteGroup::new("View", view.collect::<Vec<_>>()).rank(7),
            ])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    /// The teams the palette finds by name, those that pay most first.
    fn finder(hand: &Hand) -> PaletteSearch {
        let hand = hand.clone();
        PaletteSearch::new(move |typed, cx| {
            let found = hand.read(cx, |app| {
                let world = app.world()?;
                let (wanted, money) = (typed.trim().to_lowercase(), Money(app.prefs.currency));
                let mut found: Vec<_> = world
                    .teams
                    .iter()
                    .filter(|team| team.name.to_lowercase().contains(&wanted))
                    .map(|team| (team, standing(team, world.now, &world.zone)))
                    .collect();
                found.sort_by_key(|(_, now)| Reverse(now.mrr));
                let commands = found.into_iter().take(FOUND).map(|(team, now)| {
                    let left = if now.status == TeamStatus::Churned {
                        ", left"
                    } else {
                        ""
                    };
                    let command = PaletteCommand::new(
                        team.id.clone(),
                        team.name.clone(),
                        hand.go(format!("customers/{}", team.id)),
                    )
                    .icon(icons::USERS)
                    .detail(format!("{}{left}, {}", now.plan.name(), team.country));
                    if now.mrr > 0 {
                        command.meta(format!("{} a month", money.whole(now.mrr as f64)))
                    } else {
                        command
                    }
                });
                Some(PaletteGroup::new("Customers", commands.collect::<Vec<_>>()))
            });
            Task::ready(Ok(found.flatten().into_iter().collect()))
        })
        .least(2)
    }

    fn trail(&self, hand: &Hand) -> Vec<Crumb> {
        let up = |label: String, path: &'static str| {
            let go = hand.go(path);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let home = up(self.prefs.workspace.clone(), "");
        let label = self.label();
        match (self.frame.page(), self.second()) {
            ("customers", Some(id)) => {
                let name = self.team(id).map_or(id, |team| &team.name).to_owned();
                vec![home, up(label.to_owned(), "customers"), Crumb::new(name)]
            }
            ("revenue", Some("invoices")) => {
                vec![home, up(label.to_owned(), "revenue"), Crumb::new("Invoices")]
            }
            _ => vec![home, Crumb::new(label)],
        }
    }

    fn foot(&self, mrr: i64) -> StatusLine {
        let line = StatusLine::new();
        let line = match (self.streaming, self.prefs.pace) {
            (StreamState::Off, _) | (StreamState::Live, Pace::Off) => line.note("Live stream paused"),
            (StreamState::Live, Pace::Fast) => line.live().note("Live: an event every second or two"),
            (StreamState::Live, Pace::Slow) => line.live().note("Live: an event every few seconds"),
            (StreamState::Hidden, _) => line.note("Live stream waits while the window is hidden"),
            (StreamState::Full, _) => line
                .tone(StatusTone::Warn)
                .note("Live stream stopped at its limit: reset the demo data to start it again"),
        };
        let live = self.world().map_or(0, |world| world.live_count);
        line.item(StatusItem::new(Money(self.prefs.currency).short(mrr as f64)).label("MRR"))
            .item(StatusItem::new(counted(live, "change")).label("live"))
    }

    fn page(&mut self, hand: &Hand, window: &mut Window, cx: &mut Context<Self>) -> ShellPage {
        let page = ShellPage::new();
        let Some(reads) = self.reads() else {
            return page.child(PageState::loading("loading"));
        };
        let second = self.second().map(str::to_owned);
        match (self.frame.page(), second.as_deref()) {
            ("" | "overview", _) => page.children(pages::overview(self, &reads, hand)),
            ("revenue", Some("invoices")) => page.fill().children(pages::invoices::draw(self, &reads, hand, cx)),
            ("revenue", _) => page.children(pages::revenue(self, &reads, hand)),
            ("customers", None) => page.fill().children(pages::customers::draw(self, &reads, hand, cx)),
            ("customers", Some(id)) => page.children(pages::customer::draw(&reads, id, hand, cx)),
            ("funnels", _) => page.children(pages::funnels::draw(self, &reads, hand, window, cx)),
            ("reports", _) => page.children(pages::reports::draw(self, &reads, hand, window, cx)),
            ("goals", _) => page.children(pages::goals::draw(self, &reads, hand)),
            _ => {
                let home = hand.go("");
                let missing = NotFound::new("missing", format!("#/{}", self.frame.path.join("/")))
                    .on_home(move |_, window, cx| home(window, cx));
                page.child(missing)
            }
        }
    }
}

impl Render for Analytics {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let now = self.reads().map(|reads| reads.everyone());
        let (paying, mrr) = now.unwrap_or_default();
        let places = self.places(paying as usize, &hand);
        let commands = self.commands(&places, &hand, cx);
        let page = self.page(&hand, window, cx);

        let (words, icon) = self.turn_stream();
        let turn = IconButton::new("stream", icon, words)
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, _| app.toggle_stream()));
        let top = TopBar::new("top").trail(self.trail(&hand)).action(turn);
        let (home, account) = (hand.go(""), hand.clone());
        let rail = Rail::new("rail", self.prefs.workspace.clone(), places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account).local());
        let finder = Self::finder(&hand);
        let leaving = self.leaving.is_some().then(|| {
            let leave = hand.press(|app, _, _| {
                if let Some(path) = app.leaving.take() {
                    app.leave(&path);
                }
            });
            ConfirmDialog::leaving("leaving", leave, cx)
                .on_close(hand.hear(|app, _: &DialogClose, _, _| app.leaving = None))
        });
        let section = self.frame.settings.clone();
        div()
            .size_full()
            .child(
                Shell::new("analytics")
                    .rail(rail)
                    .top(top)
                    .foot(self.foot(mrr))
                    .route(self.frame.path.join("/"))
                    .commands(commands)
                    .palette(|palette| palette.filter(PaletteFilter::Terms).search(finder))
                    .child(page),
            )
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(dialogs::draw(self, &hand, cx))
            .children(leaving)
            .children(reset_question(&self.frame, &hand))
    }
}
