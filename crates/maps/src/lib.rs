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
mod boundary;
mod camera;
mod chart;
mod compass;
mod control;
mod coordinates;
mod coverage;
mod feature;
mod follow;
mod geodesy;
mod globe;
mod go_to;
mod grid;
#[cfg(feature = "http")]
mod http;
mod image;
mod layer;
mod layer_list;
mod layer_toggle;
mod legend;
mod link;
mod middle;
mod motion;
mod note;
mod packed;
mod paint;
mod period_slider;
mod point;
mod popup;
mod readout;
mod ruler;
mod scale;
mod search;
mod shape_layer;
mod state;
mod street_names;
mod street_plan;
mod streets;
mod tiles;
mod tone;
mod track;
mod view;
mod zone;

pub use area::*;
pub use basemap::*;
pub use boundary::*;
pub use camera::{Camera, Projection, ZoomPitch};
pub use chart::RoadClass;
pub use compass::*;
pub use control::MapButton;
pub use coordinates::*;
pub use coverage::*;
pub use feature::*;
pub use follow::*;
pub use geodesy::*;
pub use go_to::*;
pub use grid::*;
#[cfg(feature = "http")]
pub use http::*;
pub use image::MapImage;
pub use layer::*;
pub use layer_list::*;
pub use layer_toggle::*;
pub use legend::*;
pub use link::*;
pub use middle::*;
pub use motion::TrackMotion;
pub use note::*;
pub use period_slider::*;
pub use point::*;
pub use popup::*;
pub use readout::*;
pub use ruler::*;
pub use scale::{AreaEmphasis, ColorScale, MapColor, MapValue};
pub use search::*;
pub use shape_layer::*;
pub use state::{MapEvent, MapState};
pub use street_plan::{Street, StreetPlan};
pub use streets::VectorSource;
pub use tiles::{Credit, TileError, TileId, TileSource};
pub use tone::MapTone;
pub use track::*;
pub use view::*;
pub use zone::*;
