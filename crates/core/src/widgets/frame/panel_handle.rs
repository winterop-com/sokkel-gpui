//! The app's handle for the panel beside the page of a shell. As a column, its state is kept. As a sheet, it is not.

use gpui::{App, AppContext as _, Entity};

/// The state of a [`PanelHandle`], for an app that observes it.
pub struct PanelState {
    column: bool,
    sheet: bool,
    /// The window was narrow as the shell was last drawn, so what shows is the sheet.
    narrow: bool,
}

impl PanelState {
    /// Whether the panel shows, as the column or as the sheet. The width of the window decides which one.
    pub fn is_open(&self) -> bool {
        if self.narrow { self.sheet } else { self.column }
    }

    /// Whether the panel is a sheet on top of the page. This is so while the window is narrow.
    pub fn is_sheet(&self) -> bool {
        self.narrow
    }

    /// Whether the column shows on a wide window. The app can keep this between runs.
    pub fn column(&self) -> bool {
        self.column
    }

    fn set(&mut self, open: bool) {
        if self.narrow {
            self.sheet = open;
        } else {
            self.column = open;
        }
    }

    /// Follows the window's width; a sheet is gone as the window crosses it.
    pub(super) fn stand(&mut self, narrow: bool) {
        if self.narrow != narrow {
            (self.narrow, self.sheet) = (narrow, false);
        }
    }

    pub(super) fn drop_sheet(&mut self) {
        self.sheet = false;
    }
}

/// Controls the panel of a [`Shell`](super::Shell). It keeps the column as the user left it while the sheet opens and
/// closes.
///
/// The app keeps one handle, gives it to `Shell::panel_held_by`, and opens or closes the panel with it from a command.
/// To keep the state of the column, the app observes the handle's [`state`](Self::state).
#[derive(Clone)]
pub struct PanelHandle(Entity<PanelState>);

impl PanelHandle {
    /// `column` tells whether the column shows at the start.
    pub fn new(column: bool, cx: &mut App) -> Self {
        Self(cx.new(|_| PanelState {
            column,
            sheet: false,
            narrow: false,
        }))
    }

    pub fn is_open(&self, cx: &App) -> bool {
        self.0.read(cx).is_open()
    }

    pub fn is_sheet(&self, cx: &App) -> bool {
        self.0.read(cx).is_sheet()
    }

    pub fn column(&self, cx: &App) -> bool {
        self.0.read(cx).column()
    }

    /// Shows or hides the panel in the form for the width of the window: the column or the sheet.
    pub fn set(&self, open: bool, cx: &mut App) {
        self.0.update(cx, |state, cx| {
            if state.is_open() != open {
                state.set(open);
                cx.notify();
            }
        });
    }

    pub fn toggle(&self, cx: &mut App) {
        self.set(!self.is_open(cx), cx);
    }

    pub fn state(&self) -> &Entity<PanelState> {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_column_is_kept_past_the_sheet() {
        let mut state = PanelState {
            column: true,
            sheet: false,
            narrow: false,
        };
        state.stand(true);
        assert!(!state.is_open() && state.column());
        state.set(true);
        assert!(state.is_open());
        state.stand(false);
        assert!(state.is_open());
        state.stand(true);
        assert!(!state.is_open(), "the sheet does not come back by itself");
    }
}
