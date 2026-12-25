//! What the finder saw, kept while the same is asked for: around now in a live picture, and over
//! the minutes a camera recorded, each passage of a thing one sighting.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use sokkel_gpui::Detection;
use sokkel_gpui::detections::{DetectionBox, DetectionTiming, detection_at, detection_spans};

use crate::sim::world::{CameraSpec, Label, View, detections_between, js_round};

/// How far either side of now a live picture's things are sampled, in seconds; they are sampled
/// again before it runs out.
const AROUND: f64 = 12.0;

/// How the samples of a recording hang together, which are a second apart.
pub const RECORDED: DetectionTiming = DetectionTiming { hold: 1.0, gap: 2.0 };

#[derive(Default)]
pub struct Finder {
    live: Option<((&'static str, View, f64), Rc<Vec<Detection>>)>,
    stretches: HashMap<&'static str, ((View, f64, f64), Rc<Stretch>)>,
}

/// What a camera recorded between two moments.
pub struct Stretch {
    pub detections: Vec<Detection>,
    /// The first seen first.
    pub passages: Vec<Passage>,
}

/// One time a thing was in the picture. A thing that leaves it and comes back has two.
pub struct Passage {
    /// Its own among the camera's.
    pub id: String,
    pub detection: String,
    pub label: Label,
    pub start: f64,
    pub end: f64,
    /// The second in its middle, whose picture shows it, and where it is then.
    pub middle: f64,
    pub found: Option<DetectionBox>,
}

impl Finder {
    /// What is in a camera's view some seconds before and after `t`.
    pub fn around(&mut self, camera: &CameraSpec, view: View, t: f64) -> Rc<Vec<Detection>> {
        let middle = (t / (AROUND / 2.0)).floor() * (AROUND / 2.0);
        let key = (camera.id, view, middle);
        if let Some((_, seen)) = self.live.as_ref().filter(|(of, _)| *of == key) {
            return seen.clone();
        }
        let seen = detections_between(camera.id, view, middle - AROUND, middle + AROUND, 0.25);
        let seen = Rc::new(seen);
        self.live = Some((key, seen.clone()));
        seen
    }

    pub fn recorded(&mut self, camera: &CameraSpec, view: View, from: f64, to: f64) -> Rc<Stretch> {
        let key = (view, from, to);
        if let Some((_, stretch)) = self.stretches.get(camera.id).filter(|(of, _)| *of == key) {
            return stretch.clone();
        }
        let stretch = Rc::new(Stretch::new(camera.id, view, from, to));
        self.stretches.insert(camera.id, (key, stretch.clone()));
        stretch
    }
}

impl Stretch {
    fn new(camera: &str, view: View, from: f64, to: f64) -> Self {
        let detections = detections_between(camera, view, from, to, 1.0);
        let mut known = HashSet::new();
        let passages = detection_spans(&detections, RECORDED).into_iter().filter_map(|span| {
            let detection = detections.iter().find(|one| one.id == span.id)?;
            let label = Label::ALL
                .into_iter()
                .find(|label| detection.label.as_deref() == Some(label.key()))?;
            let middle = js_round((span.start + span.end) / 2.0);
            let id = match known.insert(span.id.clone()) {
                true => span.id.clone(),
                false => format!("{} at {}", span.id, span.start),
            };
            Some(Passage {
                id,
                found: detection_at(detection, middle, RECORDED),
                detection: span.id,
                label,
                start: span.start,
                end: span.end,
                middle,
            })
        });
        let passages = passages.collect();
        Self { detections, passages }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::world::{CAMERAS, HOME};

    #[test]
    fn a_passage_is_known_by_an_id_of_its_own() {
        let to = 1_794_992_400.0;
        let mut finder = Finder::default();
        let mut back = 0;
        for camera in &CAMERAS {
            let stretch = finder.recorded(camera, HOME, to - 86_400.0 / 4.0, to);
            let ids: HashSet<_> = stretch.passages.iter().map(|passage| &passage.id).collect();
            assert_eq!(ids.len(), stretch.passages.len());
            back += stretch.passages.iter().filter(|one| one.id != one.detection).count();
            assert!(stretch.passages.iter().all(|one| one.found.is_some()));
        }
        assert!(back > 0, "no thing left a picture and came back");
    }

    #[test]
    fn a_live_picture_has_what_is_around_it() {
        let mut finder = Finder::default();
        let first = finder.around(&CAMERAS[1], HOME, 1_794_992_401.0);
        assert!(Rc::ptr_eq(&first, &finder.around(&CAMERAS[1], HOME, 1_794_992_403.0)));
        assert!(!Rc::ptr_eq(&first, &finder.around(&CAMERAS[1], HOME, 1_794_992_409.0)));
    }
}
