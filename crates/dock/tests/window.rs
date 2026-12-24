//! What the workspace does in a window, with no picture taken.

use sokkel_gpui_dock::{DockLayout, DockLayoutInput, DockPaneInput, DockPanel};
use sokkel_gpui_testkit::{Test, run, stage};

const TESTS: &[Test] = &[("a pane folded leaves the focus in the workspace", folded_pane)];

fn main() {
    run(TESTS);
}

fn folded_pane() {
    let (mut stage, _) = stage((), |_, _, _| {
        let layout = DockLayoutInput {
            left: Some(DockPaneInput::with(["files"])),
            ..Default::default()
        };
        DockLayout::new("workspace", [DockPanel::new("files", "Files").content("harbor.toml")]).default_value(layout)
    });
    stage.click("Fold");
    assert!(!stage.has("Fold"));
    stage.keys("tab enter");
    assert!(stage.has("Fold"), "the strip's button is next: {:?}", stage.names());
}
