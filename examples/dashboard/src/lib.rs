//! Dashboard, ported one to one from sokkel-ui's `examples/dashboard/web`: dashboards of live
//! widgets a person arranges, over a simulated source.

mod actions;
mod app;
mod board;
mod configure;
mod list;
pub mod live;
pub mod model;
mod naming;
mod settings;
mod sites;
mod widgets;

pub use app::Dashboards;
