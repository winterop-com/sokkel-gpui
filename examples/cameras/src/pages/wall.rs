//! Every camera side by side, each with its state and what the finder sees; one taken large with
//! its boxes drawn.

use std::collections::HashSet;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*};
use sokkel_gpui::{Button, ControlSize, PageHeader, Segment, Segmented, clock, icons, tour_target};
use sokkel_gpui_media::{Camera, CameraState, CameraWall, DetectionOverlay, TileMin, VideoPicture, VideoPlayer};

use crate::app::{Cameras, Hand};
use crate::data::State;
use crate::facts::facts_of;
use crate::feed::{FRAME, LIVE, frame_time};
use crate::sim::world::{CAMERAS, CameraSpec, Place, camera_of, count_at};

/// How long an alert nobody read marks its camera, in seconds.
const ALERTING: f64 = 60.0;

const ALL: &str = "all";

pub fn draw(app: &mut Cameras, hand: &Hand, window: &mut Window, cx: &mut Context<Cameras>) -> [AnyElement; 3] {
    let now = clock("feeds", FRAME, window, cx);
    let (at, second) = (frame_time(now), (now / 1000) as f64);
    let place = app.place;
    let shown: Vec<_> = CAMERAS
        .iter()
        .filter(|camera| place.is_none_or(|place| camera.place == place))
        .collect();
    let alerting = app.watch.alerts.rows().iter();
    let alerting = alerting.filter(|alert| !alert.read && second - alert.at < ALERTING);
    let alerting: HashSet<_> = alerting.map(|alert| alert.camera.clone()).collect();
    let sending = |camera: &&&CameraSpec| app.watch.state_of(camera.id).is_some_and(State::sends);
    let count = format!("{} of {} sending", shown.iter().filter(sending).count(), shown.len());
    let cameras: Vec<_> = shown
        .iter()
        .map(|spec| tile(app, spec, (at, second), window, cx).alert(alerting.contains(spec.id)))
        .collect();

    let focused = app.focused.as_deref().and_then(camera_of);
    let open = focused.map(|camera| {
        let go = hand.go(format!("cameras/{}", camera.id));
        Button::new("open", format!("Open {}", camera.name))
            .size(ControlSize::Sm)
            .outline()
            .icon(icons::MAXIMIZE_2)
            .on_click(move |_, window, cx| go(window, cx))
    });
    let header = PageHeader::new("header", "Wall").count(count);
    let header = open.into_iter().fold(header, PageHeader::action);
    let places = Place::ALL.map(|place| {
        let count = CAMERAS.iter().filter(|camera| camera.place == place).count();
        Segment::new(place.key(), place.words()).count(count)
    });
    let all = Segment::new(ALL, "All").count(CAMERAS.len());
    let places = Segmented::new("places", "Cameras shown", [all].into_iter().chain(places))
        .value(SharedString::from(place.map_or(ALL, Place::key)))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            app.place = Place::ALL.into_iter().find(|place| *to == place.key());
        }));
    let wall = CameraWall::new("wall", cameras)
        .focused(app.focused.clone())
        .min(TileMin::Md)
        .on_focus_change(hand.hear(|app, camera: &Option<SharedString>, _, _| app.focused = camera.clone()))
        .on_wake(hand.hear(|app, camera: &SharedString, _, cx| app.wake(camera, cx)));
    let wall = div().relative().w_full().child(wall).child(tour_target("wall"));
    [
        header.into_any_element(),
        places.into_any_element(),
        wall.into_any_element(),
    ]
}

fn tile(
    app: &mut Cameras,
    spec: &'static CameraSpec,
    (at, second): (f64, f64),
    window: &mut Window,
    cx: &mut Context<Cameras>,
) -> Camera {
    let Some(row) = app.watch.cameras.get(spec.id).cloned() else {
        return Camera::new(spec.id, spec.name, CameraState::Connecting);
    };
    let view = app.watch.view_of(spec.id);
    let camera = Camera::new(spec.id, spec.name, row.state.drawn()).facts(facts_of(spec, &row, second));
    match row.state {
        State::Live | State::Recording => {
            let frame = app.feeds.moving(spec, LIVE, (view, at), window, cx);
            let picture = VideoPicture::new("picture", frame);
            let picture = match app.focused.as_deref() == Some(spec.id) {
                true => picture.layer(boxes(app, spec, at)),
                false => picture,
            };
            let player = VideoPlayer::new(format!("{}-player", spec.id), picture)
                .live()
                .playing(true)
                .started(true)
                .muted(true)
                .title(spec.name);
            camera.detections(count_at(spec.id, view, second)).picture(player)
        }
        State::Asleep => {
            let last = row.asleep_since.unwrap_or(second).floor();
            camera.frame(app.feeds.still(spec, view, last))
        }
        State::Offline | State::Connecting => camera,
    }
}

/// The finder's boxes over a live picture, as the settings have them drawn.
pub fn boxes(app: &mut Cameras, spec: &CameraSpec, at: f64) -> DetectionOverlay {
    let seen = app.finder.around(spec, app.watch.view_of(spec.id), at);
    app.prefs.drawn(DetectionOverlay::new("boxes", &seen, at))
}
