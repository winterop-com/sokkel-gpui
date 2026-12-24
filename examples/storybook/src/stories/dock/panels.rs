//! The harbor's pier scene, as an editor's panels show it.

use std::rc::Rc;

use gpui::{SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ControlSize, DescriptionList, Fact, IconButton, PanelSection, TextExt, TextRole, Tree, TreeNode, Weight, col,
    icons, row, tokens,
};
use sokkel_gpui_dock::DockPanel;

pub fn panels() -> Vec<DockPanel> {
    let facts = |title: &'static str, facts: [(&'static str, &'static str); 3]| {
        PanelSection::new(title).child(DescriptionList::new(facts.map(|(term, value)| Fact::new(term, value))).small())
    };
    let small = |id: &'static str, icon, label: &'static str| IconButton::new(id, icon, label).size(ControlSize::Xs);
    vec![
        DockPanel::new("hierarchy", "Hierarchy")
            .icon(icons::LIST_TREE)
            .content(Tree::new("hierarchy", "Hierarchy", nodes()).default_open(["pier-scene"]))
            .action(small("collapse", icons::CHEVRONS_DOWN_UP, "Collapse all")),
        DockPanel::new("tweaks", "Tweaks")
            .icon(icons::SLIDERS_HORIZONTAL)
            .content(facts(
                "Tweaks",
                [
                    ("Beam speed", "12 deg/s"),
                    ("Foghorn interval", "30 s"),
                    ("Wave height", "0.4 m"),
                ],
            )),
        DockPanel::new("scene", "Scene").icon(icons::SUN).content(facts(
            "Pier scene",
            [("Sky", "Dusk"), ("Fog density", "0.24"), ("Ambient", "Harbor evening")],
        )),
        DockPanel::new("console", "Console")
            .icon(icons::SCROLL_TEXT)
            .content(Console)
            .action(small("clear", icons::LIST_X, "Clear")),
        DockPanel::new("notes", "Notes").content(div().p(px(16.0)).child("The lamp turns slower after dusk.")),
    ]
}

fn nodes() -> Rc<Vec<TreeNode>> {
    let leaf = |id: &'static str, label: &'static str, icon| TreeNode::new(id, label).icon(icon);
    let part = |id: &'static str, label: &'static str, children: Vec<TreeNode>| {
        TreeNode::new(id, label).icon(icons::BOX).children(children)
    };
    Rc::new(vec![
        TreeNode::new("pier-scene", "Pier scene")
            .icon(icons::BOXES)
            .children(vec![
                leaf("camera", "Main camera", icons::CAMERA),
                leaf("sun", "Sun light", icons::SUN),
                leaf("water", "Water", icons::WAVES),
                part("pier", "Pier", vec![leaf("planks", "Planks", icons::BOX)]),
                part("lighthouse", "Lighthouse", vec![leaf("lamp", "Lamp", icons::LAMP)]),
                part("boats", "Boats", vec![leaf("skiff", "Skiff", icons::PACKAGE)]),
            ]),
    ])
}

/// What the scene's scripts wrote while it played.
#[derive(IntoElement)]
struct Console;

impl RenderOnce for Console {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let t = tokens(window, cx);
        let lines = [
            ("20:14:02", "scene", "Loaded Pier scene with 12 objects"),
            ("20:14:02", "beam.lua", "Beam turns at 12 degrees a second"),
            ("20:14:05", "foghorn", "Played from Lighthouse"),
            ("20:14:07", "beam.lua", "Fog density 0.24 is above 0.2"),
        ];
        col().py(px(8.0)).children(lines.map(|(at, source, text)| {
            row()
                .px(px(12.0))
                .gap(px(12.0))
                .code_role(&t, TextRole::Xs)
                .child(div().text_color(t.color("muted-foreground")).child(at))
                .child(div().w(px(64.0)).flex_none().child(source))
                .child(div().min_w_0().truncate().child(SharedString::from(text)))
        }))
    }
}

/// The documents, here a viewport waiting for its scene.
pub fn viewport() -> impl IntoElement {
    Viewport
}

#[derive(IntoElement)]
struct Viewport;

impl RenderOnce for Viewport {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let t = tokens(window, cx);
        col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .child(div().weight(&t, Weight::Medium).child("Viewport"))
            .child(
                div()
                    .text_role(&t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child("The pier scene draws here."),
            )
    }
}
