//! Records, ported one to one from sokkel-ui's `examples/records/web`: forms filled in sections or
//! in a grid of counts, responses and their receipts, households and their visits, places on a map,
//! the server's API and the health of its metadata.

mod app;
pub mod data;
mod pages;
mod parts;

pub use app::Records;
