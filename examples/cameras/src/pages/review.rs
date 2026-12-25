//! A camera's recorded half hour played back: its picture with the finder's boxes, where things
//! were seen over it, and each sighting.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{AnyElement, Context, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, Empty, IconButton, PageHeader, Segment, Segmented, TextExt as _, TrackAffiliation, clock,
    icons, now, row,
};
use sokkel_gpui_media::{DetectionGallery, DetectionOverlay, DetectionTimeline, Sighting, TimelineSpan, VideoPicture};
use tidevann_shared::Demo as _;

use super::quiet;
use crate::app::{Cameras, Hand};
use crate::feed::REVIEW;
use crate::finder::RECORDED;
use crate::format::{Clock, offset, seconds};
use crate::sim::world::CameraSpec;
use crate::watch::KEPT;

/// How often the review draws while it plays.
const TICK: Duration = Duration::from_millis(33);

/// How long before the last minute a review opens, in seconds.
const OPENS: f64 = 300.0;

const RATES: [u32; 3] = [1, 4, 16];

pub struct Review {
    /// The moment each camera's review stands at.
    at: HashMap<String, f64>,
    /// While it plays: when it was last moved on.
    playing: Option<f64>,
    rate: u32,
}

impl Default for Review {
    fn default() -> Self {
        Self {
            at: HashMap::new(),
            playing: None,
            rate: 4,
        }
    }
}

impl Review {
    /// Stands a camera's review at a moment.
    pub fn stand(&mut self, camera: &str, at: f64) {
        self.at.insert(camera.to_owned(), at);
    }

    /// The moment a camera's review stands at, once it was open.
    pub fn at(&self, camera: &str) -> Option<f64> {
        self.at.get(camera).copied()
    }

    pub fn stop(&mut self) {
        self.playing = None;
    }

    /// Goes on some seconds, or back.
    fn skip(&mut self, camera: &str, by: f64) {
        if let Some(at) = self.at.get_mut(camera) {
            *at += by;
        }
    }

    /// Moves on to `now` while it plays, and gives the moment shown, from `from` to `to`, where
    /// playing ends.
    fn moment(&mut self, camera: &str, (from, to): (f64, f64), now: f64) -> f64 {
        let mut moment = self.at(camera).unwrap_or(to - OPENS);
        if let Some(last) = self.playing {
            moment += (now - last) * f64::from(self.rate);
            self.playing = (moment < to).then_some(now);
        }
        let moment = moment.min(to).max(from);
        self.stand(camera, moment);
        moment
    }
}

pub fn draw(
    app: &mut Cameras,
    spec: &'static CameraSpec,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Cameras>,
) -> Vec<AnyElement> {
    let id = spec.id;
    let of = |part: &str| SharedString::from(format!("{id}-{part}"));
    let since = app.watch.cameras.get(id).and_then(|row| row.recording_since);
    let Some(since) = since else {
        let says = format!("{} keeps nothing to review. Record it from its page.", spec.name);
        let empty = Empty::new("not-recording", "Not recording").description(says);
        return vec![empty.into_any_element()];
    };
    let ms = match app.review.playing {
        Some(_) => clock("review", TICK, window, cx),
        None => now(cx),
    };
    let time = Clock::read(cx);
    let to = time.minute();
    // one that began within this minute has nothing of it yet
    let from = since.max(to - KEPT).min(to);
    let shown = app.review.moment(id, (from, to), ms as f64 / 1000.0);
    let view = app.watch.view_of(id);
    let stretch = app.finder.recorded(spec, view, from, to);
    let alerted = app.watch.alerts.rows().iter().filter(|alert| alert.camera == id);
    let alerted: HashSet<_> = alerted.map(|alert| alert.detection.clone()).collect();

    let live = hand.press(move |app, _, _| app.go(&format!("cameras/{id}")));
    let live = Button::new("live", "Live")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::RADIO)
        .on_click(live);
    let header = PageHeader::new("header", format!("{} review", spec.name))
        .count(format!("{} to {}", time.time(from), time.time(to)))
        .action(live);

    let frame = app.feeds.moving(spec, REVIEW, (view, shown), window, cx);
    let boxes = DetectionOverlay::new("boxes", &stretch.detections, shown).timing(RECORDED);
    let picture = VideoPicture::new(of("picture"), frame).layer(app.prefs.drawn(boxes));

    let spans = stretch.passages.iter().map(|passage| TimelineSpan {
        id: passage.id.clone(),
        label: Some(passage.label.key().to_owned()),
        affiliation: Some(TrackAffiliation::Unknown),
        start: passage.start - from,
        end: passage.end - from,
        alert: alerted.contains(&passage.detection),
    });
    let timeline = DetectionTimeline::new(of("timeline"), spans.collect::<Vec<_>>())
        .duration(to - from)
        .time(shown - from)
        .on_seek(hand.hear(move |app, at: &f64, _, _| app.review.stand(id, from + at)));

    let sightings = stretch.passages.iter().rev().map(|passage| {
        let still = app.feeds.still(spec, view, passage.middle);
        let mut sighting = Sighting::new(passage.id.clone(), time.time(passage.start), still)
            .label(passage.label.key())
            .place(spec.name)
            .alert(alerted.contains(&passage.detection));
        if let Some(found) = passage.found {
            sighting = sighting.found(found);
        }
        sighting
    });
    let sightings: Vec<_> = sightings.collect();
    let now_shown = stretch
        .passages
        .iter()
        .rev()
        .find(|one| (one.start..=one.end).contains(&shown));
    let seen = match sightings.is_empty() {
        true => quiet("Nothing was seen in this stretch.", window, cx).into_any_element(),
        false => DetectionGallery::new(of("seen"), sightings)
            .selected(now_shown.map(|one| SharedString::from(one.id.clone())))
            .on_select(hand.hear(move |app, picked: &SharedString, _, _| {
                if let Some(passage) = stretch.passages.iter().find(|one| *one.id == **picked) {
                    app.review.stand(id, passage.start);
                }
            }))
            .into_any_element(),
    };
    let at = format!(
        "{} \u{b7} {} of {}",
        time.time(shown),
        offset(shown - from),
        offset(to - from)
    );
    vec![
        header.into_any_element(),
        picture.into_any_element(),
        transport(app, spec, at, hand, window, cx),
        timeline.into_any_element(),
        seen,
    ]
}

/// Back, play and on, the moment shown, and how fast it plays.
fn transport(
    app: &Cameras,
    spec: &'static CameraSpec,
    at: String,
    hand: &Hand,
    window: &Window,
    cx: &Context<Cameras>,
) -> AnyElement {
    let id = spec.id;
    let skip = |name: &'static str, icon, label: &'static str, by: f64| {
        IconButton::new(name, icon, label)
            .size(ControlSize::Sm)
            .on_click(hand.press(move |app, _, _| app.review.skip(id, by)))
    };
    let (icon, label) = match app.review.playing {
        Some(_) => (icons::PAUSE, "Pause"),
        None => (icons::PLAY, "Play"),
    };
    let play = IconButton::new("play", icon, label)
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, _, cx| {
            app.review.playing = match app.review.playing {
                Some(_) => None,
                None => Some(seconds(cx)),
            }
        }));
    let rates = RATES.map(|rate| Segment::new(rate.to_string(), format!("{rate}\u{d7}")));
    let rates = Segmented::new("speed", "Speed", rates)
        .value(SharedString::from(app.review.rate.to_string()))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Ok(rate) = to.parse() {
                app.review.rate = rate;
            }
        }));
    row()
        .flex_wrap()
        .gap(px(8.0))
        .child(skip("back", icons::SKIP_BACK, "Back 10 seconds", -10.0))
        .child(play)
        .child(skip("on", icons::SKIP_FORWARD, "On 10 seconds", 10.0))
        .child(quiet(at, window, cx).tabular())
        .child(rates)
        .into_any_element()
}
