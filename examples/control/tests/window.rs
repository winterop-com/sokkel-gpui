//! What a person does with the site, pressed and typed in its windows. The live sources are
//! answered from here: nothing asks the network.

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use control::Control;
use control::site::Site;
use gpui::http_client::http::HeaderValue;
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url};
use gpui::{App, AppContext as _, Entity};
use sokkel_gpui::set_now;
use sokkel_gpui_testkit::run;
use sokkel_gpui_tracking::{CheckStatus, SourceMode};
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
                .header("Last-Modified", "Wed, 18 Nov 2026 08:40:11 GMT")
                .body(body.to_owned().into())?)
        })
    }
}

/// One earthquake that never was, an hour before the demo's start.
const QUAKES: &str = r#"{"type": "FeatureCollection", "features": [{
    "id": "ex2026", "properties": {"mag": 5.6, "title": "M 5.6 - example ridge", "time": 1794988800000},
    "geometry": {"type": "Point", "coordinates": [2.0, 61.0, 10.0]}
}]}"#;

struct Desk {
    stage: Stage,
    app: Entity<Control>,
    client: Arc<Canned>,
}

impl Desk {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Control>((1440.0, 1000.0), false, false, NOW, path);
        let client = Arc::new(Canned {
            says: Mutex::new((200, QUAKES)),
            asked: Mutex::default(),
        });
        let canned = client.clone();
        stage.update(|_, cx| cx.set_http_client(canned));
        stage.activate();
        Self { stage, app, client }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Control) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn site<R>(&mut self, read: impl FnOnce(&Site, &App) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx).site.read(cx), cx))
    }

    /// The clock run on in steps of five seconds, and the app told of each.
    fn run(&mut self, from: i64, to: i64) {
        let app = self.app.clone();
        for second in (from..=to).step_by(5) {
            self.stage.update(|window, cx| {
                set_now(Some(NOW + second * 1000), cx);
                app.update(cx, |app, cx| app.tick(window, cx));
            });
        }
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

fn no_source_is_asked_until_live_is_chosen() {
    let mut desk = Desk::at("sources/quakes");
    desk.run(5, 130);
    assert!(desk.asked().is_empty());
    desk.stage.click("Read Earthquakes live");
    let asked = desk.asked();
    let [asked] = asked.as_slice() else {
        panic!("asked once: {asked:?}")
    };
    assert!(asked.starts_with("https://earthquake.usgs.gov/"), "{asked}");
    assert!(asked.contains("user-agent=tidevann-control-example/"), "{asked}");
    let (mode, quakes) = desk.site(|site, cx| {
        let mode = site.source("quakes", cx).expect("a source").mode;
        (mode, site.picture().quakes.len())
    });
    assert_eq!((mode, quakes), (SourceMode::Live, 1));
    let named = desk.stage.names().into_iter().any(|(name, _)| name.starts_with("USGS"));
    assert!(named, "the strip says whose data is live");
}

fn a_live_source_is_asked_no_more_often_than_it_allows() {
    let mut desk = Desk::at("sources/quakes");
    desk.stage.click("Read Earthquakes live");
    desk.stage.click("Read now");
    desk.run(5, 55);
    desk.stage.click("Read Earthquakes live");
    desk.stage.click("Read Earthquakes live");
    assert_eq!(desk.asked().len(), 1);
    desk.run(60, 115);
    assert_eq!(desk.asked().len(), 2);
}

fn a_live_source_that_fails_falls_back_and_says_why() {
    let mut desk = Desk::at("sources/quakes");
    desk.answers(503, "");
    desk.stage.click("Read Earthquakes live");
    let simulated = desk.site(|site, cx| {
        let source = site.source("quakes", cx).expect("a source");
        assert!(source.fallback);
        assert_eq!(source.mode, SourceMode::Simulated);
        let failure = source.results[0].failure.as_ref().expect("why it failed");
        assert_eq!(failure.actual.as_deref(), Some("503"));
        site.picture().quakes.len()
    });
    assert_eq!(simulated, 47, "the simulation stands in");
    desk.run(5, 180);
    assert_eq!(desk.site(|site, cx| site.down(cx).len()), 1);
    let said = "Earthquakes is down; the simulation is shown in its place.";
    assert!(desk.stage.heard().iter().any(|heard| heard == said) || desk.stage.has(said));
    desk.answers(200, QUAKES);
    desk.run(185, 300);
    let status = desk.site(|site, cx| site.source("quakes", cx).expect("a source").status());
    assert_eq!(status, CheckStatus::Up);
    assert_eq!(desk.site(|site, _| site.picture().quakes.len()), 1);
}

fn the_wall_in_a_window_of_its_own_follows() {
    let mut desk = Desk::at("operator");
    desk.stage.click("Open wall in new window");
    let windows = desk.stage.update(|_, cx| cx.windows().len());
    assert_eq!(windows, 2);
    desk.stage.other_window();
    assert!(desk.stage.has("Console"), "the wall alone");
    // a tile pressed on the wall is the operator's pick
    desk.stage.click("Flights Up");
    assert_eq!(desk.site(|site, _| site.selected.clone()).as_deref(), Some("flights:"));
    desk.stage.click("Console");
    assert!(desk.stage.has("Pick"), "the same window, now the operator's");
    assert_eq!(desk.path(), "operator", "the first window stays where it was");
}

fn two_windows_share_what_is_seen_and_done() {
    let mut desk = Desk::at("operator");
    let site = desk.read(|app| app.site.clone());
    let other = desk
        .stage
        .update(|window, cx| cx.new(|cx| Control::on(site, window, cx)));
    put(&mut desk.stage, &other, |app| app.go("wall"));
    desk.run(5, 900);
    let open = desk.site(|site, cx| site.open_alerts(cx).len());
    assert_eq!(open, 1);
    desk.command("acknowledge every");
    let open = desk
        .stage
        .update(|_, cx| other.read(cx).site.read(cx).open_alerts(cx).len());
    assert_eq!(open, 0);
}

fn an_alert_is_acknowledged_in_the_list() {
    let mut desk = Desk::at("operator");
    desk.run(5, 900);
    desk.stage.click("Alerts (1)");
    desk.stage.click("Acknowledge");
    assert_eq!(desk.site(|site, cx| site.open_alerts(cx).len()), 0);
    assert!(desk.stage.has("Alerts (0)") && !desk.stage.has("Acknowledge"));
}

fn an_incident_and_a_track_are_picked_from_their_lists() {
    let mut desk = Desk::at("operator");
    desk.stage.click("Incidents");
    let first = desk.site(|site, _| site.picture().incidents[0].key.clone());
    desk.stage.click(&first);
    assert_eq!(desk.site(|site, _| site.selected.clone()), Some(first));
    assert_eq!(desk.read(|app| app.tab.clone()), "pick");
    desk.stage.click("Tracks");
    desk.stage.click("PILOT 2");
    let selected = desk.site(|site, _| site.selected.clone());
    assert_eq!(selected.as_deref(), Some("vessels:257100020"));
}

fn a_layer_is_left_out_in_one_window() {
    let mut desk = Desk::at("operator");
    desk.stage.click("Layers");
    desk.stage.click("Show Flights");
    assert_eq!(
        desk.read(|app| app.hidden.iter().copied().collect::<Vec<_>>()),
        ["flights"]
    );
    desk.stage.click("Show Flights");
    assert!(desk.read(|app| app.hidden.is_empty()));
}

fn the_palette_returns_to_live() {
    let mut desk = Desk::at("operator");
    desk.run(5, 120);
    let site = desk.read(|app| app.site.clone());
    desk.stage
        .update(|_, cx| site.update(cx, |site, cx| site.play(Some(NOW + 60_000), cx)));
    assert_eq!(desk.site(|site, _| site.at()), NOW + 60_000);
    desk.command("return to live");
    assert_eq!(desk.site(|site, _| (site.playhead(), site.at())), (None, NOW + 120_000));
}

fn the_walls_camera_moves_on_by_itself() {
    let mut desk = Desk::at("wall");
    let region = |desk: &mut Desk| {
        let app = desk.app.clone();
        desk.stage
            .update(|_, cx| app.read(cx).region(cx).map(ToString::to_string))
    };
    assert_eq!(region(&mut desk).as_deref(), Some("The world"));
    desk.run(5, 30);
    assert_eq!(region(&mut desk).as_deref(), Some("The coast"));
    desk.run(35, 60);
    assert!(region(&mut desk).is_some_and(|name| name.starts_with("M 7.1")));
    let site = desk.read(|app| app.site.clone());
    desk.stage.update(|_, cx| {
        site.update(cx, |site, cx| site.set(|options| options.cycle = false, cx));
    });
    desk.run(65, 120);
    assert_eq!(region(&mut desk), None);
}

fn a_sign_in_asks_the_server_for_more() {
    let mut desk = Desk::at("settings/server");
    let checks = desk.site(|site, cx| site.checks("server", cx).len());
    desk.stage.click("Username");
    desk.stage.type_text("grace");
    desk.stage.click("Password");
    desk.stage.type_text("not a real one");
    desk.stage.click("Check signed in");
    assert!(desk.site(|site, _| site.is_signed_in()));
    let (more, seen) = desk.site(|site, cx| {
        let seen = site.source("server", cx).expect("the server").results.len();
        (site.checks("server", cx).len(), seen)
    });
    assert!(more > checks);
    assert_eq!(seen, more, "read again at once");
    assert!(desk.asked().is_empty(), "nothing typed goes anywhere");
    desk.stage.click("Forget the sign-in");
    assert_eq!(desk.site(|site, cx| site.checks("server", cx).len()), checks);
}

fn a_source_is_switched_in_the_settings_and_the_section_put_back() {
    let mut desk = Desk::at("settings/sources");
    let site = desk.read(|app| app.site.clone());
    desk.stage.update(|_, cx| {
        site.update(cx, |site, cx| {
            site.choose("vessels", |choice| (choice.on, choice.live) = (false, true), cx);
        });
    });
    let mode = |desk: &mut Desk| desk.site(|site, cx| site.source("vessels", cx).expect("a source").mode);
    assert_eq!(mode(&mut desk), SourceMode::Off);
    assert_eq!(desk.site(|site, _| site.picture().counts.vessels), 0);
    let app = desk.app.clone();
    desk.stage
        .update(|_, cx| app.update(cx, |app, cx| app.reset_section("sources", cx)));
    assert_eq!(mode(&mut desk), SourceMode::Simulated);
}

fn what_is_kept_comes_back() {
    let mut desk = Desk::at("settings/wall");
    desk.stage.click("Move the camera");
    desk.stage.click("15 s");
    let app = desk.app.clone();
    let kept = desk.stage.update(|_, cx| app.read(cx).kept());
    let mut again = Desk::at("wall");
    let app = again.app.clone();
    again
        .stage
        .update(|window, cx| app.update(cx, |app, cx| app.restore(kept, window, cx)));
    assert_eq!(
        again.site(|site, _| (site.options.cycle, site.options.dwell)),
        (false, 15)
    );
}

fn main() {
    run(&[
        (
            "no source is asked until live is chosen",
            no_source_is_asked_until_live_is_chosen,
        ),
        (
            "a live source is asked no more often than it allows",
            a_live_source_is_asked_no_more_often_than_it_allows,
        ),
        (
            "a live source that fails falls back and says why",
            a_live_source_that_fails_falls_back_and_says_why,
        ),
        (
            "the wall in a window of its own follows",
            the_wall_in_a_window_of_its_own_follows,
        ),
        (
            "two windows share what is seen and done",
            two_windows_share_what_is_seen_and_done,
        ),
        (
            "an alert is acknowledged in the list",
            an_alert_is_acknowledged_in_the_list,
        ),
        (
            "an incident and a track are picked from their lists",
            an_incident_and_a_track_are_picked_from_their_lists,
        ),
        ("a layer is left out in one window", a_layer_is_left_out_in_one_window),
        ("the palette returns to live", the_palette_returns_to_live),
        (
            "the wall's camera moves on by itself",
            the_walls_camera_moves_on_by_itself,
        ),
        ("a sign-in asks the server for more", a_sign_in_asks_the_server_for_more),
        (
            "a source is switched in the settings and the section put back",
            a_source_is_switched_in_the_settings_and_the_section_put_back,
        ),
        ("what is kept comes back", what_is_kept_comes_back),
    ]);
}
