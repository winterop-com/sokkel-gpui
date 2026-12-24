//! The dashboard around its panels: the grid they stand in, rows that fold, the bar of variables
//! over it, and the reader's own arrangement.

mod arrange;
mod edit;
mod grid;
mod kpi_row;
mod row;
mod variables;

pub use arrange::{DashboardArrange, DashboardItem, DashboardWidget};
pub use edit::{DashboardEdit, DashboardEditActions};
pub use grid::{DashboardGrid, PanelSpan};
pub use kpi_row::KpiRow;
pub use row::DashboardRow;
pub use variables::{Variable, VariablesBar};
