//! Sets a position without a pointer (sokkel-design `parts/map-middle`).

use std::rc::Rc;

use gpui::{App, Pixels, Point, SharedString, Window, point, px};
use sokkel_gpui::{icons, spoken};

use crate::control::{Heard, MapButton};
use crate::paint::{Brush, Stroke, lines};
use crate::{Drawn, MapCorner, MapFrame, MapPart, Position};

/// Where an arm of the cross begins and ends, from the middle.
const ARM: [f32; 2] = [4.0, 14.0];

/// A cross in the middle of the map, and a button that takes the position below the cross. The user
/// moves the map below the cross. The part keeps no position: the app gets it and draws its own
/// point.
pub struct MapMiddle {
    label: SharedString,
    corner: MapCorner,
    take: Option<Heard<Position>>,
    taken_message: Option<SharedString>,
}

impl MapMiddle {
    /// A part with a button. `label` tells what the button does, such as "Moor here".
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            corner: MapCorner::TopLeft,
            take: None,
            taken_message: None,
        }
    }

    /// The corner of the map for the button.
    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Called with the position below the cross on a press of the button.
    pub fn on_take(mut self, take: impl Fn(&Position, &mut Window, &mut App) + 'static) -> Self {
        self.take = Some(Rc::new(take));
        self
    }

    /// The words that a screen reader says after each press, such as "The mooring is set". A person who does not see
    /// the new point needs them. Without them, the part says nothing.
    pub fn taken_message(mut self, message: impl Into<SharedString>) -> Self {
        self.taken_message = Some(message.into());
        self
    }
}

fn arms(middle: Point<Pixels>) -> [[Point<Pixels>; 2]; 4] {
    [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]
        .map(|(x, y)| ARM.map(|far| middle + point(px(x * far), px(y * far))))
}

impl MapPart for MapMiddle {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let look = frame.t.paint("map-middle.base.rest.cross");
        let view = frame.map.bounds;
        let (state, take) = (frame.state.clone(), self.take);
        let taken = window.use_keyed_state("taken", cx, |_, _| 0);
        let said = self.taken_message.map(|message| {
            let times = *taken.read(cx);
            let message = if times == 0 { SharedString::default() } else { message };
            spoken("taken", message).again(times)
        });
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
                taken.update(cx, |times, cx| {
                    *times += 1;
                    cx.notify();
                });
            });
        let drawn = Drawn::new().corner(self.corner, button);
        let drawn = said.into_iter().fold(drawn, Drawn::child);
        drawn.over(move |window, cx| {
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
