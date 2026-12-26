//! A ruler on top of a map (sokkel-design `parts/map-ruler`).

use std::rc::Rc;

use gpui::{App, Context, Entity, Window, point, px};
use sokkel_gpui::{TextRole, icons, locale, phrase, word};

use crate::control::Heard;
use crate::paint::{Brush, Stroke, Tag, disc, lines};
use crate::{
    DistanceUnit, Drawn, MapButton, MapCorner, MapFrame, MapPart, Position, bearing, distance, format_bearing,
    format_distance_in, great_circle,
};

/// The measurement of a ruler: the distance along the great circle, and the initial bearing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    pub from: Position,
    pub to: Position,
    pub meters: f64,
    /// The bearing in degrees clockwise from north, at `from`.
    pub bearing: f64,
}

impl Measurement {
    pub fn between(from: Position, to: Position) -> Self {
        Self {
            from,
            to,
            meters: distance(from, to),
            bearing: bearing(from, to),
        }
    }
}

/// A ruler between two points. While it is on, a press sets the first point, and the line follows
/// the pointer. A second press sets the other point. Escape clears the measurement, and the next
/// Escape turns the ruler off.
#[derive(Clone)]
pub struct MapRuler {
    active: Option<bool>,
    default_active: bool,
    default_points: Option<(Position, Position)>,
    unit: DistanceUnit,
    corner: MapCorner,
    button: bool,
    turn: Option<Heard<bool>>,
    measure: Option<Heard<Option<Measurement>>>,
}

impl Default for MapRuler {
    fn default() -> Self {
        Self::new()
    }
}

impl MapRuler {
    pub fn new() -> Self {
        Self {
            active: None,
            default_active: false,
            default_points: None,
            unit: DistanceUnit::Km,
            corner: MapCorner::TopRight,
            button: true,
            turn: None,
            measure: None,
        }
    }

    /// Whether the ruler is on, when the app controls it.
    pub fn active(mut self, active: bool) -> Self {
        self.active = Some(active);
        self
    }

    /// Whether the ruler is on at the start, when it controls this itself.
    pub fn default_active(mut self, active: bool) -> Self {
        self.default_active = active;
        self
    }

    /// The two points of the measurement at the start.
    pub fn default_points(mut self, from: Position, to: Position) -> Self {
        self.default_points = Some((from, to));
        self
    }

    /// The unit of the distance.
    pub fn unit(mut self, unit: DistanceUnit) -> Self {
        self.unit = unit;
        self
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Whether the button shows. Set it to false for an app that turns the ruler on from its own
    /// toolbar.
    pub fn button(mut self, button: bool) -> Self {
        self.button = button;
        self
    }

    pub fn on_active_change(mut self, turn: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.turn = Some(Rc::new(turn));
        self
    }

    /// Called with each finished measurement, and with `None` when the user clears it.
    pub fn on_measure(mut self, measure: impl Fn(&Option<Measurement>, &mut Window, &mut App) + 'static) -> Self {
        self.measure = Some(Rc::new(measure));
        self
    }
}

/// The ruler as it stands between frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Laid {
    active: bool,
    from: Option<Position>,
    to: Option<Position>,
}

impl Laid {
    /// Sets the next point; what was measured is told once the second one is.
    fn press(&mut self, at: Position) -> Option<Measurement> {
        match (self.from, self.to) {
            (Some(from), None) => {
                self.to = Some(at);
                Some(Measurement::between(from, at))
            }
            _ => {
                self.from = Some(at);
                self.to = None;
                None
            }
        }
    }

    fn clear(&mut self) {
        (self.from, self.to) = (None, None);
    }
}

fn turn_to(laid: &Entity<Laid>, on: bool, heard: Option<&Heard<bool>>, window: &mut Window, cx: &mut App) {
    laid.update(cx, |laid, cx: &mut Context<Laid>| {
        laid.active = on;
        cx.notify();
    });
    if let Some(heard) = heard {
        heard(&on, window, cx);
    }
}

impl MapPart for MapRuler {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let laid = window.use_keyed_state("ruler", cx, |_, _| Laid {
            active: self.default_active,
            from: self.default_points.map(|(from, _)| from),
            to: self.default_points.map(|(_, to)| to),
        });
        let on = self.active.unwrap_or(laid.read(cx).active);
        let mut drawn = Drawn::new();
        if self.button {
            let (laid, turn) = (laid.clone(), self.turn.clone());
            let button = MapButton::new("ruler", word(cx, "mapRuler.measure"), icons::RULER)
                .pressed(on)
                .corner(self.corner)
                .on_click(move |_, window, cx| turn_to(&laid, !on, turn.as_ref(), window, cx));
            drawn = drawn.corner(self.corner, button);
        }
        if !on {
            // points it opens with wait until it is first on
            if self.default_points.is_none() || laid.read(cx).active {
                laid.update(cx, |laid, _| laid.clear());
            }
            return drawn;
        }
        laid.update(cx, |laid, _| laid.active = true);

        let now = *laid.read(cx);
        let (pressed, measure) = (laid.clone(), self.measure.clone());
        drawn = drawn.taps(move |at, window, cx| {
            let measured = pressed.update(cx, |laid, cx| {
                cx.notify();
                laid.press(at)
            });
            if let Some(measure) = &measure {
                measure(&measured, window, cx);
            }
        });
        let (left, measure, turn) = (laid, self.measure, self.turn);
        drawn = drawn.keys(move |key, window, cx| {
            if key != "escape" {
                return false;
            }
            if left.read(cx).from.is_none() {
                turn_to(&left, false, turn.as_ref(), window, cx);
                return true;
            }
            left.update(cx, |laid, cx| {
                laid.clear();
                cx.notify();
            });
            if let Some(measure) = &measure {
                measure(&None, window, cx);
            }
            true
        });
        let Some(from) = now.from else {
            return drawn;
        };
        let to = now.to.or_else(|| {
            frame
                .pointer
                .filter(|at| frame.map.on_earth(*at))
                .map(|at| frame.map.position(at))
        });
        if now.to.is_none() {
            drawn = drawn.watches();
        }

        let t = frame.t.clone();
        let view = frame.map.bounds;
        let look = t.paint("map-ruler.base.rest.line");
        let (ink, casing) = (look.ink.unwrap_or_default(), look.edge.unwrap_or_default());
        let card = t.color("card");
        let near = from.1;
        let way = to.map(|to| great_circle(from, to, 48));
        let ends: Vec<_> = [Some(from), to]
            .into_iter()
            .flatten()
            .filter(|at| frame.map.sees(*at))
            .map(|at| frame.map.at_near(at, near))
            .collect();
        let line = way.as_ref().map_or_else(Vec::new, |way| frame.map.line(way, near));
        let middle = line.first().map(|part| part[part.len() / 2]);
        let chip = to.zip(middle).map(|(to, middle)| {
            let measured = Measurement::between(from, to);
            let words = phrase(
                cx,
                "mapRuler.measured",
                &[
                    (
                        "distance",
                        format_distance_in(measured.meters, self.unit, locale(cx)).into(),
                    ),
                    ("bearing", format_bearing(measured.bearing).into()),
                ],
            );
            let tag = Tag::new(
                words,
                t.role(TextRole::Badge),
                t.paint("map-ruler.base.rest.chip"),
                &t,
                window,
            )
            .pad(6.0, 2.0)
            .radius(t.radius("control"))
            .raised(&t);
            let place = tag.centered(middle - point(px(0.0), px(8.0) + tag.size().height / 2.0));
            (tag, place)
        });
        drawn.over(move |window, cx| {
            let mut brush = Brush::new(window, cx);
            let whole = || line.iter().map(Vec::as_slice);
            if let Some(path) = lines(whole(), Stroke::new(4.0).round(), view) {
                brush.sketch(path, casing);
            }
            if let Some(path) = lines(whole(), Stroke::new(1.75).dash([3.0, 2.0]), view) {
                brush.sketch(path, ink);
            }
            for end in ends {
                disc(end, 5.0, card, &mut brush);
                disc(end, 3.5, ink, &mut brush);
            }
            if let Some((tag, place)) = chip {
                tag.paint(place, 1.0, window, cx);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_third_press_begins_again() {
        let mut laid = Laid::default();
        assert_eq!(laid.press((60.0, 5.0)), None);
        let measured = laid.press((61.0, 5.0)).unwrap();
        assert!((measured.meters - 111_195.0).abs() < 100.0 && measured.bearing.abs() < 1e-6);
        assert_eq!(laid.press((62.0, 5.0)), None);
        assert_eq!((laid.from, laid.to), (Some((62.0, 5.0)), None));
    }
}
