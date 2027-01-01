//! What the workspace does in a window, with no picture taken.

use gpui::prelude::*;
use sokkel_gpui::{col, probe};
use sokkel_gpui_dock::{DockLayout, DockLayoutInput, DockPaneInput, DockPanel, DockSide};
use sokkel_gpui_testkit::{Test, run, stage};

const TESTS: &[Test] = &[
    ("a pane folded leaves the focus in the workspace", folded_pane),
    ("a side toggled outside has no button of its own", outside),
    ("a named layout is remembered", a_named_layout_is_remembered),
    ("a panel that fills its pane is no taller", a_panel_fills_its_pane),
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

fn outside() {
    for folded in [false, true] {
        let (mut stage, _) = stage(folded, |folded, _, _| {
            let layout = DockLayoutInput {
                left: Some(DockPaneInput::with(["files"]).folded(*folded)),
                ..Default::default()
            };
            DockLayout::new("workspace", [DockPanel::new("files", "Files").content("harbor.toml")])
                .value(layout)
                .toggle_outside([DockSide::Left])
        });
        assert!(stage.has("Files"));
        assert!(!stage.has("Fold") && !stage.has("Open the left pane"));
    }
}

fn a_panel_fills_its_pane() {
    let foot = |fill: bool| {
        let (mut stage, _) = stage((), move |_, _, _| {
            let layout = DockLayoutInput {
                left: Some(DockPaneInput::with(["log"])),
                ..Default::default()
            };
            let lines = gpui::div().flex_1().min_h_0().child(gpui::div().h(gpui::px(2000.0)));
            let log = col().size_full().child(lines).child(probe("Foot")).child("the foot");
            let panel = DockPanel::new("log", "Log").content(log);
            let panel = if fill { panel.fill() } else { panel };
            DockLayout::new("workspace", [panel]).default_value(layout)
        });
        let window = stage.update(|window, _| window.viewport_size().height);
        (stage.find("Foot").bottom(), window)
    };
    let (filled, window) = foot(true);
    assert!(filled <= window);
    assert!(foot(false).0 > window);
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
