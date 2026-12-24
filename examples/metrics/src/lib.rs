//! Metrics, ported one to one from sokkel-ui's `examples/metrics/web`: live dashboards over a
//! simulated source of time series and logs, a panel editor with a live preview, and alerts.

pub mod alerting;
mod alerts;
mod app;
mod board;
mod choice;
mod controls;
mod dashboards;
mod dialogs;
mod editor;
pub mod model;
mod panel_data;
mod panels;
mod place;
mod query;
mod rule_form;
mod settings;
pub mod source;

pub use app::{Kept, Metrics};
