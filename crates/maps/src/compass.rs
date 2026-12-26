//! A compass among the buttons of a map (sokkel-design `parts/map-compass`).

use gpui::{App, LineJoin, PathBuilder, PathStyle, StrokeOptions, Window, canvas, point, prelude::*, px};
use sokkel_gpui::phrase;

use crate::{Drawn, MapButton, MapCorner, MapFrame, MapPart, format_bearing};

/// A needle that points north when the map turns. A press turns the map back to north.
#[derive(Clone, Copy, Debug)]
pub struct MapCompass {
    corner: MapCorner,
}

impl Default for MapCompass {
    fn default() -> Self {
        Self::new()
    }
}

impl MapCompass {
    pub fn new() -> Self {
        Self {
            corner: MapCorner::TopRight,
        }
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }
}

/// The needle in a 24 square, pointing up.
const NEEDLE: [(f32, f32); 4] = [(12.0, 2.0), (19.0, 21.0), (12.0, 17.0), (5.0, 21.0)];

impl MapPart for MapCompass {
    fn draw(self: Box<Self>, frame: &mut MapFrame, _: &mut Window, cx: &mut App) -> Drawn {
        let bearing = frame.map.camera.bearing;
        let said = format_bearing(bearing);
        let label = phrase(cx, "mapCompass.resetNorth", &[("bearing", said.into())]);
        let ink = frame.t.paint("map-compass.base.rest.needle").ink;
        let needle = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let unit = bounds.size.width / 24.0;
                let (sin, cos) = (-bearing as f32).to_radians().sin_cos();
                let points = NEEDLE.map(|(x, y)| {
                    let (x, y) = (x - 12.0, y - 12.0);
                    bounds.center() + point(unit * (x * cos - y * sin), unit * (x * sin + y * cos))
                });
                let edge = StrokeOptions {
                    line_width: (unit * 2.0).as_f32(),
                    line_join: LineJoin::Round,
                    ..StrokeOptions::default()
                };
                for style in [PathStyle::Fill(Default::default()), PathStyle::Stroke(edge)] {
                    let mut path = PathBuilder::fill().with_style(style);
                    path.add_polygon(&points, true);
                    if let (Ok(path), Some(ink)) = (path.build(), ink) {
                        window.paint_path(path, ink);
                    }
                }
            },
        )
        .size(px(16.0));
        let state = frame.state.clone();
        let button = MapButton::drawn("compass", label, needle)
            .corner(self.corner)
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.turn_to(0.0, cx)));
        Drawn::new().corner(self.corner, button)
    }
}
