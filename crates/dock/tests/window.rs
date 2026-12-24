//! What the workspace does in a window, with no picture taken.

use gpui::prelude::*;
use sokkel_gpui_dock::{DockLayout, DockLayoutInput, DockPaneInput, DockPanel};
use sokkel_gpui_testkit::{Test, run, stage};

const TESTS: &[Test] = &[
    ("a pane folded leaves the focus in the workspace", folded_pane),
    ("a named layout is remembered", a_named_layout_is_remembered),
];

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

fn a_named_layout_is_remembered() {
    let dock = |id: &'static str, title: &'static str| {
        DockLayout::new(id, [DockPanel::new("files", title).content("harbor.toml")]).remember("editor")
    };
    let (mut stage, _) = stage(false, move |both, _, _| {
        gpui::div()
            .size_full()
            .child(gpui::div().h(gpui::px(200.0)).child(dock("one", "Files")))
            .children(both.then(|| gpui::div().h(gpui::px(200.0)).child(dock("two", "Files"))))
    });
    stage.click("Fold");
    stage.settle();
    let kept = stage.update(|_, cx| sokkel_gpui::memory::kept("dock-layout.editor", cx));
    let kept: DockLayoutInput = serde_json::from_str(&kept.expect("kept")).expect("a layout");
    assert!(kept.left.is_some_and(|left| left.folded));
    assert!(!stage.has("Fold"));
}
