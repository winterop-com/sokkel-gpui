//! The watch's state: its rows and its feeds, what each page has open, and the clock that watches
//! the zones each second.

use std::time::Duration;

use gpui::{Context, SharedString, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{Toast, ToastKind};
use tidevann_shared::{Demo, Frame};

use crate::data::{AlertRow, Prefs, State};
use crate::feed::Feeds;
use crate::finder::Finder;
use crate::format::{Clock, seconds};
use crate::pages::alerts::Alerts;
use crate::pages::camera::OnCamera;
use crate::pages::review::Review;
use crate::pages::sightings::Sightings;
use crate::sim::world::{CameraSpec, Label, Place, camera_of, name_of};
use crate::watch::{self, Watch};

pub type Hand = tidevann_shared::Hand<Cameras>;

/// How long a camera takes to come back on, and one on a battery to wake.
const RECONNECT: Duration = Duration::from_secs(3);
const WAKE: Duration = Duration::from_secs(2);

/// How long a battery camera stays awake before it rests again.
const AWAKE: Duration = Duration::from_secs(120);

/// How long before an alert's moment its review starts, in seconds.
const BEFORE: f64 = 3.0;

/// What is kept for the next start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub prefs: Prefs,
    /// Whether the tour has been seen.
    pub toured: bool,
    /// The camera taken large on the wall.
    pub focused: Option<SharedString>,
    /// The place whose cameras the wall shows; every one without.
    pub place: Option<Place>,
    /// What the sightings show; everything without.
    pub label: Option<Label>,
    watch: watch::Kept,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            prefs: Prefs::default(),
            toured: false,
            focused: Some("harbor-gate".into()),
            place: None,
            label: None,
            watch: watch::Kept::default(),
        }
    }
}

/// The page an address names.
#[derive(Clone, Copy)]
pub enum Page {
    Wall,
    Camera(&'static CameraSpec),
    Review(&'static CameraSpec),
    Sightings,
    Alerts,
    Zones,
    Nowhere,
}

pub struct Cameras {
    pub frame: Frame,
    pub watch: Watch,
    pub feeds: Feeds,
    pub finder: Finder,
    pub prefs: Prefs,
    pub focused: Option<SharedString>,
    pub place: Option<Place>,
    pub on_camera: OnCamera,
    pub review: Review,
    pub sightings: Sightings,
    pub alerts: Alerts,
    pub inbox: bool,
    /// The tour stands over the page.
    pub touring: bool,
    toured: bool,
}

impl Demo for Cameras {
    const NAME: &'static str = "cameras";
    const THEMES: &'static [&'static str] = &["tidevann", "darkroom", "contrast", "steel"];
    type Kept = Kept;

    fn title() -> String {
        "Camera watch".to_owned()
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let kept = Kept::default();
        let now = seconds(cx);
        let mut watch = Watch::new(now);
        watch.watch_zones(now.floor());
        Self {
            frame: Frame::new("finder", window, cx),
            watch,
            feeds: Feeds::default(),
            finder: Finder::default(),
            prefs: kept.prefs,
            focused: kept.focused,
            place: kept.place,
            on_camera: OnCamera::new(window, cx),
            review: Review::default(),
            sightings: Sightings::new(kept.label),
            alerts: Alerts::new(window, cx),
            inbox: false,
            touring: !kept.toured,
            toured: kept.toured,
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            toured: self.toured,
            focused: self.focused.clone(),
            place: self.place,
            label: self.sightings.label,
            watch: self.watch.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.prefs = kept.prefs;
        (self.toured, self.touring) = (kept.toured, !kept.toured);
        self.focused = kept.focused;
        self.place = kept.place;
        self.sightings.label = kept.label;
        let now = seconds(cx);
        self.watch.restore(kept.watch, now);
        self.watch.watch_zones(now.floor());
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raised = self.watch.watch_zones(seconds(cx).floor());
        if let Some(alert) = raised.filter(|_| self.prefs.toasts) {
            Self::tell(&alert, window, cx);
        }
        cx.notify();
    }

    fn go(&mut self, path: &str) {
        let was = self.frame.path.clone();
        self.frame.go(path);
        if self.frame.path != was {
            // what goes on by itself on a page stops as it is left
            self.review.stop();
            self.on_camera.let_go(&mut self.watch);
        }
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let (fresh, prefs) = (Prefs::default(), &mut self.prefs);
        match section {
            "finder" => {
                *prefs = Prefs {
                    toasts: prefs.toasts,
                    ..fresh
                }
            }
            "alerts" => prefs.toasts = fresh.toasts,
            _ => {}
        }
        cx.notify();
    }
}

impl Cameras {
    /// The page the address names.
    pub fn page(&self) -> Page {
        let mut path = self.frame.path.iter().map(String::as_str);
        let (page, camera, part) = (path.next().unwrap_or(""), path.next(), path.next());
        match (page, camera, part) {
            ("" | "wall", None, _) => Page::Wall,
            ("sightings", None, _) => Page::Sightings,
            ("alerts", None, _) => Page::Alerts,
            ("zones", None, _) => Page::Zones,
            ("cameras", Some(id), part) => match (camera_of(id), part) {
                (Some(camera), None) => Page::Camera(camera),
                (Some(camera), Some("review")) => Page::Review(camera),
                _ => Page::Nowhere,
            },
            _ => Page::Nowhere,
        }
    }

    pub fn end_tour(&mut self) {
        (self.touring, self.toured) = (false, true);
    }

    /// Opens a camera's review at a moment.
    pub fn review_at(&mut self, camera: &str, at: f64) {
        self.go(&format!("cameras/{camera}/review"));
        self.review.stand(camera, at);
    }

    /// Opens the review of an alert, a little before its moment.
    pub fn review_alert(&mut self, alert: &AlertRow) {
        self.review_at(&alert.camera, alert.at - BEFORE);
    }

    /// Tells a critical alert in the corner, with a way to its moment.
    fn tell(alert: &AlertRow, window: &mut Window, cx: &mut Context<Self>) {
        let camera = name_of(&alert.camera);
        let of = alert.clone();
        let review = Hand::new(cx).press(move |app, _, _| app.review_alert(&of));
        Toast::new(alert.title())
            .description(format!("{camera}, {}", Clock::read(cx).time(alert.at)))
            .kind(ToastKind::Error)
            .timeout(Duration::from_secs(8))
            .action("Review", review)
            .show(window, cx);
    }

    /// Wakes a battery camera, which rests again after a while unless someone set it recording.
    pub fn wake(&mut self, camera: &str, cx: &mut Context<Self>) {
        self.watch.set_state(camera, State::Connecting);
        let camera = camera.to_owned();
        cx.spawn(async move |app, cx| {
            cx.background_executor().timer(WAKE).await;
            let woken = app.update(cx, |app, cx| {
                app.watch.woken(&camera);
                cx.notify();
            });
            if woken.is_err() {
                return;
            }
            cx.background_executor().timer(AWAKE).await;
            app.update(cx, |app, cx| {
                app.watch.rest(&camera, seconds(cx));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Turns a camera back on after it lost its link.
    pub fn reconnect(&mut self, camera: &str, cx: &mut Context<Self>) {
        self.watch.set_state(camera, State::Connecting);
        let camera = camera.to_owned();
        cx.spawn(async move |app, cx| {
            cx.background_executor().timer(RECONNECT).await;
            app.update(cx, |app, cx| {
                app.watch.reconnected(&camera, seconds(cx));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
