//! Detection gallery (sokkel-design `parts/detection-gallery`): a tile for each time that something
//! was seen. A tile has a square part of the frame, the confidence of the detector, and what it is,
//! where and when.

use std::rc::Rc;

use gpui::{App, Bounds, ElementId, ImageSource, Pixels, Role, SharedString, Window, div, point, prelude::*, px, size};
use sokkel_gpui::detections::{DetectionBox, crop_around, detection_color};
use sokkel_gpui::{
    Outline, PaintExt, TextExt, TextRole, Tokens, TrackAffiliation, Weight, col, dot, focus, phrase, probe, ring, row,
    tokens,
};

use crate::detection_overlay::{Percent, sureness};
use crate::picture::{aspect_of, frame, loaded};
use crate::tiles::{Tiling, tiles};

/// One time that something was seen.
#[derive(Clone)]
pub struct Sighting {
    pub id: SharedString,
    /// The name of the thing. Without it, the tile shows the id.
    pub label: Option<SharedString>,
    pub affiliation: Option<TrackAffiliation>,
    pub place: Option<SharedString>,
    /// The time, as the app's own text.
    pub when: SharedString,
    /// The frame in which it was seen.
    pub frame: ImageSource,
    /// The position in the frame. Without it, the tile shows the full frame.
    pub found: Option<DetectionBox>,
    /// The confidence of the detector, from 0 to 1.
    pub confidence: Option<f32>,
    /// The current frame of a short clip of it. It shows while the pointer rests on the tile.
    pub preview: Option<ImageSource>,
    /// Whether it needs attention.
    pub alert: bool,
}

impl Sighting {
    pub fn new(id: impl Into<SharedString>, when: impl Into<SharedString>, frame: impl Into<ImageSource>) -> Self {
        Self {
            id: id.into(),
            label: None,
            affiliation: None,
            place: None,
            when: when.into(),
            frame: frame.into(),
            found: None,
            confidence: None,
            preview: None,
            alert: false,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn affiliation(mut self, affiliation: impl Into<Option<TrackAffiliation>>) -> Self {
        self.affiliation = affiliation.into();
        self
    }

    pub fn place(mut self, place: impl Into<SharedString>) -> Self {
        self.place = Some(place.into());
        self
    }

    /// The position in the frame, and the confidence of the detector.
    pub fn found(mut self, found: DetectionBox) -> Self {
        self.found = Some(found);
        self.confidence = found.confidence;
        self
    }

    pub fn preview(mut self, frame: impl Into<ImageSource>) -> Self {
        self.preview = Some(frame.into());
        self
    }

    pub fn alert(mut self, alert: bool) -> Self {
        self.alert = alert;
        self
    }
}

/// The minimum width of a tile in a gallery or a wall. Below it, there is one column less.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileMin {
    Xs,
    Sm,
    Md,
    Lg,
}

impl TileMin {
    pub(crate) fn width(self) -> Pixels {
        px(match self {
            Self::Xs => 120.0,
            Self::Sm => 160.0,
            Self::Md => 224.0,
            Self::Lg => 288.0,
        })
    }
}

type Select = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct DetectionGallery {
    id: ElementId,
    sightings: Vec<Sighting>,
    selected: Option<SharedString>,
    format: Option<Percent>,
    min: TileMin,
    select: Option<Select>,
}

impl DetectionGallery {
    pub fn new(id: impl Into<ElementId>, sightings: impl IntoIterator<Item = Sighting>) -> Self {
        Self {
            id: id.into(),
            sightings: sightings.into_iter().collect(),
            selected: None,
            format: None,
            min: TileMin::Xs,
            select: None,
        }
    }

    pub fn selected(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.selected = id.into();
        self
    }

    /// Writes a confidence, in place of a full percentage.
    pub fn format(mut self, write: impl Fn(f32) -> String + 'static) -> Self {
        self.format = Some(Rc::new(write));
        self
    }

    pub fn min(mut self, min: TileMin) -> Self {
        self.min = min;
        self
    }

    /// Makes each tile a button that chooses its sighting.
    pub fn on_select(mut self, select: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }
}

/// The room around a tile's crop, and between its lines.
const PAD: Pixels = px(4.0);
const GAP: Pixels = px(6.0);

impl RenderOnce for DetectionGallery {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let words = px(t.role(TextRole::Badge).line_height + t.role(TextRole::TwoXs).line_height);
        let below = GAP * 2.0 + words;
        let tiling = Tiling {
            min: self.min.width(),
            gap: px(8.0),
            row_gap: None,
            height: Rc::new(move |width| width + below),
            more: None,
            large: None,
        };
        let count = self.sightings.len();
        div().w_full().child(tiles(tiling, count, move |nth, window, cx| {
            self.tile(&self.sightings[nth], &t, window, cx).into_any_element()
        }))
    }
}

impl DetectionGallery {
    fn tile(&self, sighting: &Sighting, t: &Tokens, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let id = ElementId::from((self.id.clone(), sighting.id.clone()));
        let own = focus(id.clone(), window, cx);
        let over = window.use_keyed_state((id.clone(), "over"), cx, |_, _| false);
        let selected = self.selected.as_ref() == Some(&sighting.id);
        let called = sighting.label.clone().unwrap_or_else(|| sighting.id.clone());
        let name = phrase(
            cx,
            "detectionGallery.open",
            &[
                ("name", called.to_string().into()),
                ("when", sighting.when.to_string().into()),
            ],
        );
        let paint = |state: &str, piece: &str| t.paint(&format!("detection-gallery.base.{state}.{piece}"));
        let image = loaded(&sighting.frame, window, cx);
        let clip = sighting
            .preview
            .as_ref()
            .filter(|_| *over.read(cx))
            .and_then(|clip| loaded(clip, window, cx));
        let found = sighting.found;
        let round = t.radius("control");
        let crop = div()
            .relative()
            .w_full()
            .aspect_square()
            .rounded(round)
            .paint(paint("rest", "crop"))
            .children(image.map(|image| {
                let aspect = aspect_of(&image);
                let part = found.map(|found| crop_around(&found, aspect, 1.4));
                frame(image, round, move |room| cropped(room, aspect, part))
            }))
            .children(clip.map(|clip| {
                let aspect = aspect_of(&clip);
                frame(clip, round, move |room| cropped(room, aspect, None))
            }))
            .children(sighting.confidence.filter(|sure| sure.is_finite()).map(|sure| {
                div()
                    .absolute()
                    .top(px(4.0))
                    .right(px(4.0))
                    .px(px(4.0))
                    .corner(t, "mini")
                    .paint(paint("rest", "confidence"))
                    .text_role(t, TextRole::TwoXs)
                    .weight(t, Weight::Medium)
                    .tabular()
                    .child(sureness(sure, self.format.as_ref(), cx))
            }))
            .when(sighting.alert, |c| {
                c.children(paint("alert", "crop").ring.map(|edge| around(edge, round)))
            });
        let place = [sighting.place.clone(), Some(sighting.when.clone())];
        let place: Vec<_> = place.into_iter().flatten().filter(|part| !part.is_empty()).collect();
        let radius = t.radius("surface");
        let press = self.select.clone();
        col()
            .id(id)
            .relative()
            .size_full()
            .p(PAD)
            .gap(GAP)
            .rounded(radius)
            .when(selected, |c| {
                let paint = paint("selected", "tile");
                c.paint(paint).children(paint.ring.map(|edge| around(edge, radius)))
            })
            .on_hover({
                let over = over.clone();
                move |now, _, cx| {
                    over.update(cx, |over, cx| {
                        *over = *now;
                        cx.notify();
                    })
                }
            })
            .child(crop)
            .child(
                row()
                    .min_w_0()
                    .gap(px(6.0))
                    .px(px(2.0))
                    .text_role(t, TextRole::Badge)
                    .child(dot(px(6.0), detection_color(t, sighting.affiliation)))
                    .child(div().min_w_0().truncate().child(called)),
            )
            .child(
                div()
                    .px(px(2.0))
                    .min_w_0()
                    .truncate()
                    .text_role(t, TextRole::TwoXs)
                    .paint(paint("rest", "place"))
                    .child(place.join(" \u{b7} ")),
            )
            .when_some(press, |c, press| {
                let id = sighting.id.clone();
                c.role(Role::Button)
                    .aria_label(name.clone())
                    .aria_toggled(selected.into())
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .cursor_pointer()
                    .when(!selected, |c| c.hover(|c| c.paint(paint("hover", "tile"))))
                    .on_click(move |_, window, cx| press(&id, window, cx))
                    .when(own.visible, |c| {
                        c.children(paint("focus", "tile").outline.map(|line| ring(line, radius, px(0.0))))
                    })
                    .child(probe(name))
            })
    }
}

/// A ring against the outside of a box with this corner, as CSS's `ring` draws it.
pub(crate) fn around((color, width): (gpui::Hsla, Pixels), radius: Pixels) -> gpui::Div {
    let edge = Outline {
        color,
        width,
        offset: px(0.0),
    };
    ring(edge, radius, px(0.0))
}

/// Where the whole frame stands when `part` of it fills a box, or when it covers the box.
fn cropped(room: Bounds<Pixels>, aspect: f32, part: Option<DetectionBox>) -> Bounds<Pixels> {
    match part.filter(|part| part.w > 0.0 && part.h > 0.0 && (part.x + part.y).is_finite()) {
        Some(part) => {
            let whole = size(room.size.width / part.w, room.size.height / part.h);
            Bounds::new(room.origin - point(whole.width * part.x, whole.height * part.y), whole)
        }
        None => {
            let height = room.size.height.max(room.size.width / aspect);
            Bounds::centered_at(room.center(), size(height * aspect, height))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crop_fills_the_square_without_stretching() {
        let room = Bounds::new(point(px(10.0), px(10.0)), size(px(100.0), px(100.0)));
        let found = DetectionBox {
            x: 0.4,
            y: 0.4,
            w: 0.05,
            h: 0.2,
            confidence: None,
        };
        let whole = cropped(room, 2.0, Some(crop_around(&found, 2.0, 1.4)));
        assert!((whole.size.width / whole.size.height - 2.0).abs() < 1e-4);
        assert!(whole.left() <= room.left() && whole.right() >= room.right());
        assert_eq!(cropped(room, 2.0, None).size, size(px(200.0), px(100.0)));
        let flat = DetectionBox { w: 0.0, ..found };
        assert_eq!(cropped(room, 2.0, Some(flat)), cropped(room, 2.0, None));
    }
}
