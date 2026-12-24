//! Video follow (sokkel-design `parts/video-follow`): keeps a video's view on one detection, and a
//! banner that says what is followed, or that the finder has lost it.

use gpui::{App, ClickEvent, ElementId, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::detections::{DetectionBox, DetectionTiming, detection_at};
use sokkel_gpui::{
    ControlSize, Detection, IconButton, PaintExt, TextExt, TextRole, Weight, icons, phrase, row, spoken, tokens, word,
};

use crate::PictureRegion;

/// The smallest share of the picture the view comes in to.
const CLOSEST: f32 = 0.2;

type Release = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The banner, and the view it stands for. Give it to [`crate::VideoPicture::follow`], or lay it
/// over a picture of your own and frame what [`VideoFollow::view`] says.
#[derive(IntoElement)]
pub struct VideoFollow {
    id: ElementId,
    detection: Detection,
    room: f32,
    time: f64,
    timing: DetectionTiming,
    release: Option<Release>,
}

impl VideoFollow {
    /// `time` is the moment followed, in seconds of the video.
    pub fn new(id: impl Into<ElementId>, detection: &Detection, time: f64) -> Self {
        Self {
            id: id.into(),
            detection: detection.clone(),
            room: 3.0,
            time,
            timing: DetectionTiming::default(),
            release: None,
        }
    }

    /// How many of the detection's own sizes the view holds around it; the view is never closer
    /// than a fifth of the picture.
    pub fn room(mut self, room: f32) -> Self {
        self.room = room;
        self
    }

    /// Seconds added to the time before the samples are read.
    pub fn offset(mut self, offset: f64) -> Self {
        self.time += offset;
        self
    }

    /// How long it counts as seen after its last sample, and the longest gap between two samples it
    /// glides across.
    pub fn timing(mut self, timing: DetectionTiming) -> Self {
        self.timing = timing;
        self
    }

    /// The viewer lets it go.
    pub fn on_release(mut self, release: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.release = Some(Box::new(release));
        self
    }

    fn found(&self) -> Option<DetectionBox> {
        detection_at(&self.detection, self.time, self.timing)
    }

    /// The part of the picture to show: around the detection, or held where it was last seen while
    /// it is lost; `None` before it was ever seen.
    pub fn view(&self, window: &mut Window, cx: &mut App) -> Option<PictureRegion> {
        let key: SharedString = format!("held-{}", self.detection.id).into();
        let held = window.use_keyed_state((self.id.clone(), key), cx, |_, _| None);
        if let Some(found) = self.found() {
            held.update(cx, |held, _| *held = Some(follow_region(&found, self.room)));
        }
        *held.read(cx)
    }
}

/// The part of the picture a view holds around a box: `room` times its larger side, never less than
/// a fifth of the picture nor more than all of it, centered on the box and kept inside the picture.
/// A box that is nowhere to be shown gives the whole picture.
pub fn follow_region(found: &DetectionBox, room: f32) -> PictureRegion {
    if ![found.x, found.y, found.w, found.h, room]
        .iter()
        .all(|each| each.is_finite())
    {
        return PictureRegion::WHOLE;
    }
    let size = (found.w.max(found.h) * room).clamp(CLOSEST, 1.0);
    let inside = |middle: f32| (middle - size / 2.0).clamp(0.0, 1.0 - size);
    let (x, y) = found.center();
    PictureRegion {
        x: inside(x),
        y: inside(y),
        w: size,
        h: size,
    }
}

/// What a detection is called: its label and its id, or its id alone.
pub(crate) fn name_of(label: Option<&str>, id: &str) -> String {
    match label {
        Some(label) => format!("{label} {id}"),
        None => id.to_owned(),
    }
}

impl RenderOnce for VideoFollow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let lost = self.found().is_none();
        let name = name_of(self.detection.label.as_deref(), &self.detection.id);
        let id = if lost {
            "videoFollow.lost"
        } else {
            "videoFollow.following"
        };
        let words = phrase(cx, id, &[("name", name.into())]);
        let color = self.detection.color(&t);
        row()
            .id(self.id.clone())
            .role(Role::Status)
            // a press on the banner is not one on the picture
            .occlude()
            .max_w_full()
            .gap(px(6.0))
            .pl(px(8.0))
            .pr(px(2.0))
            .py(px(2.0))
            .corner(&t, "control")
            .paint(t.paint("video-follow.base.rest.container"))
            .text_role(&t, TextRole::Xs)
            .weight(&t, Weight::Medium)
            .child(
                icons::CROSSHAIR
                    .size(px(14.0))
                    .ink(if lost { color.opacity(0.5) } else { color }),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(spoken("said", words.clone()).around(words)),
            )
            .child(
                IconButton::new((self.id, "release"), icons::X, word(cx, "videoFollow.release"))
                    .size(ControlSize::Xs)
                    .on_picture()
                    .when_some(self.release, |b, release| b.on_click(release)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(x: f32, y: f32, w: f32, h: f32) -> DetectionBox {
        DetectionBox {
            x,
            y,
            w,
            h,
            confidence: None,
        }
    }

    #[test]
    fn a_view_stays_inside_the_picture_and_is_never_too_close() {
        let near = follow_region(&found(0.0, 0.0, 0.1, 0.2), 3.0);
        assert_eq!((near.x, near.y), (0.0, 0.0));
        assert!((near.w - 0.6).abs() < 1e-6);
        assert_eq!(follow_region(&found(0.5, 0.5, 0.01, 0.01), 3.0).w, CLOSEST);
        assert_eq!(follow_region(&found(0.1, 0.1, 0.8, 0.8), 3.0), PictureRegion::WHOLE);
        for lost in [found(0.5, 0.5, f32::NAN, f32::NAN), found(f32::INFINITY, 0.5, 0.1, 0.1)] {
            assert_eq!(follow_region(&lost, 3.0), PictureRegion::WHOLE);
        }
    }
}
