//! What a finder follows through a video, as sokkel-ui's `lib/detections.ts` reads it: a detection's
//! samples, where its box is at a moment (gliding between samples, holding after the last), the
//! path behind it, the stretches it was seen in, and the square of the picture around a box.

use gpui::Hsla;
use serde::{Deserialize, Serialize};

use crate::Tokens;

/// Whose a tracked thing is, which colors it as a map colors its track: `track-<affiliation>`.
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
    /// Every affiliation, in the order a list groups them and a menu offers them.
    pub const ALL: [Self; 5] = [Self::Friend, Self::Hostile, Self::Neutral, Self::Unknown, Self::Pending];

    /// The color token it is drawn in.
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

/// Where a detection was at one moment of a video: `t` in seconds of the video, the box in shares
/// of the picture's size from its top left corner (`x` and `w` of its width, `y` and `h` of its
/// height, each from 0 to 1), and how sure the finder was, from 0 to 1.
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

/// One thing a finder follows through a video, such as a person or a vehicle: its track's `id`,
/// what it is (`label`), its affiliation, and where it was, as samples in the order of their times.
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

    /// The color it is drawn in: its affiliation's track color, or `primary` without one.
    pub fn color(&self, t: &Tokens) -> Hsla {
        detection_color(t, self.affiliation)
    }
}

/// The color a detection of `affiliation` is drawn in: its track color, or `primary` without one.
pub fn detection_color(t: &Tokens, affiliation: Option<TrackAffiliation>) -> Hsla {
    t.color(affiliation.map_or("primary", TrackAffiliation::token))
}

/// A detection's box at one moment, and how sure the finder was there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectionBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub confidence: Option<f32>,
}

impl DetectionBox {
    /// Its center, in shares of the picture.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// How long a box stays after its last sample, and the longest gap between two samples it glides
/// across, in seconds.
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

/// Where a detection is at `time`: between two samples no further apart than `gap` it glides from
/// one to the next, after a sample it holds for `hold`, and before its first sample or once the hold
/// is over it is nowhere (`None`).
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

/// The centers a detection passed through in the `seconds` before `time`, oldest first and ending
/// where it is now, for a trail behind it; empty while it is nowhere.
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

/// A stretch of a video in which one detection was seen, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectionSpan {
    pub id: String,
    pub label: Option<String>,
    pub affiliation: Option<TrackAffiliation>,
    pub start: f64,
    pub end: f64,
}

/// The stretches in which each detection was seen: from a sample to the last one before a gap longer
/// than `gap`, each held `hold` past its last sample, as `detection_at` shows them. Ordered by start.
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

/// The square part of a picture `aspect` wide for each unit tall that holds a box with `room` of it
/// around (1.4 in sokkel-ui), in shares of the picture as the box is, centered on the box and kept
/// inside the picture.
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
