mod panels;

use gpui::{AnyView, App, Context, Point, Render, Window, div, point, prelude::*, px};
use sokkel_gpui::{CodeBlock, CodeLanguage};
use sokkel_gpui_dock::{DockBottomSpan, DockLayout, DockLayoutInput, DockLayoutValue, DockPaneInput, DockSide};
use sokkel_gpui_testkit::Stage;

use crate::Story;
use panels::{panels, viewport};

const ROOM: (f32, f32) = (960.0, 640.0);

fn simple() -> DockLayoutInput {
    DockLayoutInput {
        left: Some(DockPaneInput::with(["hierarchy", "tweaks"])),
        right: Some(DockPaneInput::with(["scene"])),
        bottom: Some(DockPaneInput::with(["console"])),
        closed: vec!["notes".into()],
        ..Default::default()
    }
}

fn folded() -> DockLayoutInput {
    DockLayoutInput {
        left: Some(DockPaneInput::with(["hierarchy", "tweaks", "notes"]).folded(true)),
        bottom: Some(DockPaneInput::with(["console"]).folded(true)),
        closed: vec![],
        ..simple()
    }
}

/// A workspace held by the part from `layout` on.
struct Workspace {
    layout: fn() -> DockLayoutInput,
    span: DockBottomSpan,
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        DockLayout::new("workspace", panels())
            .default_value((self.layout)())
            .bottom_span(self.span)
            .child(viewport())
    }
}

/// The layout held by the page, as an app keeps it: the documents show it as it changes.
struct Held {
    layout: DockLayoutInput,
}

impl Render for Held {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let json = serde_json::to_string_pretty(&self.layout).expect("a layout is plain data");
        DockLayout::new("workspace", panels())
            .value(self.layout.clone())
            .on_change(cx.listener(|this, layout: &DockLayoutValue, _, cx| {
                this.layout = layout.into();
                cx.notify();
            }))
            .child(
                div().p(px(16.0)).child(
                    CodeBlock::new("json", json)
                        .language(CodeLanguage::Json)
                        .title("Layout"),
                ),
            )
    }
}

fn workspace(cx: &mut App, span: DockBottomSpan, layout: fn() -> DockLayoutInput) -> AnyView {
    cx.new(|_| Workspace { layout, span }).into()
}

fn tab(s: &mut Stage, name: &str) -> Point<gpui::Pixels> {
    s.find(name).center()
}

pub fn stories() -> Vec<Story> {
    use DockBottomSpan::{Documents, Full};
    vec![
        Story::new("Dock layout", "panes", ROOM, |_, cx| workspace(cx, Documents, simple))
            .act("over a tab", |s| {
                let (from, to) = (tab(s, "Console"), tab(s, "Tweaks"));
                s.drag_and_hold(from, to);
            })
            .act("over a pane", |s| {
                let from = tab(s, "Console");
                s.drag_and_hold(from, point(px(800.0), px(420.0)));
            })
            .act("moved", |s| {
                let (from, to) = (tab(s, "Console"), tab(s, "Tweaks"));
                s.drag(from, to);
            })
            .act("carried by key", |s| {
                s.activate();
                s.click("Tweaks");
                s.keys("enter right right");
            })
            .act("landed by key", |s| {
                s.activate();
                s.click("Tweaks");
                s.keys("enter right right enter");
            })
            .act("put back", |s| {
                s.click("Tweaks");
                s.keys("space right right escape");
            })
            .act("resized", |s| {
                s.drag(point(px(279.0), px(300.0)), point(px(200.0), px(300.0)));
                s.keys("tab");
            })
            .act("narrow", |s| {
                s.drag(point(px(279.0), px(300.0)), point(px(40.0), px(300.0)));
            })
            .act("menu", |s| s.click("More actions"))
            .act("double click", |s| {
                let at = tab(s, "Scene");
                s.press_at(at, 1);
                s.press_at(at, 2);
            })
            .act("restored", |s| {
                let at = tab(s, "Scene");
                s.press_at(at, 1);
                s.press_at(at, 2);
                s.keys("escape");
            }),
        Story::new("Dock layout", "folded", ROOM, |_, cx| workspace(cx, Documents, folded))
            .act("hover", |s| {
                s.hover("Tweaks");
                s.advance(std::time::Duration::from_secs(1));
            })
            .act("over a strip", |s| {
                let from = tab(s, "Scene");
                s.drag_and_hold(from, point(px(16.0), px(400.0)));
            })
            .act("from a strip", |s| {
                let (from, to) = (tab(s, "Tweaks"), tab(s, "Scene"));
                s.drag(from, to);
            })
            .act("opened at notes", |s| s.click("Notes")),
        Story::new("Dock layout", "closed", ROOM, |_, cx| {
            workspace(cx, Documents, || DockLayoutInput {
                left: Some(DockPaneInput::with(["hierarchy", "tweaks", "notes"])),
                closed: vec!["scene".into(), "console".into()],
                ..Default::default()
            })
        })
        .act("reopen", |s| s.click("Reopen a panel"))
        .act("dragged", |s| {
            let from = tab(s, "Tweaks");
            s.drag_and_hold(from, point(px(500.0), px(300.0)));
        })
        .act("over an edge", |s| {
            let from = tab(s, "Tweaks");
            s.drag_and_hold(from, point(px(950.0), px(300.0)));
        }),
        Story::new("Dock layout", "maximized", ROOM, |_, cx| {
            workspace(cx, Documents, || DockLayoutInput {
                maximized: Some(DockSide::Bottom),
                ..simple()
            })
        })
        .light_only(),
        Story::new("Dock layout", "full width bottom", ROOM, |_, cx| {
            workspace(cx, Full, || DockLayoutInput {
                left: Some(DockPaneInput::with(["hierarchy", "tweaks"]).folded(true)),
                ..simple()
            })
        })
        .light_only(),
        Story::new("Dock layout", "held", ROOM, |_, cx| {
            cx.new(|_| Held { layout: simple() }).into()
        })
        .light_only()
        .act("changed", |s| {
            let (from, to) = (tab(s, "Console"), tab(s, "Tweaks"));
            s.drag(from, to);
        }),
        Story::new("Dock layout", "phone", (390.0, 640.0), |_, cx| {
            workspace(cx, Documents, simple)
        })
        .phone()
        .act("opened", |s| s.click("Tweaks"))
        .act("folded again", |s| {
            s.click("Tweaks");
            s.press_at(point(px(350.0), px(200.0)), 1);
        }),
        Story::new("Dock layout", "phone full", (344.0, 640.0), |_, cx| {
            workspace(cx, Full, simple)
        })
        .phone()
        .light_only()
        .act("opened", |s| s.click("Open the right pane")),
    ]
}
