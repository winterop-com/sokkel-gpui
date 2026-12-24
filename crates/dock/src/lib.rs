//! An editor's workspace for sokkel-gpui: panes on the left, the right and the bottom around the
//! documents, each a tab strip of panels a person drags, folds, maximizes and resizes. The layout is
//! plain data ([`DockLayoutValue`]) an app can save, and its steps are [`dock_layout_reduce`]'s.

mod carry;
mod dock_layout;
mod layout;

pub use dock_layout::{DockBottomSpan, DockLayout, DockPanel};
pub use layout::{
    DOCK_SIDES, DockAction, DockLayoutInput, DockLayoutValue, DockPane, DockPaneInput, DockSide, dock_layout,
    dock_layout_reduce, dock_pane_min, dock_pane_size,
};
