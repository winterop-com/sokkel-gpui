//! The data for the data layers: points, lines and areas with a value, from an app's own data or
//! from GeoJSON.

use std::collections::HashSet;
use std::rc::Rc;

use anyhow::{Context as _, Result};
use gpui::SharedString;
use serde_json::{Map, Value};

use crate::coverage::readable;
use crate::geodesy::{joined_bounds, shape_bounds, unbroken, wrap_longitude};
use crate::zone::centroid;
use crate::{MapBounds, MapValue, Position};

/// One thing on the map: points, lines and areas that belong together, their name, and the value
/// that sets their color in a scale.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapFeature {
    /// The id of the feature. It is unique in its layer, and the selection of the map uses it.
    pub id: SharedString,
    pub label: Option<SharedString>,
    pub value: MapValue,
    /// The value that sets its size, when the layer sizes its points.
    pub size: Option<f64>,
    /// The id of the thing that the feature is a part of. All features with the same id are
    /// selected together.
    pub group: Option<SharedString>,
    pub points: Vec<Position>,
    pub lines: Vec<Vec<Position>>,
    /// The polygons. Each is its outline and then its holes, as open rings.
    pub areas: Vec<Vec<Vec<Position>>>,
    /// The properties of the GeoJSON feature.
    pub properties: Map<String, Value>,
}

impl MapFeature {
    fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            ..Self::default()
        }
    }

    pub fn point(id: impl Into<SharedString>, at: Position) -> Self {
        let mut one = Self::new(id);
        one.add_point(at);
        one
    }

    pub fn line(id: impl Into<SharedString>, line: impl IntoIterator<Item = Position>) -> Self {
        let mut one = Self::new(id);
        one.add_line(line.into_iter().collect());
        one
    }

    /// One area inside an outline, which can be closed or open.
    pub fn area(id: impl Into<SharedString>, outline: impl IntoIterator<Item = Position>) -> Self {
        let mut one = Self::new(id);
        one.add_area(vec![outline.into_iter().collect()]);
        one
    }

    /// Reads a GeoJSON feature. The id is its `id`, or the property `key` when it has none. The
    /// label is its `name`. It ignores geometry that it cannot read.
    pub fn from_geojson(feature: &Value, key: Option<&str>) -> Option<Self> {
        let said = |value: &Value| match value {
            Value::String(text) => Some(text.clone().into()),
            Value::Number(number) => Some(number.to_string().into()),
            _ => None,
        };
        let properties = feature["properties"].as_object().cloned().unwrap_or_default();
        let id: SharedString = said(&feature["id"]).or_else(|| said(properties.get(key?)?))?;
        let mut one = Self::new(id);
        one.label = properties.get("name").and_then(said);
        one.properties = properties;
        one.add_geometry(&feature["geometry"]);
        Some(one)
    }

    /// Reads the features of a GeoJSON collection that have an id.
    pub fn collection(text: &str, key: Option<&str>) -> Result<Vec<Self>> {
        let value: Value = serde_json::from_str(text).context("the features are no JSON")?;
        let features = value["features"].as_array().context("the collection has no features")?;
        Ok(features.iter().filter_map(|one| Self::from_geojson(one, key)).collect())
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The value that sets the color in a scale.
    pub fn value(mut self, value: impl Into<MapValue>) -> Self {
        self.value = value.into();
        self
    }

    pub fn size(mut self, size: f64) -> Self {
        self.size = Some(size);
        self
    }

    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    fn add_point(&mut self, at: Position) {
        if readable(at) {
            self.points.push(at);
        }
    }

    fn add_line(&mut self, mut line: Vec<Position>) {
        line.retain(|at| readable(*at));
        unbroken(&mut line, None);
        if line.len() > 1 {
            self.lines.push(line);
        }
    }

    /// Rings of at least three positions, open, their longitudes running on past 180.
    fn add_area(&mut self, rings: Vec<Vec<Position>>) {
        let mut near = None;
        let mut read = Vec::new();
        for (nth, mut ring) in rings.into_iter().enumerate() {
            ring.retain(|at| readable(*at));
            if ring.len() > 1 && ring.first() == ring.last() {
                ring.pop();
            }
            unbroken(&mut ring, near);
            if ring.len() >= 3 {
                near = near.or(Some(ring[0].1));
                read.push(ring);
            } else if nth == 0 {
                return;
            }
        }
        if !read.is_empty() {
            self.areas.push(read);
        }
    }

    fn add_geometry(&mut self, geometry: &Value) {
        fn position(at: &Value) -> Position {
            let side = |nth: usize| at[nth].as_f64().unwrap_or(f64::NAN);
            (side(1), side(0))
        }
        fn all<T>(of: &Value, each: impl Fn(&Value) -> T) -> Vec<T> {
            of.as_array().into_iter().flatten().map(each).collect()
        }
        let line = |of: &Value| all(of, position);
        let area = |of: &Value| all(of, line);
        let at = &geometry["coordinates"];
        match geometry["type"].as_str() {
            Some("Point") => self.add_point(position(at)),
            Some("MultiPoint") => line(at).into_iter().for_each(|one| self.add_point(one)),
            Some("LineString") => self.add_line(line(at)),
            Some("MultiLineString") => area(at).into_iter().for_each(|one| self.add_line(one)),
            Some("Polygon") => self.add_area(area(at)),
            Some("MultiPolygon") => all(at, area).into_iter().for_each(|one| self.add_area(one)),
            Some("GeometryCollection") => {
                for part in geometry["geometries"].as_array().into_iter().flatten() {
                    self.add_geometry(part);
                }
            }
            _ => {}
        }
    }

    /// Whether the feature has nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty() && self.lines.is_empty() && self.areas.is_empty()
    }

    pub fn bounds(&self) -> Option<MapBounds> {
        let points = self.points.iter().filter_map(|at| shape_bounds([*at]));
        let lines = self.lines.iter().filter_map(|line| shape_bounds(line.iter().copied()));
        let areas = self
            .areas
            .iter()
            .filter_map(|rings| shape_bounds(rings[0].iter().copied()));
        joined_bounds(points.chain(lines).chain(areas))
    }

    /// The position for a card that points at the feature. It is the middle of its largest area,
    /// always inside that area. Without areas, it is the middle position of the line with the most
    /// positions, or the first point.
    pub fn anchor(&self) -> Option<Position> {
        let areas = self.areas.iter().map(|rings| (centroid(&rings[0]).0, rings));
        if let Some((_, rings)) = areas.max_by(|a, b| a.0.total_cmp(&b.0)) {
            let (lat, lon) = inside(rings);
            return Some((lat, if lon.abs() <= 180.0 { lon } else { wrap_longitude(lon) }));
        }
        let line = self.lines.iter().max_by_key(|line| line.len());
        line.map(|line| line[line.len() / 2]).or(self.points.first().copied())
    }
}

/// A point inside a polygon: the middle of its area, or of its widest stretch at that height where
/// the middle lies outside.
fn inside(rings: &[Vec<Position>]) -> Position {
    let (_, (lat, lon)) = centroid(&rings[0]);
    let mut crossings: Vec<f64> = Vec::new();
    for ring in rings {
        for (nth, a) in ring.iter().enumerate() {
            let b = ring[(nth + 1) % ring.len()];
            if (a.0 > lat) != (b.0 > lat) {
                crossings.push(a.1 + (b.1 - a.1) * (lat - a.0) / (b.0 - a.0));
            }
        }
    }
    crossings.sort_by(f64::total_cmp);
    let spans = crossings.as_chunks::<2>().0;
    if spans.iter().any(|[from, to]| (*from..=*to).contains(&lon)) {
        return (lat, lon);
    }
    let widest = spans.iter().max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
    (lat, widest.map_or(lon, |[from, to]| (from + to) / 2.0))
}

/// The bounds of the features with these ids, to fit them on the map.
pub fn bounds_of_ids(features: &[MapFeature], ids: impl IntoIterator<Item = impl AsRef<str>>) -> Option<MapBounds> {
    let ids: HashSet<String> = ids.into_iter().map(|id| id.as_ref().to_owned()).collect();
    let named = features.iter().filter(|one| ids.contains(one.id.as_ref()));
    joined_bounds(named.filter_map(MapFeature::bounds))
}

/// The countries of the world, from Natural Earth at 1:110m, in the public domain. The id of each
/// is its ISO 3166-1 alpha-3 code (`NOR`), or the code from Natural Earth when it has none. The
/// label is its English name. The smallest countries and Antarctica are not included.
pub fn world_countries() -> Rc<[MapFeature]> {
    thread_local! {
        static COUNTRIES: Rc<[MapFeature]> =
            MapFeature::collection(include_str!("../assets/world.json"), None).expect("the world the crate carries").into();
    }
    COUNTRIES.with(Rc::clone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_feature_says_who_it_is() {
        let named =
            json!({"id": 7, "properties": {"name": "Harbor"}, "geometry": {"type": "Point", "coordinates": [5, 60]}});
        let one = MapFeature::from_geojson(&named, None).unwrap();
        assert_eq!(
            (one.id.as_ref(), one.label.as_deref(), one.points[0]),
            ("7", Some("Harbor"), (60.0, 5.0))
        );
        let keyed = json!({"properties": {"code": "h"}, "geometry": null});
        let one = MapFeature::from_geojson(&keyed, Some("code")).unwrap();
        assert!(one.id == "h" && one.is_empty());
        assert!(MapFeature::from_geojson(&keyed, None).is_none());
    }

    #[test]
    fn a_collection_of_geometries_is_one_feature() {
        let mixed = json!({"id": "a", "geometry": {"type": "GeometryCollection", "geometries": [
            {"type": "LineString", "coordinates": [[0, 0], [1, 1], ["x", 2]]},
            {"type": "MultiPoint", "coordinates": [[2, 2], [3, 95]]},
            {"type": "Polygon", "coordinates": [[[0, 0], [4, 0], [4, 4], [0, 0]], [[1, 1], [1, 1]]]}
        ]}});
        let one = MapFeature::from_geojson(&mixed, None).unwrap();
        assert_eq!((one.lines[0].len(), one.points.len(), one.areas[0].len()), (2, 1, 1));
        assert_eq!(one.areas[0][0].len(), 3, "open");
        assert_eq!(one.bounds(), Some([0.0, 0.0, 4.0, 4.0]));
    }

    #[test]
    fn a_card_points_inside_an_area_whose_middle_is_not() {
        // a horseshoe, open to the north
        let shoe = [
            (0.0, 0.0),
            (0.0, 10.0),
            (10.0, 10.0),
            (10.0, 8.0),
            (1.0, 8.0),
            (1.0, 2.0),
            (10.0, 2.0),
            (10.0, 0.0),
        ];
        let (_, lon) = MapFeature::area("shoe", shoe).anchor().unwrap();
        assert!(!(2.0..=8.0).contains(&lon));
        let square = MapFeature::area("square", [(0.0, 0.0), (0.0, 4.0), (4.0, 4.0), (4.0, 0.0)]);
        assert_eq!(square.anchor(), Some((2.0, 2.0)));
    }

    #[test]
    fn the_countries_are_known_by_their_codes() {
        let world = world_countries();
        let norway = world.iter().find(|one| one.id == "NOR").unwrap();
        assert_eq!(norway.label.as_deref(), Some("Norway"));
        let [west, south, east, north] = bounds_of_ids(&world, ["NOR", "SWE"]).unwrap();
        assert!(west > 0.0 && south > 50.0 && east < 35.0 && north < 82.0);
        assert_eq!(bounds_of_ids(&world, ["???"]), None);
    }
}
