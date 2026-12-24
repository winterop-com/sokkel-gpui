//! Analytics, ported one to one from sokkel-ui's `examples/analytics/web`: a company's figures on
//! dashboards a person arranges, with the teams, invoices, funnels, reports and goals behind them,
//! over a simulated server that sends an event every second or two.

pub mod app;
pub mod board;
pub mod collections;
pub mod csv;
pub mod days;
pub mod dialogs;
pub mod metrics;
pub mod model;
pub mod order;
pub mod pages;
pub mod panels;
pub mod parts;
pub mod progress;
pub mod reads;
pub mod seed;
pub mod settings;
pub mod shell;
pub mod stream;
pub mod view;
pub mod world;

#[cfg(test)]
mod tests;

pub use app::Analytics;
