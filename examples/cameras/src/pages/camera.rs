//! One camera live, large: its picture with the finder's boxes and its zones, what it follows, and
//! what its state lets one do.

use std::time::Duration;

use gpui::{AnyElement, Context, Entity, IntoElement, KeyDownEvent, SharedString, Task, Window, prelude::*};
use sokkel_gpui::{
    Button, ControlSize, Detection, Empty, InputEvent, InputState, PageHeader, PicturePoint, PictureZone, PictureZones,
    clock, icons, row,
};
use sokkel_gpui_media::{CameraMove, VideoChange, VideoFollow, VideoPicture, VideoPlayer};
use tidevann_shared::{Demo as _, Frame};

use super::wall::boxes;
use crate::app::{Cameras, Hand};
use crate::data::{State, Tone, ZoneKind, ZoneRow};
use crate::feed::{FRAME, LIVE, frame_time};
use crate::format::{Clock, seconds};
use crate::sim::world::{CameraSpec, Label, View, to_panorama};
use crate::watch::Watch;

/// How often a camera that is being turned moves on.
const STEP: Duration = Duration::from_millis(40);

/// What the camera pages have open, which they keep between them.
pub struct OnCamera {
    /// The camera and the detection its view stays on.
    pub followed: Option<(&'static str, SharedString)>,
    /// The zone whose corners can be moved.
    pub chosen: Option<SharedString>,
    /// The camera a zone is being drawn on, and its kind.
    pub drawing: Option<(&'static str, ZoneKind)>,
    /// The chosen zone's name as it is typed, and the zone it is of.
    pub name: Entity<InputState>,
    pub named: Option<SharedString>,
    muted: bool,
    volume: f32,
    /// The ways the camera is turned now.
    held: Held,
    turning: Option<Task<()>>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Held {
    pan: i8,
    tilt: i8,
    zoom: i8,
}

impl OnCamera {
    pub fn new(window: &mut Window, cx: &mut Context<Cameras>) -> Self {
        let name = Frame::input(window, cx);
        cx.subscribe(&name, |app: &mut Cameras, name, event: &InputEvent, cx| {
            if let (InputEvent::Change, Some(zone)) = (event, app.on_camera.named.clone()) {
                let name = name.read(cx).value().to_string();
                app.watch.zones.update(&zone, |zone| zone.name = name).ok();
            }
        })
        .detach();
        Self {
            followed: None,
            chosen: None,
            drawing: None,
            name,
            named: None,
            muted: true,
            volume: 1.0,
            held: Held::default(),
            turning: None,
        }
    }

    /// Ends a turn, as the page is left.
    pub fn let_go(&mut self, watch: &mut Watch) {
        self.held = Held::default();
        self.turning = None;
        watch.settle();
    }

    /// The zone chosen on a camera.
    pub fn chosen_on<'a>(&self, watch: &'a Watch, camera: &str) -> Option<&'a ZoneRow> {
        let zone = watch.zones.get(self.chosen.as_ref()?)?;
        (zone.camera == camera).then_some(zone)
    }

    fn drawing_on(&self, camera: &str) -> Option<ZoneKind> {
        self.drawing.filter(|(on, _)| *on == camera).map(|(_, kind)| kind)
    }
}

impl Cameras {
    pub fn pan(&mut self, camera: &'static str, to: Option<CameraMove>, cx: &mut Context<Self>) {
        let held = &mut self.on_camera.held;
        (held.pan, held.tilt) = to.map_or((0, 0), |to| (to.pan, to.tilt));
        self.hold(camera, cx);
    }

    pub fn zoom(&mut self, camera: &'static str, to: i8, cx: &mut Context<Self>) {
        self.on_camera.held.zoom = to;
        self.hold(camera, cx);
    }

    /// Turns a camera while a direction or a zoom is held, and keeps where it ends up.
    fn hold(&mut self, camera: &'static str, cx: &mut Context<Self>) {
        if self.on_camera.held == Held::default() {
            self.on_camera.let_go(&mut self.watch);
            return;
        }
        if self.on_camera.turning.is_some() {
            return;
        }
        self.on_camera.turning = Some(cx.spawn(async move |app, cx| {
            loop {
                cx.background_executor().timer(STEP).await;
                let turned = app.update(cx, |app, cx| {
                    let next = turned(app.watch.view_of(camera), app.on_camera.held);
                    app.watch.turn(camera, next);
                    cx.notify();
                });
                if turned.is_err() {
                    break;
                }
            }
        }));
    }

    /// Keeps the zones whose corners were moved on a camera's picture.
    fn reshape(&mut self, camera: &str, zones: &[PictureZone]) {
        let view = self.watch.view_of(camera);
        for zone in zones {
            let Some(row) = self.watch.zones.get(&zone.id) else {
                continue;
            };
            if row.shown(view).points != zone.points {
                let points = in_panorama(view, &zone.points);
                self.watch.zones.update(&zone.id, |row| row.points = points).ok();
            }
        }
    }

    /// Makes a zone of what was drawn on a camera's picture, and chooses it.
    fn drawn(&mut self, camera: &'static str, points: &[PicturePoint]) {
        let Some(kind) = self.on_camera.drawing_on(camera) else {
            return;
        };
        let points = in_panorama(self.watch.view_of(camera), points);
        let nth = self.watch.zones_on(camera).count() + 1;
        let word = match kind {
            ZoneKind::Region => "Zone",
            ZoneKind::Line => "Line",
        };
        let made = self.watch.zones.create(|id| ZoneRow {
            id,
            camera: camera.to_owned(),
            name: format!("{word} {nth}"),
            kind,
            points,
            tone: Tone::Warning,
            labels: Label::ALL.to_vec(),
        });
        self.on_camera.drawing = None;
        self.on_camera.chosen = made.ok().map(|zone| zone.id.into());
    }
}

/// Where a view is a step later: zoomed about the picture's middle, and turned by a share of what is
/// in view.
fn turned(view: View, held: Held) -> View {
    let rate = 0.03 / view.zoom;
    let zoom = view.zoom * (1.0 + f64::from(held.zoom) * 0.04);
    let along = |start: f64, way: i8| start + 0.5 / view.zoom - 0.5 / zoom + f64::from(way) * rate;
    View {
        x: along(view.x, held.pan),
        y: along(view.y, held.tilt),
        zoom,
    }
}

fn in_panorama(view: View, points: &[PicturePoint]) -> Vec<[f64; 2]> {
    let points = points
        .iter()
        .map(|[x, y]| to_panorama(view, [f64::from(*x), f64::from(*y)]));
    points.collect()
}

pub fn draw(
    app: &mut Cameras,
    spec: &'static CameraSpec,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Cameras>,
) -> [AnyElement; 2] {
    let state = app.watch.state_of(spec.id).unwrap_or(State::Offline);
    let empty = |title, says| Empty::new("no-picture", title).description(says).into_any_element();
    let picture = match state {
        State::Live | State::Recording => live(app, spec, hand, window, cx).into_any_element(),
        State::Connecting => empty("Connecting", "The camera is coming back on."),
        State::Asleep => empty("Asleep", "The camera rests its battery. Wake it to see its picture."),
        State::Offline => empty("No picture", "The camera is offline. Reconnect it to see its picture."),
    };
    let header = PageHeader::new("header", spec.name)
        .count(state.word())
        .action(actions(app, spec, state, hand));
    [header.into_any_element(), picture]
}

fn actions(app: &Cameras, spec: &'static CameraSpec, state: State, hand: &Hand) -> impl IntoElement + use<> {
    let id = spec.id;
    let button = |id: &'static str, label: &'static str| Button::new(id, label).size(ControlSize::Sm);
    let recorded = app
        .watch
        .cameras
        .get(id)
        .is_some_and(|row| row.recording_since.is_some());
    let review = recorded.then(|| {
        let review = hand.press(move |app, _, _| app.go(&format!("cameras/{id}/review")));
        button("review", "Review")
            .outline()
            .icon(icons::HISTORY)
            .on_click(review)
    });
    let own = match state {
        State::Connecting => vec![],
        State::Offline => {
            let reconnect = hand.press(move |app, _, cx| app.reconnect(id, cx));
            vec![button("reconnect", "Reconnect").icon(icons::PLUG).on_click(reconnect)]
        }
        State::Asleep => {
            let wake = hand.press(move |app, _, cx| app.wake(id, cx));
            vec![button("wake", "Wake").icon(icons::MOON).on_click(wake)]
        }
        State::Live | State::Recording => {
            let on = state == State::Recording;
            let (label, icon) = match on {
                true => ("Stop recording", icons::SQUARE),
                false => ("Record", icons::CIRCLE),
            };
            let record = hand.press(move |app, _, cx| app.watch.record(id, !on, seconds(cx)));
            let off = hand.press(move |app, _, _| app.watch.take_offline(id));
            vec![
                button("record", label).outline().icon(icon).on_click(record),
                button("offline", "Take offline")
                    .ghost()
                    .icon(icons::POWER)
                    .on_click(off),
            ]
        }
    };
    row().flex_wrap().gap(gpui::px(8.0)).children(review).children(own)
}

/// The live picture: the zones, and the finder's boxes, a press on one of which follows it.
fn live(
    app: &mut Cameras,
    spec: &'static CameraSpec,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Cameras>,
) -> impl IntoElement + use<> {
    let id = spec.id;
    let now = clock("feeds", FRAME, window, cx);
    let at = frame_time(now);
    let view = app.watch.view_of(id);
    let frame = app.feeds.moving(spec, LIVE, (view, at), window, cx);
    let drawing = app.on_camera.drawing_on(id);
    let chosen = app
        .on_camera
        .chosen_on(&app.watch, id)
        .map(|zone| SharedString::from(zone.id.clone()));
    let editing = drawing.is_some() || chosen.is_some();
    let zones = (app.prefs.zones || editing).then(|| {
        let shown: Vec<_> = app.watch.zones_on(id).map(|zone| zone.shown(view)).collect();
        PictureZones::new("zones", shown)
            .selected(chosen)
            .on_select(hand.hear(|app, zone: &Option<SharedString>, _, _| app.on_camera.chosen = zone.clone()))
            .on_zones_change(hand.hear(move |app, zones: &[PictureZone], _, _| app.reshape(id, zones)))
            .draw(drawing.map(ZoneKind::drawn))
            .on_drawn(hand.hear(move |app, points: &[PicturePoint], _, _| app.drawn(id, points)))
            .on_draw_cancel(hand.hear(|app, _: &KeyDownEvent, _, _| app.on_camera.drawing = None))
    });
    let followed = app
        .on_camera
        .followed
        .clone()
        .filter(|(on, _)| *on == id)
        .map(|(_, id)| id);
    let boxes = (!editing).then(|| {
        let follow = hand.hear(move |app, thing: &Option<SharedString>, _, _| {
            app.on_camera.followed = thing.clone().map(|thing| (id, thing));
        });
        boxes(app, spec, at).selected(followed.clone()).on_select(follow)
    });
    let follow = followed.map(|thing| {
        let seen = app.finder.around(spec, view, at);
        // once it is out of what the finder has around now, its passage is over
        let gone = Detection::new(thing.to_string(), Vec::new());
        let detection = seen.iter().find(|one| *one.id == *thing).unwrap_or(&gone);
        let release = hand.press(|app, _, _| app.on_camera.followed = None);
        VideoFollow::new("follow", detection, at).on_release(release)
    });
    let mut picture = VideoPicture::new("picture", frame).follow(follow);
    if let Some(zones) = zones {
        picture = picture.layer(zones);
    }
    if let Some(boxes) = boxes {
        picture = picture.layer(boxes);
    }
    let clock = Clock::read(cx);
    VideoPlayer::new(format!("{id}-live"), picture)
        .live()
        // the bar would lie over the lowest corners
        .controls(!editing)
        .playing(true)
        .started(true)
        .muted(app.on_camera.muted)
        .volume(app.on_camera.volume)
        .title(format!("{} \u{b7} {}", spec.name, clock.time(clock.now)))
        .on_change(hand.hear(|app, change: &VideoChange, _, _| match change {
            VideoChange::Muted(muted) => app.on_camera.muted = *muted,
            VideoChange::Volume(volume) => app.on_camera.volume = *volume,
            _ => {}
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::world::HOME;

    #[test]
    fn a_camera_zooms_about_the_middle_of_its_picture() {
        let middle = |view: View| (view.x + 0.5 / view.zoom, view.y + 0.5 / view.zoom);
        let held = Held {
            zoom: 1,
            ..Held::default()
        };
        let next = turned(turned(HOME, held), held);
        assert!((next.zoom - 1.0816).abs() < 1e-9);
        let (x, y) = middle(next);
        assert!((x - 1.0).abs() < 1e-9 && (y - 0.5).abs() < 1e-9);
        let held = Held {
            pan: -1,
            ..Held::default()
        };
        assert!((turned(HOME, held).x - 0.47).abs() < 1e-9);
    }
}
