//! Shapes of any kind on the map, as `GeoJsonLayer` of sokkel-ui.

use std::rc::Rc;

use gpui::{App, Hsla, Pixels, Point, Window};

use crate::geodesy::joined_bounds;
use crate::paint::{Sketch, Stroke, circle, disc, distance_to, holds, lines, shape};
use crate::{Drawn, MapBounds, MapColor, MapFeature, MapFrame, MapHit, MapPart, MapStop};

/// How far a shape answers the pointer past its edge.
const REACH: f32 = 3.0;

/// Points, lines and areas together in one color, such as a route with its stops or a track from a
/// file. A press on a shape selects it.
#[derive(Clone)]
pub struct ShapeLayer {
    shapes: Rc<[MapFeature]>,
    color: MapColor,
    radius: f32,
    width: f32,
    opacity: f32,
    visible: bool,
    interactive: bool,
}

impl ShapeLayer {
    pub fn new(shapes: impl Into<Rc<[MapFeature]>>) -> Self {
        Self {
            shapes: shapes.into(),
            color: "chart-1".into(),
            radius: 5.0,
            width: 2.0,
            opacity: 1.0,
            visible: true,
            interactive: true,
        }
    }

    pub fn color(mut self, color: impl Into<MapColor>) -> Self {
        self.color = color.into();
        self
    }

    /// The radius of its points.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// The width of its lines.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Whether the shapes react to the pointer.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }
}

type Line = Vec<Point<Pixels>>;

/// A shape on the screen.
struct Laid {
    nth: usize,
    areas: Vec<Vec<Line>>,
    edges: Vec<Line>,
    lines: Vec<Line>,
    points: Vec<Point<Pixels>>,
    /// 0 at rest, 1 under the pointer, 2 selected.
    state: usize,
}

impl MapPart for ShapeLayer {
    fn draw(self: Box<Self>, frame: &mut MapFrame, _: &mut Window, _: &mut App) -> Drawn {
        if !self.visible {
            return Drawn::new();
        }
        let t = frame.t.clone();
        let map = frame.map;
        let view = map.bounds;
        let laid: Vec<Laid> = self
            .shapes
            .iter()
            .enumerate()
            .map(|(nth, one)| {
                let areas = one.areas.iter().map(|rings| {
                    let near = rings[0][0].1;
                    rings.iter().map(|ring| map.ring(ring, near)).collect::<Vec<_>>()
                });
                let edges = one.areas.iter().flatten().flat_map(|ring| {
                    let shut: Vec<_> = ring.iter().chain(ring.first()).copied().collect();
                    map.line(&shut, ring[0].1)
                });
                Laid {
                    nth,
                    areas: areas.filter(|rings| !rings[0].is_empty()).collect(),
                    edges: edges.collect(),
                    lines: one.lines.iter().flat_map(|line| map.line(line, line[0].1)).collect(),
                    points: one
                        .points
                        .iter()
                        .filter(|at| map.sees(**at))
                        .map(|at| map.at(*at))
                        .collect(),
                    state: if frame.is_selected(&one.id, one.group.as_ref()) {
                        2
                    } else {
                        usize::from(self.interactive && frame.is_hovered(&one.id))
                    },
                }
            })
            .collect();

        let own = self.color.resolve(&t);
        let color = |state: usize| if state == 2 { t.color("map-selection") } else { own };
        let mut paths: Vec<(Sketch, Hsla)> = Vec::new();
        let mut add = |path: Option<Sketch>, color: Hsla| {
            paths.extend(path.map(|path| (path, color.opacity(self.opacity))));
        };
        let stroke = |all: &[Line], width: f32| lines(all.iter().map(Vec::as_slice), Stroke::new(width).round(), view);
        for one in &laid {
            let fill = shape(one.areas.iter().flatten().map(Vec::as_slice), view);
            add(fill, color(one.state).opacity([0.28, 0.38, 0.42][one.state]));
        }
        for one in &laid {
            if one.state == 2 {
                add(stroke(&one.edges, 5.0), t.color("card"));
            }
            add(stroke(&one.edges, [1.25, 2.0, 2.5][one.state]), color(one.state));
        }
        for one in &laid {
            add(
                stroke(&one.lines, self.width + [2.0, 3.0, 5.0][one.state]),
                t.color_at("card", 0.85),
            );
            add(
                stroke(&one.lines, self.width + [0.0, 1.0, 1.5][one.state]),
                color(one.state),
            );
        }
        let mut dots = Vec::new();
        for one in &laid {
            let radius = self.radius + [0.0, 1.5, 2.5][one.state];
            let ring = if one.state == 2 { 2.0 } else { 1.25 };
            dots.extend(one.points.iter().map(|at| (*at, radius, ring, color(one.state))));
        }
        let (card, opacity) = (t.color("card"), self.opacity);
        let drawn = Drawn::new().ink(move |brush| {
            for (path, color) in paths {
                brush.sketch(path, color);
            }
            for (at, radius, ring, color) in dots {
                disc(at, radius, color.opacity(0.95 * opacity), brush);
                circle(at, radius + ring / 2.0, ring, card.opacity(opacity), brush);
            }
        });
        if !self.interactive {
            return drawn;
        }
        let stops: Vec<_> = laid
            .iter()
            .filter_map(|one| {
                let of = &self.shapes[one.nth];
                let at = of.anchor().filter(|at| map.sees(*at))?;
                Some(MapStop {
                    id: of.id.clone(),
                    name: of.label.clone().unwrap_or_else(|| of.id.clone()),
                    at: map.at(at),
                })
            })
            .collect();
        drawn.stops(stops).hit(move |at| {
            // points lie over lines and those over areas
            let on_point = |one: &&Laid| {
                let away = one.points.iter().map(|point| (*point - at).magnitude() as f32);
                away.fold(f32::MAX, f32::min) <= self.radius + REACH
            };
            let on_line = |one: &&Laid| {
                one.lines
                    .iter()
                    .any(|line| distance_to(line, at) <= self.width / 2.0 + REACH)
            };
            let on_area = |one: &&Laid| one.areas.iter().any(|rings| holds(rings, at));
            let top = laid.iter().rev().find(on_point);
            let top = top.or_else(|| laid.iter().rev().find(on_line));
            let of = &self.shapes[top.or_else(|| laid.iter().rev().find(on_area))?.nth];
            Some(MapHit::new(of.id.clone()).group(of.group.clone()))
        })
    }

    fn bounds(&self) -> Option<MapBounds> {
        joined_bounds(self.shapes.iter().filter_map(MapFeature::bounds))
    }

    fn unreadable(&self) -> usize {
        self.shapes.iter().filter(|one| one.is_empty()).count()
    }
}
