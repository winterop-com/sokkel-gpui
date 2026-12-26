//! The public feeds that this crate reads: the address and the owner of each, and the minimum time
//! between requests. This module sends no request. An app sends a request to the address of a feed.
//! It must show the owner of the data in every place that shows the data.

use std::time::Duration;

use crate::Position;

/// One public feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feed {
    pub address: &'static str,
    /// The owner of the data. The terms of the owner require that an app shows this.
    pub owner: &'static str,
    /// The page of the owner.
    pub page: &'static str,
    pub license: &'static str,
    /// The minimum time between two requests.
    pub interval: Duration,
}

/// Earthquakes of magnitude 2.5 or more in the last day, for [`parse_usgs_quakes`](crate::parse_usgs_quakes).
pub const USGS_QUAKES: Feed = Feed {
    address: "https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/2.5_day.geojson",
    owner: "U.S. Geological Survey",
    page: "https://earthquake.usgs.gov/",
    license: "Public domain",
    interval: Duration::from_secs(60),
};

/// Cyclones, floods, eruptions, fires and droughts, for [`parse_gdacs`](crate::parse_gdacs).
pub const GDACS_EVENTS: Feed = Feed {
    address: "https://www.gdacs.org/gdacsapi/api/events/geteventlist/EVENTS4APP",
    owner: "GDACS",
    page: "https://www.gdacs.org/",
    license: "CC BY 4.0; alerts are indicative",
    interval: Duration::from_secs(5 * 60),
};

/// Weather warnings for Norway and its waters, for [`parse_met_alerts`](crate::parse_met_alerts).
/// The terms require a user agent that names the app.
pub const MET_WARNINGS: Feed = Feed {
    address: "https://api.met.no/weatherapi/metalerts/2.0/current.json?lang=en",
    owner: "MET Norway",
    page: "https://api.met.no/",
    license: "NLOD 2.0 and CC BY 4.0",
    interval: Duration::from_secs(2 * 60),
};

/// The orbit elements of the space stations, for [`parse_omm_csv`](crate::parse_omm_csv).
pub const CELESTRAK_STATIONS: Feed = Feed {
    address: "https://celestrak.org/NORAD/elements/gp.php?GROUP=stations&FORMAT=csv",
    owner: "CelesTrak",
    page: "https://celestrak.org/",
    license: "Credit CelesTrak",
    interval: Duration::from_secs(2 * 60 * 60),
};

/// The current position of the International Space Station, for
/// [`parse_station_position`](crate::parse_station_position).
pub const STATION_POSITION: Feed = Feed {
    address: "https://api.wheretheiss.at/v1/satellites/25544",
    owner: "wheretheiss.at",
    page: "https://wheretheiss.at/",
    license: "No terms stated",
    interval: Duration::from_secs(5),
};

/// Aircraft near a point, for [`parse_flights`](crate::parse_flights). Its address comes from
/// [`flights_near`].
pub const ADSB_LOL: Feed = Feed {
    address: "https://api.adsb.lol/v2/point",
    owner: "adsb.lol",
    page: "https://adsb.lol",
    license: "ODbL 1.0",
    interval: Duration::from_secs(60),
};

/// The address for the aircraft within `miles` nautical miles of a point. The maximum is 250. The
/// service can read the point. Thus use a point that the app is about, and never the location of
/// the person.
pub fn flights_near((lat, lon): Position, miles: u16) -> String {
    format!("{}/{lat:.2}/{lon:.2}/{}", ADSB_LOL.address, miles.clamp(1, 250))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_names_the_point_and_no_closer() {
        assert_eq!(
            flights_near((60.2041, 5.2), 900),
            "https://api.adsb.lol/v2/point/60.20/5.20/250"
        );
    }
}
