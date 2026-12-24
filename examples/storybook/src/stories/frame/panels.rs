use gpui::{AnyView, App, Context, Pixels, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, IconButton, MenuItem, PaneTab, PaneTabs, PaneTabsSize, PanelSection, Side, SidePanel, SoleTab,
    TextExt, TextRole, col, icons, row, tokens,
};

use crate::Story;

struct Tabs {
    shown: SharedString,
    closed: Vec<SharedString>,
}

impl Render for Tabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let small =
            |id: &'static str, icon, label: &'static str| IconButton::new(id, icon, label).size(ControlSize::Xs);
        let tabs = [
            PaneTab::new("problems", "Problems")
                .count(3)
                .icon(icons::CIRCLE_ALERT)
                .action(small("clear", icons::ERASER, "Clear"))
                .content(div().p(px(12.0)).child("Row 214 has no depth.")),
            PaneTab::new("output", "Output")
                .icon(icons::TERMINAL)
                .closable()
                .content(div().p(px(12.0)).child("Wrote 1,204 rows.")),
            PaneTab::new("ports", "Ports")
                .icon(icons::PLUG)
                .disabled(true)
                .hint("Nothing is served yet"),
        ];
        let tabs: Vec<PaneTab> = tabs
            .into_iter()
            .zip(["problems", "output", "ports"])
            .filter(|(_, id)| !self.closed.iter().any(|closed| closed == id))
            .map(|(tab, _)| tab)
            .collect();
        let strip = |id: &'static str, tabs: Vec<PaneTab>| {
            PaneTabs::new(id, tabs)
                .value(self.shown.clone())
                .on_change(cx.listener(|this, id: &SharedString, _, cx| {
                    this.shown = id.clone();
                    cx.notify();
                }))
                .on_remove(cx.listener(|this, id: &SharedString, _, cx| {
                    this.closed.push(id.clone());
                    cx.notify();
                }))
                .on_add(|_, _, _| {})
                .menu([MenuItem::action("Close every tab", |_, _, _| {}).into()])
        };
        let bare = |size: PaneTabsSize| {
            let tabs = [("a", "Layers"), ("b", "Tags"), ("c", "Notes")];
            PaneTabs::new(("size", size as usize), tabs.map(|(id, label)| PaneTab::new(id, label)))
                .size(size)
                .on_add(|_, _, _| {})
        };
        let few = || {
            ["Problems", "Output", "Stations", "Tags"]
                .into_iter()
                .zip([icons::CIRCLE_ALERT, icons::TERMINAL, icons::MAP_PIN, icons::TAG])
                .map(|(label, icon)| PaneTab::new(label, label).icon(icon))
        };
        col()
            .size_full()
            .p(px(24.0))
            .gap(px(24.0))
            .child(div().h(px(110.0)).w_full().child(strip("main", tabs)))
            .child(row().items_start().gap(px(24.0)).children(
                [PaneTabsSize::Xs, PaneTabsSize::Sm, PaneTabsSize::Md].map(|s| div().w(px(230.0)).child(bare(s))),
            ))
            .child(div().w(px(200.0)).child(PaneTabs::new("narrow", few())))
            .child(
                div()
                    .w(px(200.0))
                    .child(PaneTabs::new("scrolls", few().map(PaneTab::closable)).on_remove(|_, _, _| {})),
            )
    }
}

fn sections() -> impl IntoElement {
    col()
        .child(
            PanelSection::new("Station")
                .action(Button::new("clear", "Clear").ghost().size(ControlSize::Xs))
                .child("Harbor north, 12.5 m"),
        )
        .child(
            PanelSection::new("Last readings")
                .child("1.42 m at 14:20")
                .child("1.38 m at 14:10"),
        )
        .child(PanelSection::new("Notes").last(true).child("Moved in March."))
}

struct Panels {
    width: Pixels,
}

impl Render for Panels {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        row()
            .size_full()
            .items_stretch()
            .child(
                SidePanel::new("left", [PaneTab::new("places", "Places").content(sections())])
                    .side(Side::Left)
                    .limits(px(180.0), px(300.0))
                    .default_size(px(220.0)),
            )
            .child(
                div()
                    .flex_1()
                    .p(px(16.0))
                    .text_role(&t, TextRole::Body)
                    .child("The page between them."),
            )
            .child(
                SidePanel::new(
                    "right",
                    [
                        PaneTab::new("details", "Details").content(sections()),
                        PaneTab::new("history", "History").closable().content(sections()),
                    ],
                )
                .sole_tab(SoleTab::Tab)
                .size(self.width)
                .on_size(cx.listener(|this, width: &Pixels, _, cx| {
                    this.width = *width;
                    cx.notify();
                }))
                .on_remove(|_, _, _| {})
                .on_add(|_, _, _| {})
                .menu([MenuItem::action("Close every tab", |_, _, _| {}).into()]),
            )
    }
}

fn tabs(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Tabs {
        shown: "problems".into(),
        closed: Vec::new(),
    })
    .into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Pane tabs", "Strips", (820.0, 380.0), tabs)
            .act("focus", |s| s.keys("tab right"))
            .act("shown", |s| s.click("Output"))
            .act("menu", |s| s.click("More actions")),
        Story::new("Side panel", "Both sides", (900.0, 420.0), |_, cx| {
            cx.new(|_| Panels { width: px(320.0) }).into()
        })
        .act("dragged", |s| {
            let edge = gpui::point(px(900.0 - 320.0), px(200.0));
            s.drag_and_hold(edge, gpui::point(px(520.0), px(200.0)));
        })
        .act("least", |s| s.keys("tab tab home")),
    ]
}
