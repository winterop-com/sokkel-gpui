//! What a person does with the watch, pressed and typed in a window. The live feed is answered from
//! here: nothing asks the network.

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use flights::prefs::{Prefs, Source};
use flights::{Flights, flights::name_of};
use gpui::http_client::http::HeaderValue;
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url};
use gpui::{Entity, point, px};
use sokkel_gpui::set_now;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

type Answer = Pin<Box<dyn Future<Output = gpui::Result<Response<AsyncBody>>> + Send>>;

/// Answers every read with the status and the body it holds, and keeps what it was asked.
struct Canned {
    says: Mutex<(u16, &'static str)>,
    asked: Mutex<Vec<String>>,
}

impl HttpClient for Canned {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(&self, request: Request<AsyncBody>) -> Answer {
        let headers = request.headers().iter();
        let headers = headers.map(|(name, value)| format!(" {name}={}", value.to_str().expect("text")));
        let asked = format!("{}{}", request.uri(), headers.collect::<String>());
        self.asked.lock().expect("a log").push(asked);
        let (status, body) = *self.says.lock().expect("an answer");
        Box::pin(async move {
            let answer = Response::builder().status(status);
            Ok(answer
                .header("X-RateLimit-Remaining", "412")
                .body(body.to_owned().into())?)
        })
    }
}

/// Two aircraft of no airline that is.
const LIVE: &str = r#"{"ac": [
    {"hex": "f2ffa1", "flight": "EXA12 ", "lat": 60.1, "lon": 5.3, "alt_baro": 31000, "gs": 440, "track": 180, "t": "A20N"},
    {"hex": "f2ffa2", "flight": "EXA34 ", "lat": 60.3, "lon": 5.2, "alt_baro": "ground", "gs": 0, "t": "DH8D"}
]}"#;

struct Desk {
    stage: Stage,
    app: Entity<Flights>,
    client: Arc<Canned>,
}

impl Desk {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Flights>((1440.0, 1000.0), false, false, NOW, path);
        let client = Arc::new(Canned {
            says: Mutex::new((200, LIVE)),
            asked: Mutex::default(),
        });
        let canned = client.clone();
        stage.update(|_, cx| cx.set_http_client(canned));
        stage.activate();
        Self { stage, app, client }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Flights) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    /// The clock at `seconds` after the start, and the app told of it.
    fn later(&mut self, seconds: i64) {
        let app = self.app.clone();
        self.stage.update(|window, cx| {
            set_now(Some(NOW + seconds * 1000), cx);
            app.update(cx, |app, cx| app.tick(window, cx));
        });
        self.stage.settle();
    }

    fn path(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn asked(&self) -> Vec<String> {
        self.client.asked.lock().expect("a log").clone()
    }

    fn answers(&self, status: u16, body: &'static str) {
        *self.client.says.lock().expect("an answer") = (status, body);
    }

    /// Runs the palette's best command for what is typed.
    fn command(&mut self, typed: &str) {
        self.stage.keys("cmd-k");
        self.stage.type_text(typed);
        self.stage.keys("enter");
    }
}

fn a_flight_is_picked_and_followed() {
    let mut desk = Desk::at("map");
    let count = desk.read(|app| app.feed.flights.len());
    let tab = desk
        .stage
        .names()
        .into_iter()
        .find(|(name, _)| name.starts_with("In view ("));
    let (tab, _) = tab.expect("the tab of what is in view");
    let in_view: usize = tab["In view (".len()..tab.len() - 1].parse().expect("a count");
    assert!(in_view > 0 && in_view <= count);
    desk.stage.click(&tab);
    desk.stage.click("TDV1007");
    assert_eq!(desk.path(), "map/f2e2f5");
    desk.stage.click("Follow");
    assert_eq!(desk.read(|app| app.followed.clone()).as_deref(), Some("f2e2f5"));
    desk.stage.click("Flights");
    desk.stage.click("Map");
    assert!(desk.read(|app| app.followed.is_some()), "kept from page to page");
    put(&mut desk.stage, &desk.app, |app| app.go("map/f2e2f5"));
    desk.command("stop following");
    assert_eq!(desk.read(|app| app.followed.clone()), None);
}

fn a_press_on_the_map_picks_and_lets_go() {
    let mut desk = Desk::at("map");
    let aircraft = desk.stage.find("TDV5205").center();
    desk.stage.press_at(aircraft, 1);
    let picked = desk.path();
    assert!(picked.starts_with("map/"));
    let nothing = desk.stage.find("Altitude").origin - point(px(40.0), px(0.0));
    desk.stage.press_at(nothing, 1);
    assert_eq!(desk.path(), "map", "a press beside every aircraft lets go");
}

fn a_row_opens_its_flight_on_the_map() {
    let mut desk = Desk::at("flights");
    desk.stage.click("Search by callsign or address");
    desk.stage.type_text("F2E2F5");
    desk.stage.click("TDV1007");
    assert_eq!(desk.path(), "map/f2e2f5");
    put(&mut desk.stage, &desk.app, |app| app.go("flights"));
    let list = desk.read(|app| app.list.as_ref().map(|list| list.search.clone()));
    let search = list.expect("the page's own");
    let typed = desk.stage.update(|_, cx| search.read(cx).value().to_string());
    assert_eq!(typed, "", "another visit begins anew");
}

fn the_palette_goes_to_a_flight() {
    let mut desk = Desk::at("history");
    let last = desk.read(|app| {
        app.feed
            .flights
            .last()
            .map(|flight| (flight.id.clone(), name_of(flight)))
    });
    let (id, name) = last.expect("a flight");
    desk.command(&name);
    assert_eq!(desk.path(), format!("map/{id}"));
}

fn a_pause_holds_every_aircraft() {
    let mut desk = Desk::at("flights");
    desk.stage.click("Pause the feed");
    desk.later(60);
    assert_eq!(desk.read(|app| app.feed.at), NOW);
    desk.stage.click("Resume the feed");
    assert_eq!(desk.read(|app| app.feed.at), NOW + 60_000);
}

fn history_goes_on_while_the_feed_is_held() {
    let mut desk = Desk::at("history");
    desk.stage.click("Pause the feed");
    desk.later(60);
    assert_eq!(desk.read(|app| app.feed.at), NOW);
    put(&mut desk.stage, &desk.app, |app| {
        if let Some(history) = &mut app.history {
            history.shown_at = Some(NOW - 1_234_000);
        }
    });
    assert!(desk.read(|app| app.history.as_ref().is_some_and(|history| history.shown_at.is_some())));
    desk.stage.click("Flights");
    desk.stage.click("History");
    assert!(desk.read(|app| app.history.as_ref().is_some_and(|history| history.shown_at.is_none())));
}

fn live_is_read_once_it_is_chosen() {
    let mut desk = Desk::at("map");
    desk.later(60);
    assert_eq!(desk.asked(), Vec::<String>::new(), "the simulation asks nobody");
    put(&mut desk.stage, &desk.app, |app| app.go("settings/source"));
    desk.stage.click("Live");
    let asked = desk.asked();
    assert_eq!(asked.len(), 1);
    // the region's middle and the widest circle, a kind of answer and a general name, and nothing else
    let mut said: Vec<&str> = asked[0].split(' ').collect();
    said.sort_unstable();
    assert_eq!(said[0], "accept=application/json");
    assert!(said[1].starts_with("https://api.adsb.lol/v2/point/") && said[1].ends_with("/250"));
    assert_eq!(said[2..], ["user-agent=flight-watch"]);
    assert_eq!(
        desk.read(|app| (app.feed.source, app.feed.flights.len())),
        (Source::Live, 2)
    );
    assert_eq!(desk.read(|app| app.feed.remaining), Some(412));
    desk.later(62);
    desk.later(89);
    assert_eq!(desk.asked().len(), 1);
    desk.later(90);
    assert_eq!(desk.asked().len(), 2, "every thirty seconds");
}

fn a_live_feed_that_fails_says_why() {
    let mut desk = Desk::at("flights");
    desk.answers(429, "");
    desk.command("use the live feed");
    let why = "adsb.lol says this user has made too many reads today.";
    assert_eq!(desk.read(|app| app.feed.fallback.clone()).as_deref(), Some(why));
    assert_eq!(
        desk.read(|app| (app.feed.source, app.feed.flights.len())),
        (Source::Simulated, 41)
    );
    desk.answers(200, LIVE);
    desk.stage.click("Retry");
    assert_eq!(desk.asked().len(), 1, "never twice within ten seconds");
    desk.later(10);
    assert_eq!(desk.asked().len(), 2);
    assert_eq!(
        desk.read(|app| (app.feed.source, app.feed.fallback.clone())),
        (Source::Live, None)
    );
    assert!(!desk.stage.has("Retry"));
    desk.answers(200, "{}");
    desk.later(40);
    desk.stage.click("Use simulated");
    assert_eq!(
        desk.read(|app| (app.prefs.source, app.feed.fallback.clone())),
        (Source::Simulated, None)
    );
    desk.later(120);
    assert_eq!(desk.asked().len(), 3, "and asks no more");
}

fn a_section_goes_back_alone() {
    let mut desk = Desk::at("settings/units");
    desk.stage.click("m, km/h, km");
    put(&mut desk.stage, &desk.app, |app| app.prefs.trail = 10);
    desk.stage.click("Reset to defaults");
    let last = desk.stage.names().into_iter().rfind(|(name, _)| name == "Reset");
    desk.stage.press_at(last.expect("the answer").1.center(), 1);
    let ten = Prefs {
        trail: 10,
        ..Prefs::default()
    };
    assert_eq!(desk.read(|app| app.prefs.clone()), ten);
}

fn what_is_kept_comes_back() {
    let mut desk = Desk::at("map");
    put(&mut desk.stage, &desk.app, |app| app.prefs.labels = false);
    let kept = desk.read(|app| app.kept());
    let mut next = Desk::at("map");
    let app = next.app.clone();
    next.stage.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.restore(kept, window, cx);
            assert!(!app.prefs.labels);
            app.reset(window, cx);
        });
    });
    assert_eq!(next.read(|app| app.prefs.clone()), Prefs::default());
}

fn main() {
    run(&[
        ("a flight is picked and followed", a_flight_is_picked_and_followed),
        (
            "a press on the map picks and lets go",
            a_press_on_the_map_picks_and_lets_go,
        ),
        ("a row opens its flight on the map", a_row_opens_its_flight_on_the_map),
        ("the palette goes to a flight", the_palette_goes_to_a_flight),
        ("a pause holds every aircraft", a_pause_holds_every_aircraft),
        (
            "history goes on while the feed is held",
            history_goes_on_while_the_feed_is_held,
        ),
        ("live is read once it is chosen", live_is_read_once_it_is_chosen),
        ("a live feed that fails says why", a_live_feed_that_fails_says_why),
        ("a section goes back alone", a_section_goes_back_alone),
        ("what is kept comes back", what_is_kept_comes_back),
    ]);
}
