//! What stands around the pages: the rail, the palette, the trail, the side panel beside the map,
//! the banner while live cannot be read, and the strip at the foot.

use gpui::{AnyElement, App, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Banner, BannerTone, Button, ControlSize, Crumb, Icon, NotFound, PaletteCommand, PaletteFilter, PaletteGroup, Rail,
    RailEntry, RailGroup, Shell, ShellPage, StatusItem, StatusLine, StatusTone, TextLink, TextLinkVariant, TopBar,
    icons, place_commands, row, tokens, zone,
};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Flights, Hand};
use crate::flights::{altitude, clock, name_of};
use crate::live;
use crate::prefs::{ColorBy, Source};
use crate::{pages, settings};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Map,
    Flights,
    History,
}

impl Page {
    const ALL: [Self; 3] = [Self::Map, Self::Flights, Self::History];

    fn id(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Flights => "flights",
            Self::History => "history",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Map => "Map",
            Self::Flights => "Flights",
            Self::History => "History",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Map => icons::MAP,
            Self::Flights => icons::PLANE,
            Self::History => icons::HISTORY,
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Map => "Aircraft in the area",
            Self::Flights => "Searched and filtered",
            Self::History => "The last hour played back",
        }
    }
}

impl Flights {
    /// The page the address names, the map at the app's own.
    fn page(&self) -> Option<Page> {
        match self.frame.page() {
            "" => Some(Page::Map),
            name => Page::ALL.into_iter().find(|page| page.id() == name),
        }
    }

    fn places(&self, here: Option<Page>, hand: &Hand) -> [RailGroup; 2] {
        let entry = |id: &'static str, label: &'static str, icon, about: &'static str| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .icon(icon)
                .description(about)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let watch = Page::ALL.map(|page| {
            let entry = entry(page.id(), page.label(), page.icon(), page.about()).active(here == Some(page));
            match page {
                Page::Flights => entry.count(self.feed.airborne()),
                _ => entry,
            }
        });
        let settings = entry("settings", "Settings", icons::SETTINGS, "Source, map, units");
        [RailGroup::new("watch", watch), RailGroup::new("system", [settings])]
    }

    /// What holds the feed or lets it go on: its words and its icon.
    fn turn_running(&self) -> (&'static str, Icon) {
        match self.prefs.running {
            true => ("Pause the feed", icons::PAUSE),
            false => ("Resume the feed", icons::PLAY),
        }
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let (words, icon) = self.turn_running();
        let running = hand.act(|app, _, cx| app.set(|prefs| prefs.running = !prefs.running, cx));
        let running = PaletteCommand::new("running", words, running).icon(icon);
        let words = match self.prefs.color_by {
            ColorBy::Altitude => "Color aircraft by affiliation",
            ColorBy::Affiliation => "Color aircraft by altitude",
        };
        let color = hand.act(|app, _, cx| app.set(|prefs| prefs.color_by = prefs.color_by.other(), cx));
        let color = PaletteCommand::new("color", words, color).icon(icons::PALETTE);
        let follow = self.picked().and_then(|id| self.feed.get(id)).map(|flight| {
            let id = flight.id.clone();
            let turn = match self.follows(&id) {
                true => "Stop following",
                false => "Follow",
            };
            let follow = hand.act(move |app, _, _| app.turn_follow(&id));
            PaletteCommand::new("follow", format!("{turn} {}", name_of(flight)), follow).icon(icons::CROSSHAIR)
        });
        let (words, other) = match self.prefs.source {
            Source::Simulated => ("Use the live feed", Source::Live),
            Source::Live => ("Use the simulated feed", Source::Simulated),
        };
        let source = hand.act(move |app, _, cx| app.set(|prefs| prefs.source = other, cx));
        let source = PaletteCommand::new("source", words, source).icon(icons::RADIO);
        let watch = [Some(running), Some(color), follow, Some(source)];
        let watch = PaletteGroup::new("Watch", watch.into_iter().flatten().collect::<Vec<_>>());

        let flights = self.feed.by_name.iter().map(|at| {
            let flight = &self.feed.flights[*at];
            let id = flight.id.clone();
            let kind = flight.text("aircraftType").unwrap_or_default().to_owned();
            let pick = hand.act(move |app, _, _| app.go(&format!("map/{id}")));
            PaletteCommand::new(format!("flight-{}", flight.id), name_of(flight), pick)
                .icon(icons::PLANE)
                .code(flight.id.clone())
                .hint(altitude(flight, self.prefs.units))
                .keywords([flight.id.to_string(), kind])
        });
        let flights = PaletteGroup::new("Flights", flights.collect::<Vec<_>>());
        [watch]
            .into_iter()
            .chain(place_commands(places, cx))
            .chain([flights])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn top(&self, page: Option<Page>, hand: &Hand) -> TopBar {
        let to_map = |label: &'static str| {
            let map = hand.go("map");
            Crumb::new(label).on_click(move |_, window, cx| map(window, cx))
        };
        let mut trail = vec![to_map("Flight watch")];
        match (page, self.picked()) {
            (Some(Page::Map), Some(id)) => {
                trail.push(to_map("Map"));
                trail.push(match self.feed.get(id) {
                    Some(flight) => Crumb::new(name_of(flight)),
                    None => Crumb::new(id.to_owned()).code(),
                });
            }
            (Some(page), _) => trail.push(Crumb::new(page.label())),
            (None, _) => trail.push(Crumb::new("Not found")),
        }
        let (name, icon) = self.turn_running();
        let running = Button::new("running", if self.prefs.running { "Pause" } else { "Resume" })
            .icon(icon)
            .named(name)
            .ghost()
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, cx| app.set(|prefs| prefs.running = !prefs.running, cx)));
        TopBar::new("top").trail(trail).action(running)
    }

    /// Where the aircraft come from and when they were read, how many fly, and whose data it is.
    fn foot(&self, window: &mut Window, cx: &App) -> StatusLine {
        let time = clock(self.feed.at, &self.prefs, &zone(cx));
        let live = self.feed.source == Source::Live;
        let line = match (self.prefs.running, live) {
            (false, _) => StatusLine::new().note("Paused"),
            (true, true) => StatusLine::new().live().note(format!("Live, read {time}")),
            (true, false) => StatusLine::new().live().note(format!("Simulated, {time}")),
        };
        let line = line.tone(match (self.prefs.running, self.prefs.source) {
            (false, _) => StatusTone::Quiet,
            (true, Source::Live) if !live => StatusTone::Warn,
            (true, _) => StatusTone::Live,
        });
        let airborne = self.feed.airborne();
        let item = |count: usize, label: &'static str| StatusItem::new(count.to_string()).label(label);
        let line = line
            .item(item(airborne, "airborne"))
            .item(item(self.feed.flights.len() - airborne, "on the ground"));
        if !live {
            return line;
        }
        let link = |id: &'static str, words: &'static str, page: &'static str| {
            TextLink::new(id, words).variant(TextLinkVariant::Aside).external(page)
        };
        let t = tokens(window, cx);
        let owner = row()
            .gap(px(6.0))
            .child(div().text_color(t.color("muted-foreground")).child("data"))
            .child(link("owner", "adsb.lol", live::PAGE))
            .child(link("license", "ODbL", live::LICENSE));
        line.child(owner)
    }

    /// Why live cannot be read, over the page, while it was chosen.
    fn banner(&self, hand: &Hand) -> Option<Banner> {
        let live = self.prefs.source == Source::Live;
        let why = self.feed.fallback.as_ref().filter(|_| live)?;
        let button = |id: &'static str, label: &'static str| Button::new(id, label).outline().size(ControlSize::Sm);
        let simulated = hand.press(|app, _, cx| app.set(|prefs| prefs.source = Source::Simulated, cx));
        let words = format!("The live feed cannot be read, so the simulation is shown. {why}");
        Some(
            Banner::new("live", words)
                .tone(BannerTone::Warning)
                .action(button("retry", "Retry").on_click(hand.press(|app, _, cx| app.retry(cx))))
                .action(button("simulated", "Use simulated").on_click(simulated)),
        )
    }

    /// Opens what the page shown keeps, and drops what the others kept.
    fn open(&mut self, page: Option<Page>, window: &mut Window, cx: &mut Context<Self>) {
        if page == Some(Page::Map) {
            pages::map::open(self, window, cx);
        } else {
            (self.map, self.tab) = (None, Default::default());
        }
        if page == Some(Page::Flights) {
            self.list.get_or_insert_with(|| pages::flights::List::new(window, cx));
        } else {
            self.list = None;
        }
        if page == Some(Page::History) {
            pages::history::open(self, cx);
        } else {
            self.history = None;
        }
    }
}

impl Render for Flights {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let page = self.page();
        self.open(page, window, cx);
        let drawn: AnyElement = match page {
            Some(Page::Map) => pages::map::draw(self, &hand, window, cx).into_any_element(),
            Some(Page::Flights) => pages::flights::draw(self, &hand, cx).into_any_element(),
            Some(Page::History) => pages::history::draw(self, &hand, window, cx).into_any_element(),
            None => {
                let address = format!("#/{}", self.frame.path.join("/"));
                let home = hand.press(|app, _, _| app.go(""));
                let missing = NotFound::new("missing", address).on_home(home);
                ShellPage::new().child(missing).into_any_element()
            }
        };
        let places = self.places(page, &hand);
        let commands = self.commands(&places, &hand, cx);
        let (home, account) = (hand.go("map"), hand.clone());
        let rail = Rail::new("rail", "Flight watch", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "margaret", &account));
        let mut shell = Shell::new("flights")
            .rail(rail)
            .top(self.top(page, &hand))
            .foot(self.foot(window, cx))
            .route(SharedString::from(self.frame.path.join("/")))
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms));
        if let Some(banner) = self.banner(&hand) {
            shell = shell.banner(banner);
        }
        if page == Some(Page::Map) {
            shell = shell.panel(pages::panel::draw(self, &hand, cx));
        }
        let section = self.frame.settings.clone();
        div()
            .size_full()
            .child(shell.child(drawn))
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(reset_question(&self.frame, &hand))
    }
}
