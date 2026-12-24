//! What stands around the pages: the rail, the palette, the trail, the hosts' panel beside the map,
//! the timeline that looks back and the strip at the foot.

use std::time::Duration;

use gpui::{App, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, Crumb, Empty, Icon, IconButton, PaletteCommand, PaletteGroup, Rail, RailEntry, RailGroup,
    Shell, ShellPage, StatusItem, StatusLine, TopBar, icons, place_commands, zone,
};
use sokkel_gpui_media::PlaybackTimeline;
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Hand, Network};
use crate::format::{clock, rate};
use crate::model::ColorBy;
use crate::{pages, settings};

/// How many bars the timeline's strip draws over the history.
const BINS: usize = 90;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Map,
    Connections,
    Traffic,
    Alerts,
}

impl Page {
    const ALL: [Self; 4] = [Self::Map, Self::Connections, Self::Traffic, Self::Alerts];

    fn id(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Connections => "connections",
            Self::Traffic => "traffic",
            Self::Alerts => "alerts",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Map => "Map",
            Self::Connections => "Connections",
            Self::Traffic => "Traffic",
            Self::Alerts => "Alerts",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Map => icons::GLOBE_2,
            Self::Connections => icons::TABLE_PROPERTIES,
            Self::Traffic => icons::ACTIVITY,
            Self::Alerts => icons::BELL_RING,
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Connections => &["table", "sockets", "processes"],
            Self::Traffic => &["rates", "chart"],
            Self::Map | Self::Alerts => &[],
        }
    }
}

impl Network {
    /// The page the address names, the map at the app's own.
    fn page(&self) -> Option<Page> {
        match self.frame.page() {
            "" => Some(Page::Map),
            name => Page::ALL.into_iter().find(|page| page.id() == name),
        }
    }

    fn places(&self, here: Option<Page>, hand: &Hand) -> [RailGroup; 2] {
        let entry = |id: &'static str, label: &'static str, icon| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .icon(icon)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let watch = Page::ALL.map(|page| {
            let entry = entry(page.id(), page.label(), page.icon())
                .active(here == Some(page))
                .keywords(page.keywords().iter().copied());
            match page {
                Page::Alerts => entry.count(self.open_alerts()),
                _ => entry,
            }
        });
        let settings = entry("settings", "Settings", icons::SETTINGS_2);
        [
            RailGroup::new("watch", watch).title("Watch"),
            RailGroup::new("system", [settings]).title("System"),
        ]
    }

    /// What follows or holds the machine: its words and its icon.
    fn turn_live(&self) -> (&'static str, Icon) {
        match self.prefs.live {
            true => ("Pause the watch", icons::PAUSE),
            false => ("Follow live", icons::PLAY),
        }
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let (words, icon) = self.turn_live();
        let live = PaletteCommand::new("live", words, hand.act(|app, _, cx| app.set_live(!app.prefs.live, cx)))
            .icon(icon)
            .keywords(["live", "stream", "pause"]);
        let back = self.shown_at.map(|_| {
            let back = hand.act(|app, _, _| app.shown_at = None);
            PaletteCommand::new("back-to-live", "Back to live", back).icon(icons::PLAY)
        });
        let (words, other) = match self.prefs.color_by {
            ColorBy::State => ("Color the map by process", ColorBy::Process),
            ColorBy::Process => ("Color the map by state", ColorBy::State),
        };
        let color = hand.act(move |app, _, _| app.prefs.color_by = other);
        let color = PaletteCommand::new("color-by", words, color).icon(icons::GLOBE_2);
        let watch = [Some(live), back, Some(color)].into_iter().flatten();
        place_commands(places, cx)
            .into_iter()
            .chain([PaletteGroup::new("Watch", watch.collect::<Vec<_>>()).rank(5)])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn top(&self, page: Option<Page>, hand: &Hand) -> TopBar {
        let home = hand.go("");
        let home = Crumb::new("Tidevann").on_click(move |_, window, cx| home(window, cx));
        let here = page.map(|page| Crumb::new(page.label()));
        let (words, icon) = self.turn_live();
        let live = IconButton::new("live", icon, words)
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, cx| app.set_live(!app.prefs.live, cx)));
        TopBar::new("top")
            .trail([Some(home), here].into_iter().flatten())
            .action(live)
    }

    /// Where the readings come from, when the last one came, and how busy the machine is.
    fn foot(&self, cx: &App) -> StatusLine {
        let (zone, last) = (zone(cx), self.watch.at());
        let line = match (self.shown_at, self.prefs.live) {
            (Some(at), _) => StatusLine::new().note(format!("Looking back at {}", clock(at, &zone))),
            (None, true) => {
                let last = clock(last, &zone);
                StatusLine::new()
                    .live()
                    .note(format!("Live from the simulated machine, last read at {last}"))
            }
            (None, false) => StatusLine::new().note(format!("Paused at {}", clock(last, &zone))),
        };
        let shown = self.shown();
        let item = |value: String, label: &'static str| StatusItem::new(value).label(label);
        line.item(item(shown.connections.len().to_string(), "connections"))
            .item(item(shown.remotes.len().to_string(), "hosts"))
            .item(item(rate(shown.rate.received), "in"))
            .item(item(rate(shown.rate.sent), "out"))
    }

    fn timeline(&self, hand: &Hand) -> PlaybackTimeline {
        PlaybackTimeline::new("timeline", self.watch.from(), self.watch.at())
            .label("Network watch")
            .value(self.shown_at)
            .rate(10.0)
            .step(Duration::from_secs(10))
            .activity(self.watch.activity(BINS))
            .on_change(hand.hear(|app, at: &Option<i64>, _, _| app.shown_at = *at))
    }

    fn nowhere(&self, hand: &Hand) -> Empty {
        let address = self.frame.path.join("/");
        let map = Button::new("map", "Open the map")
            .outline()
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, _| app.go("map")));
        Empty::new("none", "Nothing at this address")
            .description(format!("There is no page at #/{address}."))
            .action(map)
    }
}

impl Render for Network {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let page = self.page();
        if page == Some(Page::Map) {
            pages::map::open(self, cx);
        } else {
            self.map = None;
        }
        let drawn = match page {
            Some(Page::Map) => pages::map::draw(self, &hand, window, cx),
            Some(Page::Connections) => pages::connections::draw(self, &hand),
            Some(Page::Traffic) => pages::traffic::draw(self, &hand, cx),
            Some(Page::Alerts) => pages::alerts::draw(self, &hand, cx),
            None => ShellPage::new().fill().child(self.nowhere(&hand)),
        };
        let places = self.places(page, &hand);
        let commands = self.commands(&places, &hand, cx);
        let (home, account) = (hand.go(""), hand.clone());
        let rail = Rail::new("rail", "Tidevann", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account).local());
        let mut shell = Shell::new("network")
            .rail(rail)
            .top(self.top(page, &hand))
            .foot(self.foot(cx))
            .route(SharedString::from(self.frame.path.join("/")))
            .commands(commands);
        if page == Some(Page::Map) {
            shell = shell.panel(pages::host::panel(self, &hand));
        }
        if matches!(page, Some(Page::Map | Page::Connections | Page::Traffic)) {
            shell = shell.bottom(self.timeline(&hand));
        }
        let section = self.frame.settings.clone();
        div()
            .size_full()
            .child(shell.child(drawn))
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(settings::question(self, &hand))
            .children(reset_question(&self.frame, &hand))
    }
}
