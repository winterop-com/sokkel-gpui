use gpui::{Context, IntoElement, ObjectFit, Render, SharedString, Window, div, img, prelude::*, px};
use sokkel_gpui::{PicturePoint, PictureZone, PictureZones, ZoneKind, ZoneTone, col, row};

use super::harbor::harbor;
use crate::{Story, page};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Picture zones", "Picked and drawn", (1056.0, 524.0), |_, cx| {
            cx.new(|_| Zones::default()).into()
        })
        .act("moved", |stage| stage.keys("tab tab shift-right shift-right"))
        .act("picked", |stage| stage.click("Entrance"))
        .act("drawn", |stage| {
            stage.keys("tab tab tab tab tab tab shift-left enter shift-right shift-right enter shift-down")
        }),
    ]
}

/// A camera's zones on the left, and a new one half drawn on the right.
struct Zones {
    zones: Vec<PictureZone>,
    selected: Option<SharedString>,
    drawn: Vec<PicturePoint>,
}

impl Default for Zones {
    fn default() -> Self {
        Self {
            zones: vec![
                PictureZone::new(
                    "quay",
                    "Quay",
                    ZoneKind::Region,
                    [[0.06, 0.7], [0.36, 0.66], [0.4, 0.92], [0.1, 0.94]],
                ),
                PictureZone::new(
                    "mouth",
                    "Harbor mouth",
                    ZoneKind::Line,
                    [[0.44, 0.56], [0.7, 0.72], [0.94, 0.6]],
                )
                .tone(ZoneTone::Warning),
                PictureZone::new(
                    "entrance",
                    "Entrance",
                    ZoneKind::Region,
                    [[0.6, 0.2], [0.9, 0.16], [0.86, 0.44]],
                )
                .tone(ZoneTone::Critical),
            ],
            selected: Some("quay".into()),
            drawn: Vec::new(),
        }
    }
}

impl Render for Zones {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (picks, moves, draws) = (cx.entity(), cx.entity(), cx.entity());
        let watched = PictureZones::new("zones", self.zones.clone())
            .selected(self.selected.clone())
            .on_select(move |id, _, cx| {
                picks.update(cx, |this, cx| {
                    this.selected = id.clone();
                    cx.notify();
                });
            })
            .on_zones_change(move |zones, _, cx| {
                moves.update(cx, |this, cx| {
                    this.zones = zones.to_vec();
                    cx.notify();
                });
            });
        let new = (!self.drawn.is_empty())
            .then(|| PictureZone::new("new", "New", ZoneKind::Region, self.drawn.iter().copied()));
        let drawing = PictureZones::new("new-zone", new)
            .draw(ZoneKind::Region)
            .on_drawn(move |points, _, cx| {
                draws.update(cx, |this, cx| {
                    this.drawn = points.to_vec();
                    cx.notify();
                });
            });
        let still = PictureZones::new("still", self.zones.clone());
        page().child(
            row()
                .items_start()
                .gap(px(16.0))
                .child(camera(496.0).child(watched))
                .child(
                    col()
                        .gap(px(16.0))
                        .child(camera(496.0).child(drawing))
                        .child(camera(320.0).child(still)),
                ),
        )
    }
}

fn camera(width: f32) -> gpui::Div {
    div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(width * 9.0 / 16.0))
        .child(img(harbor()).size_full().object_fit(ObjectFit::Cover))
}
