//! The app around its pages: the rail, the bell, the palette, the status line, and the tour.

use gpui::{Context, IntoElement, Render, SharedString, Window, div, prelude::*};
use sokkel_gpui::{
    CountTone, Crumb, DialogClose, NotFound, Notice, NotificationInbox, PaletteCommand, PaletteFilter, PaletteGroup,
    Rail, RailEntry, RailGroup, Shell, ShellPage, Side, StatusItem, StatusLine, StatusTone, TopBar, Tour, TourStep,
    icons, place_commands, tour_target,
};
use tidevann_shared::{Demo as _, account_menu, demo_commands, reset_question};

use crate::app::{Cameras, Hand, Page};
use crate::data::{ME, State};
use crate::format::Clock;
use crate::pages;
use crate::settings;
use crate::sim::world::{CAMERAS, name_of};

/// How many of the newest alerts the bell lists.
const TOLD: usize = 30;

/// The camera the tour points at in the rail.
const SHOWN: &str = "harbor-quay";

fn tour() -> [TourStep; 4] {
    [
        TourStep::new(
            "The camera watch",
            "Six cameras round harbor, juniper and larkspur. Their pictures are drawn live in the page, and a finder \
             boxes what it sees in them.",
        ),
        TourStep::new(
            "The wall",
            "Every camera at once, each with its state and how many things it sees. Press the button in a camera’s \
             corner to take it large with its boxes drawn.",
        )
        .target("wall")
        .side(Side::Top),
        TourStep::new(
            "Alerts",
            "A zone that something enters, or a line it crosses, raises an alert here. Press one to see that moment \
             again.",
        )
        .target("bell")
        .side(Side::Bottom),
        TourStep::new(
            "One camera",
            "Open a camera to turn it, follow a box, draw its zones and review its last half hour.",
        )
        .target(SHOWN)
        .side(Side::Right),
    ]
}

impl Cameras {
    fn places(&self, page: Page, hand: &Hand) -> [RailGroup; 3] {
        let entry = |id: &str, path: String, label: &'static str, says: &'static str, icon, active| {
            let go = hand.go(path);
            RailEntry::new(id.to_owned(), label)
                .description(says)
                .icon(icon)
                .active(active)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let place = |id: &str, label, says, icon, active| entry(id, id.to_owned(), label, says, icon, active);
        let (wall, sightings) = (matches!(page, Page::Wall), matches!(page, Page::Sightings));
        let (alerts, zones) = (matches!(page, Page::Alerts), matches!(page, Page::Zones));
        let here = match page {
            Page::Camera(camera) | Page::Review(camera) => Some(camera.id),
            _ => None,
        };
        let cameras = CAMERAS.iter().map(|camera| {
            let says = self.watch.state_of(camera.id).map_or("", State::word);
            let path = format!("cameras/{}", camera.id);
            let active = here == Some(camera.id);
            let id = format!("camera-{}", camera.id);
            let entry = entry(&id, path, camera.name, says, icons::VIDEO, active);
            if camera.id == SHOWN {
                entry.tour_target(SHOWN)
            } else {
                entry
            }
        });
        [
            RailGroup::new(
                "watch",
                [
                    place("wall", "Wall", "Every camera at once", icons::GRID_2X2, wall),
                    place(
                        "sightings",
                        "Sightings",
                        "What the finder saw",
                        icons::IMAGES,
                        sightings,
                    ),
                    place("alerts", "Alerts", "What the zones raised", icons::BELL_RING, alerts)
                        .count(self.watch.open_alerts())
                        .count_tone(CountTone::Critical),
                    place("zones", "Zones", "Where the finder watches", icons::SPLINE, zones),
                ],
            ),
            RailGroup::new("cameras", cameras.collect::<Vec<_>>()).title("Cameras"),
            RailGroup::new(
                "system",
                [place(
                    "settings",
                    "Settings",
                    "Finder, alerts, look",
                    icons::SETTINGS,
                    false,
                )],
            ),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &gpui::App) -> Vec<PaletteGroup> {
        let tour = hand.act(|app, _, _| app.touring = true);
        let tour = PaletteCommand::new("tour", "Take the tour", tour).icon(icons::COMPASS);
        let take = (self.watch.open_alerts() > 0).then(|| {
            let take = hand.act(|app, _, _| app.watch.take_all());
            PaletteCommand::new("take-all", "Take every open alert", take).icon(icons::BELL_RING)
        });
        let reviewed = CAMERAS.iter().filter(|camera| {
            let row = self.watch.cameras.get(camera.id);
            row.is_some_and(|row| row.recording_since.is_some())
        });
        let reviews = reviewed.map(|camera| {
            let go = hand.go(format!("cameras/{}/review", camera.id));
            let label = format!("Review {}", camera.name);
            PaletteCommand::new(format!("review-{}", camera.id), label, go).icon(icons::VIDEO)
        });
        let places = place_commands(places, cx).into_iter().map(|group| group.title("Go to"));
        [PaletteGroup::new("Watch", [tour].into_iter().chain(take)).rank(1)]
            .into_iter()
            .chain(places)
            .chain([PaletteGroup::new("Review", reviews.collect::<Vec<_>>())])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn trail(page: Page, hand: &Hand) -> Vec<Crumb> {
        let up = |label: &'static str, path: String| {
            let go = hand.go(path);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let mut trail = vec![up("Camera watch", "wall".to_owned())];
        match page {
            Page::Wall => trail.push(Crumb::new("Wall")),
            Page::Sightings => trail.push(Crumb::new("Sightings")),
            Page::Alerts => trail.push(Crumb::new("Alerts")),
            Page::Zones => trail.push(Crumb::new("Zones")),
            Page::Nowhere => trail.push(Crumb::new("Not found")),
            Page::Camera(camera) => trail.push(Crumb::new(camera.name)),
            Page::Review(camera) => {
                trail.push(up(camera.name, format!("cameras/{}", camera.id)));
                trail.push(Crumb::new("Review"));
            }
        }
        trail
    }

    fn bell(&self, hand: &Hand, clock: &Clock) -> impl IntoElement + use<> {
        let notices = self.watch.newest().into_iter().take(TOLD).map(|alert| {
            Notice::new(alert.id.clone(), alert.title(), clock.ago(alert.at))
                .line(name_of(&alert.camera).to_owned())
                .tone(alert.tone.status())
                .unread(!alert.read)
        });
        let open = hand.hear(|app, id: &SharedString, _, _| {
            if let Some(alert) = app.watch.alerts.get(id).cloned() {
                app.inbox = false;
                app.watch.read(id);
                app.review_alert(&alert);
            }
        });
        let inbox = NotificationInbox::new("inbox", notices.collect::<Vec<_>>())
            .open(self.inbox)
            .on_open_change(hand.hear(|app, open: &bool, _, _| app.inbox = *open))
            .on_open(open)
            .on_mark_all_read(hand.press(|app, _, _| app.watch.read_all()));
        div().relative().child(inbox).child(tour_target("bell"))
    }

    fn foot(&self, clock: &Clock) -> StatusLine {
        let rows = self.watch.cameras.rows();
        let sending = rows.iter().filter(|row| row.state.sends()).count();
        let recording = rows.iter().filter(|row| row.state == State::Recording).count();
        let line = StatusLine::new()
            .live()
            .tone(StatusTone::Live)
            .note(format!("Live {}", clock.time(clock.now)))
            .item(StatusItem::new(format!("{sending} of {}", CAMERAS.len())).label("sending"))
            .item(StatusItem::new(recording.to_string()).label("recording"))
            .item(StatusItem::new(self.watch.open_alerts().to_string()).label("open alerts"));
        match &self.focused {
            Some(camera) => line.item(StatusItem::new(name_of(camera).to_owned()).label("on the wall")),
            None => line,
        }
    }
}

impl Render for Cameras {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let clock = Clock::read(cx);
        let page = self.page();
        let places = self.places(page, &hand);
        let commands = self.commands(&places, &hand, cx);
        let route = self.frame.path.join("/");

        let content = match page {
            Page::Wall => ShellPage::new().children(pages::wall::draw(self, &hand, window, cx)),
            Page::Camera(camera) => ShellPage::new().children(pages::camera::draw(self, camera, &hand, window, cx)),
            Page::Review(camera) => ShellPage::new().children(pages::review::draw(self, camera, &hand, window, cx)),
            Page::Sightings => ShellPage::new().children(pages::sightings::draw(self, &hand, window, cx)),
            Page::Alerts => ShellPage::new().fill().children(pages::alerts::draw(self, &hand, cx)),
            Page::Zones => ShellPage::new().fill().children(pages::zones::draw(self, &hand)),
            Page::Nowhere => {
                let home = hand.press(|app, _, _| app.go("wall"));
                ShellPage::new().child(NotFound::new("missing", format!("#/{route}")).on_home(home))
            }
        };
        let panel = match page {
            Page::Camera(camera) => Some(pages::panel::draw(self, camera, &hand, window, cx)),
            _ => None,
        };

        let (home, account) = (hand.go("wall"), hand.clone());
        let rail = Rail::new("rail", "Camera watch", places)
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, ME, &account));
        let mut shell = Shell::new("cameras")
            .rail(rail)
            .top(
                TopBar::new("top")
                    .trail(Self::trail(page, &hand))
                    .action(self.bell(&hand, &clock)),
            )
            .foot(self.foot(&clock))
            .route(route)
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms));
        if let Some(panel) = panel {
            shell = shell.panel(panel);
        }
        let section = self.frame.settings.clone();
        // the tour waits while the settings are open
        let tour = (self.touring && section.is_none())
            .then(|| Tour::new("tour", tour()).on_close(hand.hear(|app, _: &DialogClose, _, _| app.end_tour())));
        div()
            .size_full()
            .child(shell.child(content))
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(tour)
            .children(reset_question(&self.frame, &hand))
    }
}
