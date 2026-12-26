//! The data of a tracking console, from the feeds that report it:
//!
//! - aircraft from ADS-B
//! - vessels from AIS
//! - satellites from their orbit elements
//! - hosts from a connection table
//! - incidents from public feeds
//! - servers from their answers to checks
//!
//! The crate draws nothing, and sends no request by itself. A reader takes the data that the app
//! has fetched. [`SourceEngine`] runs the app's own reads when they are due. [`simulate`] writes
//! the same feeds from a seed, for a console without a live feed.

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
