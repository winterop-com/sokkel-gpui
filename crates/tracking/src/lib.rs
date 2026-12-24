//! What a tracking console follows, read from the feeds that tell of it: aircraft from ADS-B,
//! vessels from AIS, satellites from their orbit elements, hosts from a connection table, incidents
//! from public feeds, and servers from their answers to checks. It draws nothing and asks nothing
//! by itself: a reader takes what the app has fetched, and [`SourceEngine`] runs the app's own
//! reads when they are due. [`simulate`] writes the same feeds from a seed, for a console with none
//! at hand.

mod adsb;
mod affiliation;
mod ais;
mod checks;
mod events;
mod feeds;
mod geo;
mod json;
mod network;
mod orbits;
#[cfg(feature = "http")]
mod request;
pub mod simulate;
mod sources;
mod track;

pub use adsb::*;
pub use affiliation::*;
pub use ais::*;
pub use checks::*;
pub use events::*;
pub use feeds::*;
pub use geo::*;
pub use network::*;
pub use orbits::*;
#[cfg(feature = "http")]
pub use request::FeedRequest;
pub use sources::*;
pub use track::*;
