//! Sets a place without a pointer (sokkel-design `parts/map-middle`).

use std::rc::Rc;

use gpui::{App, Pixels, Point, SharedString, Window, point, px};
use sokkel_gpui::icons;

use crate::control::{Heard, MapButton};
use crate::paint::{Brush, Stroke, lines};
use crate::{Drawn, MapCorner, MapFrame, MapPart, Position};

/// Where an arm of the cross begins and ends, from the middle.
const ARM: [f32; 2] = [4.0, 14.0];

/// A cross in the middle of the map, which the reader moves the map under, and a button that takes
/// the place it stands on. It keeps nothing: the app draws what it is told, as a point of its own.
pub struct MapMiddle {
    label: SharedString,
    corner: MapCorner,
    take: Option<Heard<Position>>,
}

impl MapMiddle {
    /// `label` is what taking the place does, such as "Moor here".
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            corner: MapCorner::TopLeft,
            take: None,
        }
    }

    /// Where the button stands.
    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Hears the position under the cross as the button is pressed.
    pub fn on_take(mut self, take: impl Fn(&Position, &mut Window, &mut App) + 'static) -> Self {
        self.take = Some(Rc::new(take));
        self
    }
}

fn arms(middle: Point<Pixels>) -> [[Point<Pixels>; 2]; 4] {
    [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]
        .map(|(x, y)| ARM.map(|far| middle + point(px(x * far), px(y * far))))
}

impl MapPart for MapMiddle {
    fn draw(self: Box<Self>, frame: &mut MapFrame, _: &mut Window, _: &mut App) -> Drawn {
        let look = frame.t.paint("map-middle.base.rest.cross");
        let view = frame.map.bounds;
        let (state, take) = (frame.state.clone(), self.take);
        let button = MapButton::new("middle", self.label, icons::CROSSHAIR)
            .corner(self.corner)
            .worded()
            .on_click(move |_, window, cx| {
                // as the map stands when it is pressed, which may be further on than when it was drawn
                let Some(map) = state.read(cx).projection() else {
                    return;
                };
                if let Some(take) = &take {
                    take(&map.position(map.bounds.center()), window, cx);
                }
            });
        Drawn::new().corner(self.corner, button).over(move |window, cx| {
            let arms = arms(view.center());
            let mut brush = Brush::new(window, cx);
            for (width, ink) in [(4.0, look.edge), (2.0, look.ink)] {
                let cross = lines(arms.iter().map(<[_; 2]>::as_slice), Stroke::new(width).round(), view);
                if let (Some(cross), Some(ink)) = (cross, ink) {
                    brush.sketch(cross, ink);
                }
            }
        })
    }
}
