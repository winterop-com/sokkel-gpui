//! The dashboard around its panels: the grid, the rows that collapse, the bar of variables at the
//! top, and the user's own layout.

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
