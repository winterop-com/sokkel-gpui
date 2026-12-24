//! The public feeds this crate reads: where each is, whose it is, and how often it may be asked.
//! Nothing here asks: an app sends a request to a feed's address, and shows whose data it is
//! wherever the data is on.

use std::time::Duration;

use crate::Position;

/// One public feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feed {
    pub address: &'static str,
    /// Who gives the data, as its terms ask an app to say.
    pub owner: &'static str,
    /// Their page.
    pub page: &'static str,
    pub license: &'static str,
    /// Ask no more often than this.
    pub interval: Duration,
}

/// Earthquakes of magnitude 2.5 and over of the last day, for [`parse_usgs_quakes`](crate::parse_usgs_quakes).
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

/// Weather warnings for Norway and its waters, for [`parse_met_alerts`](crate::parse_met_alerts). Its
/// terms ask for a user agent that names the app.
pub const MET_WARNINGS: Feed = Feed {
    address: "https://api.met.no/weatherapi/metalerts/2.0/current.json?lang=en",
    owner: "MET Norway",
    page: "https://api.met.no/",
    license: "NLOD 2.0 and CC BY 4.0",
    interval: Duration::from_secs(2 * 60),
};

/// The space stations' orbit elements, for [`parse_omm_csv`](crate::parse_omm_csv).
pub const CELESTRAK_STATIONS: Feed = Feed {
    address: "https://celestrak.org/NORAD/elements/gp.php?GROUP=stations&FORMAT=csv",
    owner: "CelesTrak",
    page: "https://celestrak.org/",
    license: "Credit CelesTrak",
    interval: Duration::from_secs(2 * 60 * 60),
};

/// Where the International Space Station is now, for [`parse_station_position`](crate::parse_station_position).
pub const STATION_POSITION: Feed = Feed {
    address: "https://api.wheretheiss.at/v1/satellites/25544",
    owner: "wheretheiss.at",
    page: "https://wheretheiss.at/",
    license: "No terms stated",
    interval: Duration::from_secs(5),
};

/// Aircraft near a point, for [`parse_flights`](crate::parse_flights): its address is
/// [`flights_near`] a point.
pub const ADSB_LOL: Feed = Feed {
    address: "https://api.adsb.lol/v2/point",
    owner: "adsb.lol",
    page: "https://adsb.lol",
    license: "ODbL 1.0",
    interval: Duration::from_secs(60),
};

/// The address of the aircraft within `miles` nautical miles of a point, 250 at most. The service
/// reads the point, so it is one the app is about, never where the person is.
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
