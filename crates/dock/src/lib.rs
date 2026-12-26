//! The workspace of an editor for sokkel-gpui, with panes on the left, the right and the bottom
//! around the documents. Each pane is a tab strip of panels. The user can drag, fold, maximize and
//! resize them. The layout is plain data ([`DockLayoutValue`]) that an app can save, and
//! [`dock_layout_reduce`] makes its changes.

mod carry;
mod dock_layout;
mod layout;

pub use dock_layout::{DockBottomSpan, DockLayout, DockPanel};
pub use layout::{
    DOCK_SIDES, DockAction, DockLayoutInput, DockLayoutValue, DockPane, DockPaneInput, DockSide, dock_layout,
    dock_layout_reduce, dock_pane_min, dock_pane_size,
};
