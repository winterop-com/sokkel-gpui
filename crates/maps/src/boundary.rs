//! Areas in the color of their values, as `BoundaryLayer` and `CountryLayer` of sokkel-ui.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{App, Hsla, Pixels, Point, SharedString, Window, point, px, size};
use sokkel_gpui::{Paint, Tokens, mix_oklab};

use crate::geodesy::joined_bounds;
use crate::paint::{Sketch, Stroke, Tag, distance_to, holds, lines, shape};
use crate::scale::no_data_hatch;
use crate::zone::{hatch, small};
use crate::{
    AreaEmphasis, ColorScale, Drawn, MapBounds, MapColor, MapFeature, MapFrame, MapHit, MapPart, MapStop, MapValue,
    world_countries,
};

/// How much of its class's color an area carries.
const FILL: f32 = 0.88;

/// Areas on the map. With a scale, each area has the color of its value, and an area without a
/// value is hatched. Without a scale, each area has a light tint and a clear line, so that the
/// selected and the highlighted areas are easy to see. A press inside an area selects it.
#[derive(Clone)]
pub struct BoundaryLayer {
    areas: Rc<[MapFeature]>,
    values: Option<Rc<HashMap<SharedString, MapValue>>>,
    scale: Option<ColorScale>,
    unvalued: bool,
    color: Option<MapColor>,
    opacity: f32,
    visible: bool,
    interactive: bool,
    labels: bool,
    highlighted: HashSet<SharedString>,
}

impl BoundaryLayer {
    pub fn new(areas: impl Into<Rc<[MapFeature]>>) -> Self {
        Self {
            areas: areas.into(),
            values: None,
            scale: None,
            unvalued: true,
            color: None,
            opacity: 1.0,
            visible: true,
            interactive: true,
            labels: false,
            highlighted: HashSet::new(),
        }
    }

    /// The countries of the world, by their three-letter codes.
    pub fn countries() -> Self {
        Self::new(world_countries())
    }

    /// The color scale for the value of each area.
    pub fn scale(mut self, scale: ColorScale) -> Self {
        self.scale = Some(scale);
        self
    }

    /// The values by the ids of the areas, in place of the areas' own values. Use it when the
    /// outlines stay and the values change.
    pub fn values<K, V>(mut self, values: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: Into<SharedString>,
        V: Into<MapValue>,
    {
        let values = values.into_iter().map(|(id, value)| (id.into(), value.into()));
        self.values = Some(Rc::new(values.collect()));
        self
    }

    /// Whether the areas without a value in the scale show, with hatching.
    pub fn unvalued(mut self, shown: bool) -> Self {
        self.unvalued = shown;
        self
    }

    /// The tint of the plain areas, without a scale.
    pub fn color(mut self, color: impl Into<MapColor>) -> Self {
        self.color = Some(color.into());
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

    /// Whether the areas react to the pointer.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Shows the name of each area inside it when there is room. The largest areas are first.
    pub fn labels(mut self, labels: bool) -> Self {
        self.labels = labels;
        self
    }

    /// The areas with the middle emphasis, between the selected area and the others, such as the
    /// areas next to it.
    pub fn highlighted(mut self, ids: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.highlighted = ids.into_iter().map(Into::into).collect();
        self
    }

    fn value<'a>(&'a self, area: &'a MapFeature) -> &'a MapValue {
        const NONE: &MapValue = &MapValue::None;
        match &self.values {
            Some(values) => values.get(&area.id).unwrap_or(NONE),
            None => &area.value,
        }
    }

    /// Whether an area is drawn at all.
    fn shows(&self, area: &MapFeature) -> bool {
        let valued = || match &self.scale {
            Some(scale) => scale.class_of(self.value(area)).is_some(),
            None => true,
        };
        !area.areas.is_empty() && (self.unvalued || valued())
    }
}

type Ring = Vec<Point<Pixels>>;

/// An area on the screen.
struct Laid {
    nth: usize,
    polygons: Vec<Vec<Ring>>,
    edges: Vec<Ring>,
    selected: bool,
    highlighted: bool,
    hovered: bool,
}

impl Laid {
    /// Where the name and the keyboard go to it, when that shows.
    fn middle(&self, area: &MapFeature, frame: &MapFrame) -> Option<Point<Pixels>> {
        let at = area.anchor()?;
        let place = frame.map.at(at);
        (frame.map.sees(at) && frame.map.bounds.contains(&place)).then_some(place)
    }

    /// How large it is on the screen.
    fn room(&self) -> gpui::Size<Pixels> {
        let points = self.polygons.iter().flat_map(|rings| &rings[0]);
        let wide = points.fold(None, |all: Option<[Pixels; 4]>, at| {
            let [l, t, r, b] = all.unwrap_or([at.x, at.y, at.x, at.y]);
            Some([l.min(at.x), t.min(at.y), r.max(at.x), b.max(at.y)])
        });
        wide.map_or_else(Default::default, |[l, t, r, b]| size(r - l, b - t))
    }
}

impl MapPart for BoundaryLayer {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, _: &mut App) -> Drawn {
        if !self.visible {
            return Drawn::new();
        }
        let t = frame.t.clone();
        let map = frame.map;
        let view = map.bounds;
        let laid: Vec<Laid> = self
            .areas
            .iter()
            .enumerate()
            .filter(|(_, area)| self.shows(area))
            .filter_map(|(nth, area)| {
                let mut polygons = Vec::new();
                let mut edges = Vec::new();
                for rings in &area.areas {
                    let near = rings[0][0].1;
                    let on_screen: Vec<Ring> = rings.iter().map(|ring| map.ring(ring, near)).collect();
                    let Some(around) = extent(&on_screen[0]) else {
                        continue;
                    };
                    if !around.dilate(px(4.0)).intersects(&view) {
                        continue;
                    }
                    for ring in rings {
                        let shut: Vec<_> = ring.iter().chain(ring.first()).copied().collect();
                        edges.extend(map.line(&shut, near));
                    }
                    polygons.push(on_screen);
                }
                (!polygons.is_empty()).then(|| Laid {
                    nth,
                    polygons,
                    edges,
                    selected: frame.is_selected(&area.id, area.group.as_ref()),
                    highlighted: self.highlighted.contains(&area.id),
                    hovered: self.interactive && frame.is_hovered(&area.id),
                })
            })
            .collect();

        let mut paths: Vec<(Sketch, Hsla)> = Vec::new();
        let mut add = |path: Option<Sketch>, color: Hsla| {
            paths.extend(path.map(|path| (path, color.opacity(self.opacity))));
        };
        let fill = |one: &Laid| shape(one.polygons.iter().flatten().map(Vec::as_slice), view);
        for one in &laid {
            let Some(scale) = &self.scale else {
                let (color, wash) = self.wash(one, &t);
                add(fill(one), color.opacity(wash));
                continue;
            };
            match scale.color_of(self.value(&self.areas[one.nth])) {
                Some(color) => add(fill(one), color.resolve(&t).opacity(FILL)),
                None => {
                    add(fill(one), t.color_at("muted", FILL));
                    let hatched: Vec<Ring> = one.polygons.iter().flat_map(|rings| hatch(rings, view)).collect();
                    let hatched = lines(hatched.iter().map(Vec::as_slice), Stroke::new(1.0), view);
                    add(hatched, no_data_hatch(&t).opacity(FILL));
                }
            }
        }
        let edge = |one: &Laid, width: f32| lines(one.edges.iter().map(Vec::as_slice), Stroke::new(width), view);
        let (line, width) = if self.scale.is_some() {
            (mix_oklab(t.color("foreground"), t.color("card"), 0.22), 0.8)
        } else {
            (AreaEmphasis::Plain.line().resolve(&t), 1.0)
        };
        let all = laid.iter().flat_map(|one| &one.edges).map(Vec::as_slice);
        add(lines(all, Stroke::new(width), view), line);
        // what stands out is drawn over its neighbors' lines, the selected one last
        for one in laid.iter().filter(|one| one.hovered && !one.selected) {
            add(edge(one, 1.25), t.color_at("foreground", 0.75));
        }
        for one in laid.iter().filter(|one| one.highlighted && !one.selected) {
            add(edge(one, 1.25), t.color_at("map-highlight", 0.9));
        }
        for one in laid.iter().filter(|one| one.selected) {
            add(edge(one, 5.0), t.color("card"));
            add(edge(one, 2.5), t.color("map-selection"));
        }

        let mut tags = Vec::new();
        if self.labels {
            let mut named: Vec<_> = laid
                .iter()
                .filter_map(|one| {
                    let area = &self.areas[one.nth];
                    Some((one.room(), area.label.clone()?, one.middle(area, frame)?))
                })
                .collect();
            let extent = |room: &gpui::Size<Pixels>| room.width.as_f32() * room.height.as_f32();
            named.sort_by(|a, b| extent(&b.0).total_cmp(&extent(&a.0)));
            for (room, name, middle) in named {
                let look = Paint {
                    ink: Some(mix_oklab(t.color("foreground"), t.color("card"), 0.88)),
                    ..Paint::default()
                };
                let tag = Tag::new(name, small(&t), look, &t, window);
                let place = tag.centered(middle);
                if place.size.width < room.width && place.size.height < room.height && frame.take(place, false) {
                    tags.push((tag, place));
                }
            }
        }

        let mut drawn = Drawn::new().ink(move |brush| {
            for (path, color) in paths {
                brush.sketch(path, color);
            }
        });
        if !tags.is_empty() {
            drawn = drawn.over(move |window, cx| {
                for (tag, place) in tags {
                    tag.paint(place, 1.0, window, cx);
                }
            });
        }
        if !self.interactive {
            return drawn;
        }
        let stops: Vec<_> = laid
            .iter()
            .filter_map(|one| {
                let area = &self.areas[one.nth];
                Some(MapStop {
                    id: area.id.clone(),
                    name: area.label.clone().unwrap_or_else(|| area.id.clone()),
                    at: one.middle(area, frame)?,
                })
            })
            .collect();
        drawn.stops(stops).hit(move |at| {
            let near = |one: &&Laid| {
                one.polygons.iter().any(|rings| holds(rings, at))
                    || one.selected && one.edges.iter().any(|line| distance_to(line, at) <= 2.0)
            };
            let over = laid.iter().rev().find(near)?;
            let area = &self.areas[over.nth];
            Some(MapHit::new(area.id.clone()).group(area.group.clone()))
        })
    }

    fn bounds(&self) -> Option<MapBounds> {
        let shown = self.areas.iter().filter(|area| self.shows(area));
        joined_bounds(shown.filter_map(MapFeature::bounds))
    }

    fn unreadable(&self) -> usize {
        self.areas.iter().filter(|area| area.areas.is_empty()).count()
    }
}

impl BoundaryLayer {
    /// What a plain area is washed in, and how much of it.
    fn wash(&self, one: &Laid, t: &Tokens) -> (Hsla, f32) {
        let emphasis = match (one.selected, one.highlighted) {
            (true, _) => AreaEmphasis::Selected,
            (_, true) => AreaEmphasis::Highlighted,
            _ => AreaEmphasis::Plain,
        };
        let (token, wash) = emphasis.wash();
        let more = match (emphasis, one.hovered) {
            (AreaEmphasis::Selected, _) | (_, false) => 0.0,
            (AreaEmphasis::Highlighted, _) => 0.08,
            (AreaEmphasis::Plain, _) => 0.09,
        };
        let own = self.color.as_ref().filter(|_| emphasis == AreaEmphasis::Plain);
        (own.map_or_else(|| t.color(token), |own| own.resolve(t)), wash + more)
    }
}

/// The box round some points.
fn extent(points: &[Point<Pixels>]) -> Option<gpui::Bounds<Pixels>> {
    let mut points = points.iter();
    let first = *points.next()?;
    let (from, upto) = points.fold((first, first), |(a, b), at| {
        (point(a.x.min(at.x), a.y.min(at.y)), point(b.x.max(at.x), b.y.max(at.y)))
    });
    Some(gpui::Bounds::from_corners(from, upto))
}
