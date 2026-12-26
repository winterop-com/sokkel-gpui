//! The position of the pointer on a map, after its scale (sokkel-design `parts/map-coordinates`).

use std::rc::Rc;

use gpui::{App, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{PaintExt, TextExt, TextRole, col, locale, word};

use crate::control::plate;
use crate::{
    CoordinateFormat, DistanceUnit, Drawn, Hemispheres, MapCorner, MapFrame, MapPart, Position, format_coordinates_in,
    scale_bar_in,
};

/// The longest the scale bar grows.
const SCALE: f64 = 96.0;

/// The position of the pointer, with the latitude first, after a scale bar with a round length.
#[derive(Clone)]
pub struct MapCoordinates {
    corner: MapCorner,
    format: CoordinateFormat,
    write: Option<Rc<dyn Fn(Position) -> SharedString>>,
    scale: bool,
    unit: DistanceUnit,
}

impl Default for MapCoordinates {
    fn default() -> Self {
        Self::new()
    }
}

impl MapCoordinates {
    pub fn new() -> Self {
        Self {
            corner: MapCorner::BottomLeft,
            format: CoordinateFormat::Decimal,
            write: None,
            scale: true,
            unit: DistanceUnit::Km,
        }
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    pub fn format(mut self, format: CoordinateFormat) -> Self {
        self.format = format;
        self
    }

    /// Writes the position in place of the format, for a reference system that the map does not
    /// know.
    pub fn format_position(mut self, write: impl Fn(Position) -> SharedString + 'static) -> Self {
        self.write = Some(Rc::new(write));
        self
    }

    /// Whether the scale bar shows.
    pub fn scale(mut self, scale: bool) -> Self {
        self.scale = scale;
        self
    }

    /// The unit of the scale bar.
    pub fn unit(mut self, unit: DistanceUnit) -> Self {
        self.unit = unit;
        self
    }
}

impl MapPart for MapCoordinates {
    fn draw(self: Box<Self>, frame: &mut MapFrame, _: &mut Window, cx: &mut App) -> Drawn {
        let t = &frame.t;
        let paint = |piece: &str| t.paint(&format!("map-coordinates.base.{piece}"));
        let (text, look) = match frame.pointer.filter(|at| frame.map.on_earth(*at)) {
            Some(at) => {
                let at = frame.map.position(at);
                let text = match &self.write {
                    Some(write) => write(at),
                    None => format_coordinates_in(at, self.format, &Hemispheres::said(cx), locale(cx)).into(),
                };
                (text, "rest.position")
            }
            None => (word(cx, "mapCoordinates.offscreen"), "offscreen.position"),
        };
        let bar = scale_bar_in(frame.map.meters_per_pixel(), 1.0, self.unit, SCALE, locale(cx)).filter(|_| self.scale);
        let scale = paint("rest.scale");
        let role = t.role(TextRole::TwoXs);
        let chip = plate(paint("rest.container"), t.radius("control"), t)
            .id("coordinates")
            .role(Role::Group)
            .aria_label(word(cx, "mapCoordinates.label"))
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(8.0))
            .py(px(4.0))
            .text_role(t, TextRole::Xs)
            .tabular()
            .when_some(bar, |chip, (width, words)| {
                chip.child(
                    col()
                        .flex_none()
                        .gap(px(2.0))
                        .text_role(t, TextRole::TwoXs)
                        .line_height(px(role.size))
                        .paint(scale)
                        .child(words)
                        .child(
                            div()
                                .w(px(width))
                                .h(px(4.0))
                                .border_x_1()
                                .border_b_1()
                                .when_some(scale.rule, |bar, rule| bar.border_color(rule)),
                        ),
                )
            })
            .child(
                div()
                    .min_w(px(176.0))
                    .whitespace_nowrap()
                    .paint(paint(look))
                    .child(text),
            );
        Drawn::new().corner(self.corner, chip).watches()
    }
}
