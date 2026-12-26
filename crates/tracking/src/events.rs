//! Incidents: events at a place and a time. A [`Track`](crate::Track) is different, because it is a
//! thing that moves. The module reads the GeoJSON answers of three public feeds. They are the USGS
//! earthquake summaries, the GDACS event lists, and the MetAlerts of MET Norway. It ignores a row
//! without a position or a time.

use std::collections::BTreeSet;

use gpui::{App, SharedString};
use serde_json::{Map, Value};
use sokkel_gpui::word;

use crate::Position;
use crate::geo::wrapped;
use crate::json::{instant, number, text};

/// The kind of an incident.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IncidentKind {
    Earthquake,
    Tsunami,
    Cyclone,
    Flood,
    Volcano,
    Drought,
    Wildfire,
    Weather,
    Other,
}

impl IncidentKind {
    /// Every kind, in the order of a list in a filter.
    pub const ALL: [Self; 9] = [
        Self::Earthquake,
        Self::Tsunami,
        Self::Cyclone,
        Self::Flood,
        Self::Volcano,
        Self::Drought,
        Self::Wildfire,
        Self::Weather,
        Self::Other,
    ];

    pub fn name(self, cx: &App) -> SharedString {
        let id = match self {
            Self::Earthquake => "incident.kinds.earthquake",
            Self::Tsunami => "incident.kinds.tsunami",
            Self::Cyclone => "incident.kinds.cyclone",
            Self::Flood => "incident.kinds.flood",
            Self::Volcano => "incident.kinds.volcano",
            Self::Drought => "incident.kinds.drought",
            Self::Wildfire => "incident.kinds.wildfire",
            Self::Weather => "incident.kinds.weather",
            Self::Other => "incident.kinds.other",
        };
        word(cx, id)
    }
}

/// The severity of an incident, from the lowest. It is `Unknown` when the feed gives none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IncidentSeverity {
    Unknown,
    Minor,
    Moderate,
    Severe,
    Extreme,
}

impl IncidentSeverity {
    /// Every severity in the order of incidents in a list, with the most urgent first.
    pub const ALL: [Self; 5] = [Self::Extreme, Self::Severe, Self::Moderate, Self::Minor, Self::Unknown];

    pub fn name(self, cx: &App) -> SharedString {
        let id = match self {
            Self::Unknown => "incident.severities.unknown",
            Self::Minor => "incident.severities.minor",
            Self::Moderate => "incident.severities.moderate",
            Self::Severe => "incident.severities.severe",
            Self::Extreme => "incident.severities.extreme",
        };
        word(cx, id)
    }

    /// The severity of an earthquake from only its magnitude.
    pub fn of_quake(magnitude: Option<f64>) -> Self {
        match magnitude {
            None => Self::Unknown,
            Some(..5.0) => Self::Minor,
            Some(..6.0) => Self::Moderate,
            Some(..7.0) => Self::Severe,
            Some(_) => Self::Extreme,
        }
    }

    /// What a PAGER or GDACS alert level or an awareness color stands for.
    fn of_color(color: &str) -> Option<Self> {
        Some(match color.to_lowercase().as_str() {
            "green" => Self::Minor,
            "yellow" => Self::Moderate,
            "orange" => Self::Severe,
            "red" => Self::Extreme,
            _ => return None,
        })
    }

    /// CAP's own word.
    fn of_cap(word: &str) -> Option<Self> {
        Some(match word.to_lowercase().as_str() {
            "minor" => Self::Minor,
            "moderate" => Self::Moderate,
            "severe" => Self::Severe,
            "extreme" => Self::Extreme,
            _ => return None,
        })
    }
}

/// Polygons. Each has its outline first, and then its holes.
pub type IncidentArea = Vec<Vec<Vec<Position>>>;

/// One event at a place and a time.
#[derive(Clone, Debug, PartialEq)]
pub struct Incident {
    /// The id of the incident. It is unique in its feed, and does not change when the feed updates.
    pub id: SharedString,
    /// The position of the incident. For an incident with an area, it is the middle of the area.
    pub position: Position,
    /// The time when the incident occurs or takes effect.
    pub at: i64,
    /// The end of an incident that lasts.
    pub until: Option<i64>,
    pub kind: IncidentKind,
    pub severity: IncidentSeverity,
    /// The magnitude of an earthquake.
    pub magnitude: Option<f64>,
    /// The text for the incident on a map or in a list.
    pub label: SharedString,
    /// A page with more information.
    pub url: Option<SharedString>,
    pub area: Option<IncidentArea>,
    /// The time of the feed's last change to the incident.
    pub updated_at: Option<i64>,
    /// The feed that contained the incident.
    pub source: Option<SharedString>,
    /// The other data of the feed about the incident, with the names of sokkel-ui: `depth`,
    /// `country`, `event`.
    pub properties: Map<String, Value>,
}

impl Incident {
    pub fn new(
        id: impl Into<SharedString>,
        kind: IncidentKind,
        severity: IncidentSeverity,
        position: Position,
        at: i64,
    ) -> Self {
        let id = id.into();
        Self {
            label: id.clone(),
            id,
            position,
            at,
            until: None,
            kind,
            severity,
            magnitude: None,
            url: None,
            area: None,
            updated_at: None,
            source: None,
            properties: Map::new(),
        }
    }

    /// Whether the incident is current at a time. It has started and, if it is an incident that
    /// lasts, it has not ended.
    pub fn holds_at(&self, now: i64) -> bool {
        self.at <= now && self.until.is_none_or(|until| until >= now)
    }

    fn keep(&mut self, property: &str, value: Option<impl Into<Value>>) {
        if let Some(value) = value {
            self.properties.insert(property.into(), value.into());
        }
    }

    fn keep_texts(&mut self, from: &Value, names: &[(&str, &str)]) {
        for (property, field) in names {
            self.keep(property, text(&from[field]));
        }
    }
}

fn shared(text: &str) -> SharedString {
    text.to_owned().into()
}

fn features(feed: &Value) -> impl Iterator<Item = &Value> {
    feed["features"].as_array().into_iter().flatten()
}

/// A GeoJSON position, when it reads as one.
fn placed(coordinates: &Value) -> Option<Position> {
    let (lon, lat) = (number(&coordinates[0])?, number(&coordinates[1])?);
    (lon.abs() <= 180.0 && lat.abs() <= 90.0).then_some((lat, lon))
}

/// Changes the events of a USGS earthquake summary feed into incidents. The severity of an event is
/// its PAGER alert level, if the USGS gave one. If not, it comes from the magnitude. An event that
/// is not an earthquake (a quarry blast, an explosion) is `Other`.
pub fn parse_usgs_quakes(feed: &Value) -> Vec<Incident> {
    features(feed).filter_map(quake).collect()
}

fn quake(feature: &Value) -> Option<Incident> {
    let id = text(&feature["id"])?;
    let coordinates = &feature["geometry"]["coordinates"];
    let position = placed(coordinates)?;
    let said = &feature["properties"];
    let magnitude = number(&said["mag"]);
    let kind = match text(&said["type"]) {
        None | Some("earthquake") => IncidentKind::Earthquake,
        Some(_) => IncidentKind::Other,
    };
    let alert = text(&said["alert"]).and_then(IncidentSeverity::of_color);
    let severity = alert.unwrap_or(IncidentSeverity::of_quake(magnitude));
    let mut incident = Incident::new(shared(id), kind, severity, position, number(&said["time"])? as i64);
    incident.magnitude = magnitude;
    incident.label = shared(text(&said["title"]).or(text(&said["place"])).unwrap_or(id));
    incident.url = text(&said["url"]).map(shared);
    incident.updated_at = number(&said["updated"]).map(|at| at as i64);
    incident.source = Some("usgs".into());
    incident.keep_texts(
        said,
        &[
            ("place", "place"),
            ("type", "type"),
            ("magnitudeType", "magType"),
            ("alert", "alert"),
            ("status", "status"),
        ],
    );
    // kilometers in the feed
    incident.keep("depth", number(&coordinates[2]).map(|depth| depth * 1000.0));
    incident.keep("tsunami", number(&said["tsunami"]).map(|flag| flag == 1.0));
    incident.keep("significance", number(&said["sig"]));
    incident.keep("felt", number(&said["felt"]));
    Some(incident)
}

/// Changes the events of a GDACS event list into incidents, with one for each event. The type of an
/// event gives the kind, and its alert level gives the severity.
///
/// The event's own measure (the wind of a cyclone, the area of a drought) is in `measure`, `unit`
/// and `measureText`. The function reads only the point of an event. Thus a list that also has the
/// area of an event gives the event only one time.
pub fn parse_gdacs(feed: &Value) -> Vec<Incident> {
    let mut known = BTreeSet::new();
    let incidents = features(feed).filter_map(disaster);
    incidents.filter(|incident| known.insert(incident.id.clone())).collect()
}

fn disaster(feature: &Value) -> Option<Incident> {
    let said = &feature["properties"];
    let position = placed(&feature["geometry"]["coordinates"]).filter(|_| feature["geometry"]["type"] == "Point")?;
    let code = text(&said["eventtype"])?.to_uppercase();
    let event = said["eventid"].as_i64()?;
    let at = instant(&said["fromdate"])?.as_millisecond();
    let kind = match code.as_str() {
        "EQ" => IncidentKind::Earthquake,
        "TS" => IncidentKind::Tsunami,
        "TC" => IncidentKind::Cyclone,
        "FL" => IncidentKind::Flood,
        "VO" => IncidentKind::Volcano,
        "DR" => IncidentKind::Drought,
        "WF" => IncidentKind::Wildfire,
        _ => IncidentKind::Other,
    };
    let severity = text(&said["alertlevel"]).and_then(IncidentSeverity::of_color);
    let severity = severity.unwrap_or(IncidentSeverity::Unknown);
    let mut incident = Incident::new(format!("{code}{event}"), kind, severity, position, at);
    let called = ["name", "description", "eventname"]
        .into_iter()
        .find_map(|field| text(&said[field]));
    incident.label = called.map_or(incident.id.clone(), shared);
    let measure = &said["severitydata"];
    let amount = number(&measure["severity"]);
    if kind == IncidentKind::Earthquake && text(&measure["severityunit"]) == Some("M") {
        incident.magnitude = amount;
    }
    let until = instant(&said["todate"]).map(|until| until.as_millisecond());
    incident.until = until.filter(|until| *until > at);
    incident.url = text(&said["url"]["report"]).map(shared);
    incident.updated_at = instant(&said["datemodified"]).map(|at| at.as_millisecond());
    incident.source = Some("gdacs".into());
    incident.keep("eventType", Some(code));
    incident.keep("eventId", Some(event));
    incident.keep("episodeId", said["episodeid"].as_i64());
    incident.keep("alertScore", number(&said["alertscore"]));
    incident.keep_texts(
        said,
        &[
            ("eventName", "eventname"),
            ("alertLevel", "alertlevel"),
            ("country", "country"),
            ("iso3", "iso3"),
            ("glide", "glide"),
            ("reportedBy", "source"),
        ],
    );
    incident.keep("current", text(&said["iscurrent"]).map(|current| current == "true"));
    incident.keep("measure", amount);
    incident.keep_texts(measure, &[("unit", "severityunit"), ("measureText", "severitytext")]);
    Some(incident)
}

/// The polygons of an area, leaving out one whose outline has fewer than three positions.
fn polygons(geometry: &Value) -> IncidentArea {
    let coordinates = &geometry["coordinates"];
    let polygon = |rings: &Value| {
        let rings = rings.as_array().into_iter().flatten();
        let ring = |ring: &Value| ring.as_array().into_iter().flatten().filter_map(placed).collect();
        rings.map(ring).collect::<Vec<Vec<_>>>()
    };
    let mut area = match geometry["type"].as_str() {
        Some("Polygon") => vec![polygon(coordinates)],
        Some("MultiPolygon") => coordinates.as_array().into_iter().flatten().map(polygon).collect(),
        _ => Vec::new(),
    };
    area.retain(|rings| rings.first().is_some_and(|outline| outline.len() >= 3));
    area
}

/// An outline's size in square degrees and its middle, by the shoelace formula. Each longitude is
/// taken the short way round from the one before it, so an outline across the antimeridian is
/// measured where it lies and not as a band round the world.
fn middle_of(outline: &[Position]) -> (f64, Position) {
    let mut before = None;
    let points = outline.iter().map(|&(lat, lon)| {
        let lon = before.map_or(lon, |before| before + wrapped(lon - before));
        before = Some(lon);
        (lat, lon)
    });
    let points = points.collect::<Vec<_>>();
    let (mut twice, mut x, mut y) = (0.0, 0.0, 0.0);
    for (at, &(lat, lon)) in points.iter().enumerate() {
        let (next_lat, next_lon) = points[(at + 1) % points.len()];
        let cross = lon * next_lat - next_lon * lat;
        twice += cross;
        x += (lon + next_lon) * cross;
        y += (lat + next_lat) * cross;
    }
    if twice.abs() < 1e-12 {
        let count = points.len() as f64;
        let (lat, lon) = points
            .iter()
            .fold((0.0, 0.0), |sum, point| (sum.0 + point.0, sum.1 + point.1));
        return (0.0, (lat / count, wrapped(lon / count)));
    }
    (twice.abs() / 2.0, (y / (3.0 * twice), wrapped(x / (3.0 * twice))))
}

/// The position for the marker of an area: the middle of its outline, or of the outline of its
/// largest part.
pub fn area_middle(area: &IncidentArea) -> Option<Position> {
    let outlines = area
        .iter()
        .filter_map(|rings| rings.first())
        .filter(|outline| !outline.is_empty());
    let middles = outlines.map(|outline| middle_of(outline));
    let largest = middles.reduce(|largest, each| if each.0 > largest.0 { each } else { largest });
    largest.map(|(_, middle)| middle)
}

fn cancels(said: &Value) -> bool {
    text(&said["type"]).is_some_and(|kind| kind.eq_ignore_ascii_case("cancel"))
}

/// The ids of the warnings that the cancellations in a feed remove. An app that stores warnings
/// from earlier answers must remove these from its store.
pub fn cancelled_met_alerts(feed: &Value) -> BTreeSet<SharedString> {
    let mut ids = BTreeSet::new();
    for said in features(feed)
        .map(|feature| &feature["properties"])
        .filter(|said| cancels(said))
    {
        let references = match &said["references"] {
            Value::Array(all) => all.iter().filter_map(text).collect(),
            one => text(one).into_iter().collect::<Vec<_>>(),
        };
        // CAP writes a reference as sender, identifier and time apart by commas, and several apart by spaces
        for reference in references.into_iter().flat_map(str::split_whitespace) {
            let parts = reference.split(',').collect::<Vec<_>>();
            ids.insert(shared(if parts.len() == 3 { parts[1] } else { reference }));
        }
    }
    ids
}

/// Changes the warnings of MetAlerts into incidents. Each has the area of the warning, and its
/// position is the middle of that area. The subject of the warning is the property `event`.
///
/// The result does not include a warning that is not `Actual` (a test, an exercise). It also does
/// not include a cancellation, or the warnings in the feed that a cancellation removes.
pub fn parse_met_alerts(feed: &Value) -> Vec<Incident> {
    let cancelled = cancelled_met_alerts(feed);
    let incidents = features(feed).filter_map(warning);
    incidents.filter(|incident| !cancelled.contains(&incident.id)).collect()
}

fn warning(feature: &Value) -> Option<Incident> {
    let said = &feature["properties"];
    let id = text(&said["id"])?;
    let hours = &feature["when"]["interval"];
    let at = instant(&hours[0])?.as_millisecond();
    if text(&said["status"]).is_some_and(|status| status != "Actual") || cancels(said) {
        return None;
    }
    let area = polygons(&feature["geometry"]);
    let position = area_middle(&area)?;
    // a level, a color and CAP's severity: `2; yellow; Moderate`
    let awareness = text(&said["awareness_level"]).unwrap_or("");
    let mut awareness = awareness.split(';').map(str::trim).filter(|part| !part.is_empty());
    let (level, color) = (awareness.next(), awareness.next());
    let severity = text(&said["severity"]).and_then(IncidentSeverity::of_cap);
    let severity = severity.or(color.and_then(IncidentSeverity::of_color));
    let severity = severity.unwrap_or(IncidentSeverity::Unknown);
    let mut incident = Incident::new(shared(id), IncidentKind::Weather, severity, position, at);
    let (event, named) = (text(&said["eventAwarenessName"]), text(&said["area"]));
    incident.label = match (event, named) {
        (Some(event), Some(named)) => format!("{event}, {named}").into(),
        _ => shared(text(&said["title"]).or(event).or(named).unwrap_or(id)),
    };
    let until = instant(&hours[1]).map(|until| until.as_millisecond());
    incident.until = until.filter(|until| *until > at);
    incident.url = text(&said["web"]).map(shared);
    incident.area = Some(area);
    incident.source = Some("metalerts".into());
    incident.keep("awarenessLevel", level.and_then(|level| level.parse::<f64>().ok()));
    let color = color.or(text(&said["riskMatrixColor"]));
    incident.keep("color", color.map(str::to_lowercase));
    incident.keep_texts(
        said,
        &[
            ("event", "event"),
            ("eventName", "eventAwarenessName"),
            ("area", "area"),
            ("awarenessType", "awareness_type"),
            ("certainty", "certainty"),
            ("domain", "geographicDomain"),
            ("type", "type"),
            ("title", "title"),
            ("description", "description"),
            ("instruction", "instruction"),
            ("consequences", "consequences"),
        ],
    );
    Some(incident)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn at(written: &str) -> i64 {
        written.parse::<jiff::Timestamp>().expect("a moment").as_millisecond()
    }

    fn ids(incidents: &[Incident]) -> Vec<&str> {
        incidents.iter().map(|incident| incident.id.as_ref()).collect()
    }

    fn point(lon: f64, lat: f64) -> Value {
        json!({ "type": "Point", "coordinates": [lon, lat, 35.2] })
    }

    #[test]
    fn severities_are_in_order() {
        use IncidentSeverity::*;
        let mut all = [Minor, Unknown, Extreme, Moderate, Severe];
        all.sort_by(|a, b| b.cmp(a));
        assert_eq!(all, IncidentSeverity::ALL);
        let judged = [None, Some(3.9), Some(5.0), Some(6.0), Some(6.9), Some(7.0)].map(IncidentSeverity::of_quake);
        assert_eq!(judged, [Unknown, Minor, Moderate, Severe, Severe, Extreme]);
    }

    #[test]
    fn an_earthquake_is_read_from_the_usgs() {
        let feed = json!({ "features": [
            {
                "id": "us7000tdv2",
                "properties": {
                    "mag": 7.3, "place": "112 km E of Port-Vila, Vanuatu", "time": 1_795_190_000_000_i64, "updated": 1_795_197_000_000_i64,
                    "url": "https://earthquake.example/us7000tdv2", "felt": 412, "alert": "orange", "status": "reviewed",
                    "tsunami": 1, "sig": 1021, "magType": "mww", "type": "earthquake", "title": "M 7.3 - 112 km E of Port-Vila, Vanuatu",
                },
                "geometry": point(169.37, -17.71),
            },
            { "id": "a", "properties": { "mag": 6.2, "time": 0, "alert": "purple", "type": "explosion" }, "geometry": point(-120.5, 49.4) },
            { "id": "b", "properties": { "mag": null, "time": 0 }, "geometry": point(-122.8, 38.8) },
            { "id": "c", "properties": { "mag": 2.2, "time": 0 }, "geometry": null },
            null, 7, { "id": "x" },
        ] });
        let read = parse_usgs_quakes(&feed);
        assert_eq!(ids(&read), ["us7000tdv2", "a", "b"]);
        let quake = &read[0];
        assert_eq!(
            (quake.kind, quake.severity),
            (IncidentKind::Earthquake, IncidentSeverity::Severe)
        );
        assert_eq!((quake.position, quake.magnitude), ((-17.71, 169.37), Some(7.3)));
        assert_eq!(
            (quake.at, quake.updated_at),
            (1_795_190_000_000, Some(1_795_197_000_000))
        );
        assert_eq!(quake.label, "M 7.3 - 112 km E of Port-Vila, Vanuatu");
        assert_eq!(
            (&quake.properties["depth"], &quake.properties["tsunami"]),
            (&json!(35_200.0), &json!(true))
        );
        // an alert level it does not know leaves the magnitude to judge
        assert_eq!(
            (read[1].kind, read[1].severity),
            (IncidentKind::Other, IncidentSeverity::Severe)
        );
        assert_eq!(
            (read[2].severity, read[2].label.as_ref()),
            (IncidentSeverity::Unknown, "b")
        );
        assert!(parse_usgs_quakes(&json!({})).is_empty());
    }

    #[test]
    fn a_disaster_is_read_from_gdacs_once() {
        let cyclone = json!({
            "eventtype": "TC", "eventid": 1001234, "episodeid": 12, "eventname": "JUNIPER-26",
            "name": "Tropical Cyclone JUNIPER-26", "url": { "report": "https://gdacs.example/1001234" }, "alertlevel": "Red",
            "iscurrent": "true", "country": "Philippines", "fromdate": "2026-11-17T06:00:00", "todate": "2026-11-21T12:00:00",
            "datemodified": "2026-11-20T12:40:11", "severitydata": { "severity": 213.3, "severitytext": "213 km/h", "severityunit": "km/h" },
        });
        let feed = json!({ "features": [
            {
                "geometry": point(167.29, -14.835),
                "properties": {
                    "eventtype": "EQ", "eventid": 1578429, "eventname": "", "name": "Earthquake in Vanuatu", "alertlevel": "Green",
                    "iscurrent": "false", "fromdate": "2026-11-20T17:53:15", "todate": "2026-11-20T17:53:15",
                    "severitydata": { "severity": 5.1, "severityunit": "M" },
                },
            },
            { "geometry": point(128.4, 17.9), "properties": cyclone },
            { "geometry": { "type": "Polygon", "coordinates": [[[127, 17], [129, 17], [129, 19]]] }, "properties": cyclone },
            { "geometry": point(128.5, 17.9), "properties": cyclone },
            { "geometry": point(10.0, 60.0), "properties": { "eventtype": "XX", "eventid": 7, "fromdate": "2026-11-01T00:00:00Z" } },
            { "geometry": point(11.0, 61.0), "properties": { "eventtype": "FL", "eventid": 8 } },
        ] });
        let read = parse_gdacs(&feed);
        assert_eq!(ids(&read), ["EQ1578429", "TC1001234", "XX7"]);
        assert_eq!((read[0].magnitude, read[0].until), (Some(5.1), None));
        assert_eq!(read[0].at, at("2026-11-20T17:53:15Z"));
        let cyclone = &read[1];
        assert_eq!(
            (cyclone.kind, cyclone.severity),
            (IncidentKind::Cyclone, IncidentSeverity::Extreme)
        );
        assert_eq!(
            (cyclone.until, cyclone.magnitude),
            (Some(at("2026-11-21T12:00:00Z")), None)
        );
        assert_eq!(
            (&cyclone.properties["measure"], &cyclone.properties["current"]),
            (&json!(213.3), &json!(true))
        );
        assert_eq!(
            (read[2].kind, read[2].severity),
            (IncidentKind::Other, IncidentSeverity::Unknown)
        );
    }

    fn warned(id: &str, geometry: Value, more: Value) -> Value {
        let mut feature = json!({
            "geometry": geometry, "when": { "interval": ["2026-11-21T14:00:00+00:00", "2026-11-21T23:00:00+00:00"] },
            "properties": { "id": id, "area": "North coast", "eventAwarenessName": "Gale", "event": "gale", "status": "Actual" },
        });
        for (name, value) in more.as_object().expect("an object") {
            feature["properties"][name] = value.clone();
        }
        feature
    }

    #[test]
    fn a_warning_is_read_with_its_area() {
        let coast = json!({ "type": "Polygon", "coordinates": [[[4, 62], [6, 62], [6, 63], [4, 63], [4, 62]]] });
        let parts = json!({ "type": "MultiPolygon", "coordinates": [
            [[[10, 59], [11, 59], [11, 60], [10, 60]]],
            [[[12, 59], [16, 59], [16, 61], [12, 61]], [[13, 59.5], [14, 59.5], [14, 60]]],
        ] });
        let cancel = json!({ "type": "Cancel", "references": "noreply@example.org,c,2026-11-20T12:00:00+00:00" });
        let feed = json!({ "features": [
            warned("a", coast.clone(), json!({ "severity": "Moderate", "awareness_level": "2; yellow; Moderate" })),
            warned("b", parts, json!({ "awareness_level": "4; red; Extreme" })),
            warned("c", coast.clone(), json!({})),
            warned("d", coast.clone(), json!({ "status": "Test" })),
            warned("e", Value::Null, json!({})),
            warned("f", coast, cancel),
        ] });
        let read = parse_met_alerts(&feed);
        assert_eq!(ids(&read), ["a", "b"]);
        assert_eq!(
            (read[0].severity, read[0].position),
            (IncidentSeverity::Moderate, (62.5, 5.0))
        );
        assert_eq!(read[0].label, "Gale, North coast");
        assert_eq!(
            (&read[0].properties["awarenessLevel"], &read[0].properties["color"]),
            (&json!(2.0), &json!("yellow"))
        );
        // it stands at its largest part, and keeps the hole
        assert_eq!(
            (read[1].severity, read[1].position),
            (IncidentSeverity::Extreme, (60.0, 14.0))
        );
        assert_eq!(read[1].area.as_ref().expect("an area")[1].len(), 2);
        assert!(read[0].holds_at(at("2026-11-21T20:00:00Z")));
        assert!(!read[0].holds_at(at("2026-11-21T10:00:00Z")) && !read[0].holds_at(at("2026-11-22T10:00:00Z")));
    }

    #[test]
    fn an_areas_middle_is_found_whichever_way_it_runs_and_over_the_antimeridian() {
        let box_of = |west, south, east, north| vec![(south, west), (south, east), (north, east), (north, west)];
        let outline = box_of(0.0, 0.0, 4.0, 2.0);
        assert_eq!(area_middle(&vec![vec![outline.clone()]]), Some((1.0, 2.0)));
        assert_eq!(
            area_middle(&vec![vec![outline.into_iter().rev().collect()]]),
            Some((1.0, 2.0))
        );
        assert_eq!(area_middle(&vec![vec![vec![(1.0, 1.0); 3]]]), Some((1.0, 1.0)));
        assert_eq!(area_middle(&Vec::new()), None);
        for (west, east, middle) in [(178.0, -179.0, 179.5), (179.0, -178.0, -179.5)] {
            let (_, lon) = area_middle(&vec![vec![box_of(west, 0.0, east, 2.0)]]).expect("a middle");
            assert!((lon - middle).abs() < 1e-9);
        }
    }
}
