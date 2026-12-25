//! The app: the rail of its stations, the status line that ticks with the clock, the page the
//! address names, and a station's wall in place of it all.

use gpui::{Context, Entity, Render, SharedString, Window, prelude::*, px};
use serde::{Deserialize, Serialize};
use sokkel_gpui::dates::clock_time;
use sokkel_gpui::{
    Crumb, InputState, NotFound, PaletteCommand, PaletteFilter, PaletteGroup, Rail, RailEntry, RailGroup, Shell,
    ShellPage, StatusItem, StatusLine, StatusTone, TopBar, col, icons, now, place_commands, tokens, zone,
};
use tidevann_shared::{Demo, Frame, MARK, account_menu, demo_commands, reset_question};

use crate::network::{Notice, STATIONS, minute_of, notices, station_id, station_of};
use crate::{pages, settings};

pub type Hand = tidevann_shared::Hand<Departures>;

/// How the boards are drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Each departure shows the stops it calls at.
    pub via: bool,
    /// A board's head says its title once more, in Norwegian.
    pub two_languages: bool,
    /// How many departures a board shows.
    pub rows: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            via: true,
            two_languages: true,
            rows: 12,
        }
    }
}

pub struct Departures {
    pub frame: Frame,
    pub settings: Settings,
    /// Which notices show: `ongoing` or `planned`.
    pub shown: SharedString,
    pub search: Entity<InputState>,
}

impl Demo for Departures {
    const NAME: &'static str = "departures";
    /// Contrast is for a screen read from across a hall.
    const THEMES: &'static [&'static str] = &["tidevann", "contrast", "steel", "paper"];
    type Kept = Settings;

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            frame: Frame::new(settings::BOARDS, window, cx),
            settings: Settings::default(),
            shown: "ongoing".into(),
            search: Frame::input(window, cx),
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Settings {
        self.settings.clone()
    }

    fn restore(&mut self, kept: Settings, _: &mut Window, _: &mut Context<Self>) {
        self.settings = kept;
    }

    fn tick(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        if section == settings::BOARDS {
            self.settings = Settings::default();
        }
    }
}

/// What the address names.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Station(&'static str),
    Wall(&'static str),
    Traffic,
    Lines,
}

impl Place {
    fn of(path: &[String]) -> Option<Self> {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        match path.as_slice() {
            [] | ["stations"] => Some(Self::Station(STATIONS[0])),
            ["stations", id] => station_of(id).map(Self::Station),
            ["stations", id, "wall", ..] => station_of(id).map(Self::Wall),
            ["traffic"] | ["traffic", _] | ["traffic", _, "wall", ..] => Some(Self::Traffic),
            ["lines"] | ["lines", _] | ["lines", _, "wall", ..] => Some(Self::Lines),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Station(name) | Self::Wall(name) => name,
            Self::Traffic => "Traffic",
            Self::Lines => "Lines",
        }
    }
}

fn places(shown: Option<Place>, affecting: usize, hand: &Hand) -> [RailGroup; 3] {
    let entry = |id: String, label: &'static str, icon, path: String| {
        RailEntry::new(id, label)
            .icon(icon)
            .on_go(hand.press(move |app, _, _| app.go(&path)))
    };
    let page = |id: &'static str, label, icon, words: &'static str, place| {
        entry(id.into(), label, icon, id.into())
            .description(words)
            .active(place == shown && shown.is_some())
    };
    let traffic = page(
        "traffic",
        "Traffic",
        icons::MEGAPHONE,
        "Incidents and work",
        Some(Place::Traffic),
    );
    let traffic = if affecting > 0 {
        traffic.count(affecting)
    } else {
        traffic
    };
    let lines = page("lines", "Lines", icons::ROUTE, "Where each runs", Some(Place::Lines));
    let stations = STATIONS.map(|name| {
        let id = station_id(name);
        entry(
            format!("station-{id}"),
            name,
            icons::TRAIN_FRONT,
            format!("stations/{id}"),
        )
        .active(shown == Some(Place::Station(name)))
    });
    let settings = page("settings", "Settings", icons::SETTINGS, "Boards, look", None);
    [
        RailGroup::new("travel", [traffic, lines]),
        RailGroup::new("stations", stations).title("Stations"),
        RailGroup::new("system", [settings]),
    ]
}

impl Render for Departures {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let place = Place::of(&self.frame.path);
        let page = match place {
            Some(Place::Wall(station)) => pages::board::wall(self, station, &hand, cx).into_any_element(),
            place => self.shell(place, &hand, window, cx).into_any_element(),
        };
        let section = self.frame.settings.clone();
        gpui::div()
            .size_full()
            .child(page)
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(reset_question(&self.frame, &hand))
    }
}

impl Departures {
    fn shell(&self, place: Option<Place>, hand: &Hand, window: &Window, cx: &mut Context<Self>) -> Shell {
        let (now, zone) = (now(cx), zone(cx));
        let minute = minute_of(now);
        let troubles = |notice: &&Notice| notice.troubles(minute, &zone);
        let affecting = notices(minute, &zone).iter().filter(troubles).count();
        let rows = places(place, affecting, hand);

        let wall = match place {
            Some(Place::Station(name)) => {
                let open = hand.go(format!("stations/{}/wall", station_id(name)));
                let command = PaletteCommand::new("wall", format!("Show {name} on a wall"), open);
                Some(PaletteGroup::new("Board", [command.icon(icons::MONITOR_PLAY)]))
            }
            _ => None,
        };
        let commands = wall.into_iter().chain(place_commands(&rows, cx));
        let commands: Vec<PaletteGroup> = commands.chain(demo_commands(hand, cx)).collect();

        let home = || hand.press(|app, _, _| app.go("stations/harbor"));
        let account = hand.clone();
        let rail = Rail::new("rail", "Departures", rows)
            .mark(MARK.size(px(16.0)))
            .on_home(home())
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account));
        let label = place.map_or("Not found", Place::label);
        let trail = [Crumb::new("Departures").on_click(home()), Crumb::new(label)];
        let foot = StatusLine::new()
            .note(format!("Live {}", clock_time(now, &zone)))
            .tone(StatusTone::Live)
            .live()
            .item(StatusItem::new(affecting.to_string()).label("disruptions"));
        let body = col().w_full().gap(tokens(window, cx).density("section-gap"));
        let page = match place {
            Some(Place::Station(name) | Place::Wall(name)) => {
                ShellPage::new().child(body.children(pages::board::draw(self, name, hand, cx)))
            }
            Some(Place::Traffic) => ShellPage::new().child(body.children(pages::traffic::draw(self, hand, cx))),
            Some(Place::Lines) => {
                let lines = pages::lines::draw(minute, &zone, hand);
                // the table takes the page's height and scrolls inside it
                ShellPage::new().fill().child(body.flex_1().min_h_0().children(lines))
            }
            None => {
                let address = format!("#/{}", self.frame.path.join("/"));
                ShellPage::new().child(NotFound::new("missing", address).on_home(home()))
            }
        };
        Shell::new("departures")
            .rail(rail)
            .top(TopBar::new("top").trail(trail))
            .foot(foot)
            .route(self.frame.path.join("/"))
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms))
            .child(page)
    }
}
