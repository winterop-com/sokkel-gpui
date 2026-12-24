//! The places records are made at, as the web's `data/geo.ts`: the country, its regions with their
//! boundaries, and the sites, one of them with a position that cannot be read.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::Value;
use sokkel_gpui_maps::MapFeature;

pub const COUNTRY: &str = "liberia";
pub const COUNTRY_NAME: &str = "Liberia";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    Country,
    Region,
    Site,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Country => "Country",
            Level::Region => "Region",
            Level::Site => "Site",
        }
    }
}

/// A place in the hierarchy: the country, a region or a site.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub level: Level,
    /// The region a site is in, or the country a region is in.
    pub parent: Option<String>,
    /// A site's position as longitude and latitude, `None` where it cannot be read.
    pub position: Option<(f64, f64)>,
}

struct Geo {
    places: Vec<Place>,
    by_id: HashMap<String, usize>,
}

const REGIONS: &str = include_str!("../../data/regions.json");

fn features(file: &str) -> Vec<Value> {
    let mut file: Value = serde_json::from_str(file).unwrap_or_default();
    match file["features"].take() {
        Value::Array(features) => features,
        _ => Vec::new(),
    }
}

fn geo() -> &'static Geo {
    static GEO: OnceLock<Geo> = OnceLock::new();
    GEO.get_or_init(|| {
        let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let regions = features(REGIONS);
        let regions = regions.iter().map(|region| Place {
            id: word(&region["id"]),
            name: word(&region["properties"]["name"]),
            level: Level::Region,
            parent: Some(COUNTRY.to_owned()),
            position: None,
        });
        let mut regions: Vec<Place> = regions.collect();
        regions.sort_by(|a, b| a.name.cmp(&b.name));
        let sites = features(include_str!("../../data/places.json"));
        let sites = sites.iter().map(|site| {
            let at = &site["geometry"]["coordinates"];
            Place {
                id: word(&site["id"]),
                name: word(&site["properties"]["name"]),
                level: Level::Site,
                parent: site["properties"]["region"].as_str().map(str::to_owned),
                position: at[0].as_f64().zip(at[1].as_f64()),
            }
        });
        let mut sites: Vec<Place> = sites.collect();
        // one site whose position came back unreadable, as data from the field sometimes does
        sites.push(Place {
            id: "bong/tern-landing".into(),
            name: "Tern Landing".into(),
            level: Level::Site,
            parent: Some("bong".into()),
            position: None,
        });
        sites.sort_by(|a, b| a.name.cmp(&b.name));
        let country = Place {
            id: COUNTRY.into(),
            name: COUNTRY_NAME.into(),
            level: Level::Country,
            parent: None,
            position: None,
        };
        let places: Vec<Place> = [country].into_iter().chain(regions).chain(sites).collect();
        let by_id = places
            .iter()
            .enumerate()
            .map(|(at, place)| (place.id.clone(), at))
            .collect();
        Geo { places, by_id }
    })
}

/// The regions' outlines, for the map.
pub fn region_outlines() -> Vec<MapFeature> {
    MapFeature::collection(REGIONS, None).unwrap_or_default()
}

/// The sites as points, for the map; one with no position that can be read stands nowhere.
pub fn site_points() -> Vec<MapFeature> {
    let sites = places().iter().filter(|place| place.level == Level::Site);
    let points = sites.map(|site| {
        let (east, north) = site.position.unwrap_or((f64::NAN, f64::NAN));
        MapFeature::point(site.id.clone(), (north, east)).label(site.name.clone())
    });
    points.collect()
}

/// Every place: the country, the regions by name, then the sites by name.
pub fn places() -> &'static [Place] {
    &geo().places
}

pub fn place_of(id: &str) -> Option<&'static Place> {
    geo().by_id.get(id).map(|i| &geo().places[*i])
}

/// A place's name, or its id when no place has it.
pub fn place_name(id: &str) -> String {
    place_of(id).map_or_else(|| id.to_owned(), |p| p.name.clone())
}

pub fn children_of(id: &str) -> Vec<&'static Place> {
    places().iter().filter(|p| p.parent.as_deref() == Some(id)).collect()
}

/// The places from the country down to this one.
pub fn path_of(id: &str) -> Vec<&'static Place> {
    let mut path = Vec::new();
    let mut at = place_of(id);
    while let Some(place) = at {
        path.insert(0, place);
        at = place.parent.as_deref().and_then(place_of);
    }
    path
}

/// Every place under one, at any depth.
pub fn under(id: &str) -> Vec<&'static Place> {
    children_of(id)
        .into_iter()
        .flat_map(|child| std::iter::once(child).chain(under(&child.id)))
        .collect()
}

/// A number from 0 to 1 that is always the same for the same text.
pub fn hashed(text: &str) -> f64 {
    let mut hash: u32 = 2_166_136_261;
    for unit in text.encode_utf16() {
        hash = (hash ^ u32::from(unit)).wrapping_mul(16_777_619);
    }
    f64::from(hash) / f64::from(u32::MAX)
}

/// The height of a site's bank above the gauge's zero, in meters, the same every time.
pub fn bank_height(site: &str) -> f64 {
    ((2.4 + hashed(&format!("{site}:bank")) * 2.2) * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_hierarchy_reads_as_the_web_reads_it() {
        assert_eq!(super::places()[0].id, super::COUNTRY);
        assert_eq!(super::region_outlines().len(), 15);
        assert!(super::place_of("bong/tern-landing").is_some_and(|p| p.position.is_none()));
        assert_eq!(super::path_of("bong/amber-creek").len(), 3);
    }
}
