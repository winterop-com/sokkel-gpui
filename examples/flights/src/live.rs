//! The live feed: adsb.lol's public API, asked for the aircraft around the middle of the map. It is
//! read only once a person chooses it, and is told a point, a radius and nothing else.

use std::time::Duration;

use gpui::http_client::StatusCode;
use gpui::{App, AppContext as _, SharedString, Task};
use serde_json::Value;
use sokkel_gpui_maps::{MapBounds, MapState};
use sokkel_gpui_tracking::{ADSB_LOL, CheckResponse, FeedRequest, Position, distance, flights_near};

/// Its page and its license, which its terms ask an app that shows its data to name.
pub const PAGE: &str = ADSB_LOL.page;
pub const LICENSE: &str = "https://opendatacommons.org/licenses/odbl/1-0/";

/// The widest circle the API answers for, in nautical miles.
const MAX_RADIUS: f64 = 250.0;
const MILE: f64 = 1852.0;

/// What the map shows, which the feed reads around.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub center: Position,
    pub zoom: f64,
    pub bounds: MapBounds,
}

/// Southern Norway and the North Sea: where the watch looks until the map says otherwise.
pub const REGION: View = View {
    center: (59.4, 6.8),
    zoom: 5.2,
    bounds: [0.5, 56.6, 13.1, 62.1],
};

impl View {
    /// What a map shows; none before it has been drawn.
    pub fn of(map: &MapState) -> Option<Self> {
        let shown = map.projection()?;
        Some(Self {
            center: shown.camera.center,
            zoom: shown.camera.zoom,
            bounds: shown.view(),
        })
    }

    pub fn holds(&self, (lat, lon): Position) -> bool {
        let [west, south, east, north] = self.bounds;
        (west..=east).contains(&lon) && (south..=north).contains(&lat)
    }

    /// The circle round its middle that holds what it shows, in nautical miles.
    pub fn radius(&self) -> u16 {
        let [west, south, east, north] = self.bounds;
        let corner = distance(self.center, (north, west)).max(distance(self.center, (south, east)));
        (corner / MILE).ceil().clamp(1.0, MAX_RADIUS) as u16
    }

    /// Whether it is still well within what was read around `read`.
    pub fn is_near(&self, read: &Self) -> bool {
        let apart = distance(read.center, self.center);
        apart < f64::from(read.radius()) * MILE * 0.25 && (read.zoom - self.zoom).abs() < 1.0
    }
}

/// What the feed answered: its JSON, and how many requests its limit has left today.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveAnswer {
    pub body: Value,
    pub remaining: Option<u32>,
}

/// Asks for the aircraft around the view's middle; fails with why, as the banner says it.
pub fn ask(view: &View, at: i64, cx: &App) -> Task<Result<LiveAnswer, SharedString>> {
    let (lat, lon) = view.center;
    // a map that has gone round the world is past 180
    let place = (lat, (lon + 180.0).rem_euclid(360.0) - 180.0);
    let answer = FeedRequest::new(flights_near(place, view.radius()))
        .user_agent("flight-watch")
        .header("Accept", "application/json")
        .patience(Duration::from_secs(15))
        .send(at, cx);
    cx.background_spawn(async move { judged(answer.await) })
}

/// An answer with a list of aircraft in it, or what went wrong.
pub fn judged(answer: CheckResponse) -> Result<LiveAnswer, SharedString> {
    match (answer.status, answer.error.as_deref()) {
        (None, Some(FeedRequest::LATE)) => Err("adsb.lol did not answer within 15 seconds.".into()),
        (None, _) => Err("adsb.lol could not be reached.".into()),
        (Some(429), _) => Err("adsb.lol says this user has made too many reads today.".into()),
        (Some(status), _) if !(200..300).contains(&status) => {
            let code = StatusCode::from_u16(status).ok();
            let reason = code.and_then(|code| code.canonical_reason());
            let said = reason.map_or_else(|| status.to_string(), |reason| format!("{status} {reason}"));
            Err(format!("adsb.lol answered {said}.").into())
        }
        _ => match answer.json.filter(|body| body.get("ac").is_some()) {
            Some(body) => Ok(LiveAnswer {
                body,
                remaining: answer.remaining,
            }),
            None => Err("adsb.lol answered with something other than a list of aircraft.".into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer(status: Option<u16>, json: Option<Value>, error: Option<&'static str>) -> CheckResponse {
        CheckResponse {
            status,
            json,
            error: error.map(Into::into),
            remaining: Some(412),
            ..CheckResponse::default()
        }
    }

    #[test]
    fn a_failed_read_says_why() {
        for (status, json, error, said) in [
            (
                None,
                None,
                Some(FeedRequest::LATE),
                "adsb.lol did not answer within 15 seconds.",
            ),
            (None, None, Some("no route"), "adsb.lol could not be reached."),
            (
                Some(429),
                None,
                None,
                "adsb.lol says this user has made too many reads today.",
            ),
            (Some(503), None, None, "adsb.lol answered 503 Service Unavailable."),
            (Some(799), None, None, "adsb.lol answered 799."),
            (
                Some(200),
                None,
                None,
                "adsb.lol answered with something other than a list of aircraft.",
            ),
            (
                Some(200),
                Some(json!({ "error": "no" })),
                None,
                "adsb.lol answered with something other than a list of aircraft.",
            ),
        ] {
            assert_eq!(judged(answer(status, json, error)), Err(said.into()));
        }
        let read = judged(answer(Some(200), Some(json!({ "ac": [] })), None)).expect("a list");
        assert_eq!((read.body, read.remaining), (json!({ "ac": [] }), Some(412)));
    }

    /// The web's `radiusOf`, by its own figures.
    #[test]
    fn a_view_is_read_by_the_circle_that_holds_it() {
        assert_eq!(REGION.radius(), 250);
        let harbor = View {
            center: (60.39, 5.32),
            zoom: 10.0,
            bounds: [4.9, 60.2, 5.74, 60.58],
        };
        assert_eq!(harbor.radius(), 17);
        assert!(harbor.holds((60.3, 5.0)) && !harbor.holds((61.0, 5.0)));
        let moved = |center, zoom| View { center, zoom, ..harbor };
        assert!(moved((60.41, 5.35), 10.4).is_near(&harbor));
        assert!(!moved((60.41, 5.35), 11.2).is_near(&harbor), "closer in");
        assert!(!moved((60.6, 5.32), 10.0).is_near(&harbor), "elsewhere");
    }
}
