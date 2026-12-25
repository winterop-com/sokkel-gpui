//! The pages, and what several of them draw with.

pub mod flights;
pub mod history;
pub mod map;
pub mod panel;

use gpui::px;
use sokkel_gpui::{Tokens, TrackAffiliation};
use sokkel_gpui_maps::{LegendEntry, LegendShape, MapCorner, MapLegend, Track, TrackLayer};
use sokkel_gpui_tracking::AltitudeBand;

use crate::flights::{band_color, band_key, band_name};
use crate::prefs::{ColorBy, Prefs};

/// A side the watch tells apart, and what it calls it.
type SideName = (TrackAffiliation, &'static str);

/// The aircraft, painted by altitude or by side.
fn layer(tracks: Vec<Track>, prefs: &Prefs, t: &Tokens) -> TrackLayer {
    let layer = TrackLayer::new(tracks).trails(prefs.trail > 0).labels(prefs.labels);
    match prefs.color_by {
        ColorBy::Altitude => layer.bands(AltitudeBand::ALL.map(|band| (band_key(band), t.color(band_color(band))))),
        ColorBy::Affiliation => layer,
    }
}

/// What the colors say, and how many aircraft are of each.
fn legend(tracks: &[Track], prefs: &Prefs, sides: &[SideName]) -> MapLegend {
    let legend = MapLegend::new()
        .shape(LegendShape::Point)
        .corner(MapCorner::BottomRight);
    match prefs.color_by {
        ColorBy::Altitude => {
            let entry = |band| LegendEntry::new(band_name(band, prefs.units), band_color(band));
            let count = |band| {
                let of_it = |track: &&Track| track.band.as_deref() == Some(band_key(band));
                tracks.iter().filter(of_it).count()
            };
            legend
                .title("Altitude")
                .entries(AltitudeBand::ALL.map(entry))
                .counts(AltitudeBand::ALL.map(count))
                .width(px(208.0))
        }
        ColorBy::Affiliation => {
            let entry = |(side, name): &SideName| LegendEntry::new(*name, side.token());
            let count = |(side, _): &SideName| tracks.iter().filter(|track| track.affiliation == *side).count();
            legend
                .title("Affiliation")
                .entries(sides.iter().map(entry))
                .counts(sides.iter().map(count))
                .width(px(176.0))
        }
    }
}
