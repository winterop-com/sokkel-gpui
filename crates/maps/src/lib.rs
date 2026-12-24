//! A map and what is drawn on it, for sokkel-gpui: a small Web Mercator engine over raster tiles or
//! drawn outlines, and sokkel-ui's layers and tools on it.
//!
//! ```no_run
//! # fn view(cx: &mut gpui::App) -> impl gpui::IntoElement {
//! use gpui::AppContext as _;
//! use sokkel_gpui_maps::{Basemap, MapState, MapView};
//!
//! let state = cx.new(|_| MapState::at((60.4, 5.27), 7.0)); // held by the app's view
//! MapView::new(&state, "Harbor watch").basemap(Basemap::world())
//! # }
//! ```

mod area;
mod basemap;
mod camera;
mod compass;
mod control;
mod coordinates;
mod coverage;
mod follow;
mod geodesy;
mod go_to;
#[cfg(feature = "http")]
mod http;
mod layer;
mod layer_toggle;
mod link;
mod motion;
mod note;
mod paint;
mod readout;
mod ruler;
mod search;
mod state;
mod tiles;
mod tone;
mod track;
mod view;
mod zone;

pub use area::*;
pub use basemap::*;
pub use camera::{Camera, Projection};
pub use compass::*;
pub use control::MapButton;
pub use coordinates::*;
pub use coverage::*;
pub use follow::*;
pub use geodesy::*;
pub use go_to::*;
#[cfg(feature = "http")]
pub use http::*;
pub use layer::*;
pub use layer_toggle::*;
pub use link::*;
pub use motion::TrackMotion;
pub use note::*;
pub use readout::*;
pub use ruler::*;
pub use search::*;
pub use state::{MapEvent, MapState};
pub use tiles::{Credit, TileError, TileId, TileSource};
pub use tone::MapTone;
pub use track::*;
pub use view::*;
pub use zone::*;
