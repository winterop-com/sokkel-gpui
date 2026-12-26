//! The things that a detector follows through a video, as in `lib/detections.ts` of sokkel-ui.
//!
//! The module has the samples of a detection and the position of its box at a moment. The box moves
//! smoothly between samples and stays after the last one. It also has the path behind the box, the
//! periods when the detection was seen, and the square part of the picture around a box.

use gpui::Hsla;
use serde::{Deserialize, Serialize};

use crate::Tokens;

/// The affiliation of a tracked thing. It sets the color, as for a track on a map:
/// `track-<affiliation>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackAffiliation {
    Friend,
    Hostile,
    Neutral,
    Unknown,
    Pending,
}

impl TrackAffiliation {
    /// All affiliations, in the order of the groups in a list and of the items in a menu.
    pub const ALL: [Self; 5] = [Self::Friend, Self::Hostile, Self::Neutral, Self::Unknown, Self::Pending];

    /// The color token of the affiliation.
    pub fn token(self) -> &'static str {
        match self {
            Self::Friend => "track-friend",
            Self::Hostile => "track-hostile",
            Self::Neutral => "track-neutral",
            Self::Unknown => "track-unknown",
            Self::Pending => "track-pending",
        }
    }
}

/// The position of a detection at one moment of a video.
///
/// `t` is in seconds of the video. The box is in shares of the picture's size from its top left
/// corner: `x` and `w` of its width, `y` and `h` of its height, each from 0 to 1. The confidence of
/// the detector is also from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectionSample {
    pub t: f64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub confidence: Option<f32>,
}

impl DetectionSample {
    pub fn new(t: f64, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            t,
            x,
            y,
            w,
            h,
            confidence: None,
        }
    }

    pub fn confidence(mut self, confidence: f32) -> Self {
        self.confidence = Some(confidence);
        self
    }
}

/// One thing that a detector follows through a video, such as a person or a vehicle. It has the
/// `id` of its track, its kind (`label`), its affiliation, and its positions as samples in time
/// order.
#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    pub id: String,
    pub label: Option<String>,
    pub affiliation: Option<TrackAffiliation>,
    pub samples: Vec<DetectionSample>,
}

impl Detection {
    pub fn new(id: impl Into<String>, samples: Vec<DetectionSample>) -> Self {
        Self {
            id: id.into(),
            label: None,
            affiliation: None,
            samples,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn affiliation(mut self, affiliation: TrackAffiliation) -> Self {
        self.affiliation = Some(affiliation);
        self
    }

    /// The color of the detection: the track color of its affiliation, or `primary` without one.
    pub fn color(&self, t: &Tokens) -> Hsla {
        detection_color(t, self.affiliation)
    }
}

/// The color of a detection with this `affiliation`: its track color, or `primary` without one.
pub fn detection_color(t: &Tokens, affiliation: Option<TrackAffiliation>) -> Hsla {
    t.color(affiliation.map_or("primary", TrackAffiliation::token))
}

/// The box of a detection at one moment, and the confidence of the detector there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectionBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub confidence: Option<f32>,
}

impl DetectionBox {
    /// The center of the box, in shares of the picture.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// The time that a box stays after its last sample, and the longest gap between two samples across
/// which it moves smoothly. Both are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectionTiming {
    pub hold: f64,
    pub gap: f64,
}

impl Default for DetectionTiming {
    fn default() -> Self {
        Self { hold: 0.5, gap: 1.0 }
    }
}

/// The box of a detection at `time`.
///
/// - Between two samples that are not more than `gap` apart, it moves smoothly from one to the
///   next.
/// - After a sample, it stays for `hold`.
/// - Before its first sample and after `hold`, there is no box (`None`).
pub fn detection_at(detection: &Detection, time: f64, timing: DetectionTiming) -> Option<DetectionBox> {
    let samples = &detection.samples;
    let next = samples.partition_point(|sample| sample.t <= time);
    let before = samples.get(next.checked_sub(1)?)?;
    if let Some(after) = samples.get(next)
        && after.t - before.t <= timing.gap
    {
        let share = if after.t == before.t {
            0.0
        } else {
            ((time - before.t) / (after.t - before.t)) as f32
        };
        let between = |from: f32, to: f32| from + (to - from) * share;
        return Some(DetectionBox {
            x: between(before.x, after.x),
            y: between(before.y, after.y),
            w: between(before.w, after.w),
            h: between(before.h, after.h),
            confidence: before.confidence,
        });
    }
    if time - before.t > timing.hold {
        return None;
    }
    Some(DetectionBox {
        x: before.x,
        y: before.y,
        w: before.w,
        h: before.h,
        confidence: before.confidence,
    })
}

/// The centers of a detection in the `seconds` before `time`, for a trail behind it. The oldest is
/// first, and the last is the current position. It is empty while the detection has no box.
pub fn detection_trail(detection: &Detection, time: f64, seconds: f64, timing: DetectionTiming) -> Vec<(f32, f32)> {
    let Some(now) = detection_at(detection, time, timing) else {
        return Vec::new();
    };
    if seconds <= 0.0 {
        return Vec::new();
    }
    let (samples, until) = (
        &detection.samples,
        detection.samples.partition_point(|sample| sample.t < time),
    );
    // where it was lost for longer than `gap`, nobody knows the way it went
    let lost = (1..until).rfind(|nth| samples[*nth].t - samples[*nth - 1].t > timing.gap);
    let mut points: Vec<(f32, f32)> = samples[lost.unwrap_or(0)..until]
        .iter()
        .filter(|sample| sample.t >= time - seconds)
        .map(|sample| (sample.x + sample.w / 2.0, sample.y + sample.h / 2.0))
        .collect();
    points.push(now.center());
    points
}

/// A period of a video in which one detection was seen, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectionSpan {
    pub id: String,
    pub label: Option<String>,
    pub affiliation: Option<TrackAffiliation>,
    pub start: f64,
    pub end: f64,
}

/// The periods in which each detection was seen, in the order of their start. A period goes from a
/// sample to the last sample before a gap longer than `gap`, plus `hold`, as `detection_at` shows
/// them.
pub fn detection_spans(detections: &[Detection], timing: DetectionTiming) -> Vec<DetectionSpan> {
    let mut spans = Vec::new();
    for detection in detections {
        let span = |start: f64, last: f64| DetectionSpan {
            id: detection.id.clone(),
            label: detection.label.clone(),
            affiliation: detection.affiliation,
            start,
            end: last + timing.hold,
        };
        let mut open: Option<(f64, f64)> = None;
        for sample in &detection.samples {
            open = match open {
                None => Some((sample.t, sample.t)),
                Some((start, last)) if sample.t - last > timing.gap => {
                    spans.push(span(start, last));
                    Some((sample.t, sample.t))
                }
                Some((start, _)) => Some((start, sample.t)),
            };
        }
        if let Some((start, last)) = open {
            spans.push(span(start, last));
        }
    }
    spans.sort_by(|a, b| a.start.total_cmp(&b.start));
    spans
}

/// The square part of a picture around a box, in shares of the picture, as for the box. `aspect` is
/// the width of the picture divided by its height. `room` is the space for the box (1.4 in
/// sokkel-ui). The square has the same center as the box, but stays inside the picture.
pub fn crop_around(detection: &DetectionBox, aspect: f32, room: f32) -> DetectionBox {
    let side = ((detection.w * aspect).max(detection.h) * room).min(1.0);
    let w = (side / aspect).min(1.0);
    let h = side;
    let inside = |middle: f32, size: f32| (middle - size / 2.0).max(0.0).min(1.0 - size);
    DetectionBox {
        x: inside(detection.x + detection.w / 2.0, w),
        y: inside(detection.y + detection.h / 2.0, h),
        w,
        h,
        confidence: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walker() -> Detection {
        Detection::new(
            "t-1",
            vec![
                DetectionSample::new(0.0, 0.1, 0.2, 0.1, 0.2).confidence(0.9),
                DetectionSample::new(1.0, 0.3, 0.2, 0.1, 0.2).confidence(0.8),
                DetectionSample::new(4.0, 0.5, 0.2, 0.1, 0.2),
            ],
        )
    }

    #[test]
    fn a_box_glides_holds_and_goes() {
        let timing = DetectionTiming::default();
        assert_eq!(detection_at(&walker(), -0.1, timing), None);
        let half = detection_at(&walker(), 0.5, timing).unwrap();
        assert!((half.x - 0.2).abs() < 1e-6);
        assert_eq!(half.confidence, Some(0.9));
        // across the three-second gap it holds, then goes
        assert!((detection_at(&walker(), 1.4, timing).unwrap().x - 0.3).abs() < 1e-6);
        assert_eq!(detection_at(&walker(), 1.6, timing), None);
        assert!(detection_at(&walker(), 4.2, timing).is_some());
        assert_eq!(detection_at(&walker(), 4.6, timing), None);
    }

    #[test]
    fn a_trail_ends_where_it_is() {
        let trail = detection_trail(&walker(), 1.2, 2.0, DetectionTiming::default());
        assert_eq!(trail.len(), 3);
        assert!((trail[2].0 - 0.35).abs() < 1e-6);
        assert!(detection_trail(&walker(), 1.2, 0.0, DetectionTiming::default()).is_empty());
        // it was lost for three seconds before this
        assert_eq!(
            detection_trail(&walker(), 4.2, 9.0, DetectionTiming::default()).len(),
            2
        );
    }

    #[test]
    fn spans_break_at_long_gaps() {
        let spans = detection_spans(&[walker()], DetectionTiming::default());
        assert_eq!(spans.len(), 2);
        assert_eq!((spans[0].start, spans[0].end), (0.0, 1.5));
        assert_eq!((spans[1].start, spans[1].end), (4.0, 4.5));
    }

    #[test]
    fn a_crop_is_square_and_inside() {
        let near = DetectionBox {
            x: 0.0,
            y: 0.0,
            w: 0.1,
            h: 0.2,
            confidence: None,
        };
        let crop = crop_around(&near, 16.0 / 9.0, 1.4);
        assert!((crop.w * 16.0 / 9.0 - crop.h).abs() < 1e-5);
        assert_eq!((crop.x, crop.y), (0.0, 0.0));
    }
}
