use gpui::{AnyView, App, AppContext as _, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, Chip, ControlSize, DocumentTab, DocumentTabs, EditPreview, EditPreviewView, IconButton, PaneHeader,
    SplitPane, TextExt, TextRole, WindowedPane, WindowedPaneButton, col, icons, row, tokens,
};

use crate::{Story, still};

struct Tabs {
    open: Vec<&'static str>,
    active: Option<SharedString>,
}

const NOTES: [&str; 7] = [
    "Welcome",
    "nightly-export",
    "Retry a run",
    "How the harbor's night watch hands over in the morning",
    "import-orders",
    "2026-11-18",
    "Harbor plan",
];

impl Render for Tabs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let tabs = self.open.iter().map(|name| {
            DocumentTab::new(*name, *name)
                .icon(icons::FILE_TEXT)
                .dirty(name.starts_with("Retry") || *name == "Welcome")
                .title(format!("runbooks / {name}"))
        });
        col()
            .size_full()
            .pt(px(8.0))
            .child(
                DocumentTabs::new("tabs", tabs)
                    .active(self.active.clone())
                    .on_active_change(cx.listener(|this, id: &SharedString, _, cx| {
                        this.active = Some(id.clone());
                        cx.notify();
                    }))
                    .on_remove(cx.listener(|this, id: &SharedString, _, cx| {
                        this.open.retain(|name| *name != id.as_ref());
                        if this.active.as_ref() == Some(id) {
                            this.active = this.open.first().map(|name| (*name).into());
                        }
                        cx.notify();
                    }))
                    .end(IconButton::new("recent", icons::HISTORY, "Recent").size(ControlSize::Xs))
                    .end(IconButton::new("new", icons::PLUS, "New note").size(ControlSize::Xs)),
            )
            .child(
                div()
                    .p(px(16.0))
                    .text_role(&t, TextRole::Body)
                    .child(self.active.clone().unwrap_or("Nothing open".into())),
            )
    }
}

fn tabs(count: usize, active: &'static str, cx: &mut App) -> AnyView {
    cx.new(|_| Tabs {
        open: NOTES[..count].to_vec(),
        active: Some(active.into()),
    })
    .into()
}

fn headers(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let framed = |head: PaneHeader| div().w_full().border_1().border_color(t.color("border")).child(head);
    let edit = || Button::new("edit", "Edit").outline().size(ControlSize::Sm);
    col()
        .w_full()
        .gap(px(16.0))
        .child(framed(
            PaneHeader::new()
                .start(IconButton::new("back", icons::ARROW_LEFT, "Back"))
                .title("Orders")
                .meta(Some("12".into()))
                .action(edit()),
        ))
        .child(framed(
            PaneHeader::new()
                .title("Orders")
                .meta(Some("12".into()))
                .panel()
                .action(edit()),
        ))
        .child(framed(
            PaneHeader::new()
                .title("Steps")
                .chip(
                    Chip::status("last", "succeeded", cx)
                        .label("Run 12 succeeded")
                        .into_any_element(),
                )
                .action(edit()),
        ))
        .child(framed(
            PaneHeader::new()
                .title("Orders")
                .description("What came over the harbor desk since midnight.")
                .action(edit()),
        ))
        .child(framed(
            PaneHeader::new()
                .large()
                .code("ORD-1042")
                .title("Two crates of tide gauges for the outer harbor, with their mounts")
                .action(edit())
                .child(Chip::new("state", "Packed"))
                .child(Chip::new("place", "Outer harbor")),
        ))
}

fn words(words: &'static str, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    div().size_full().p(px(12.0)).text_role(&t, TextRole::Body).child(words)
}

fn split(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let framed = |split: SplitPane| {
        row()
            .items_stretch()
            .w_full()
            .h(px(180.0))
            .border_1()
            .border_color(t.color("border"))
            .child(split)
    };
    col()
        .w_full()
        .gap(px(24.0))
        .child(framed(
            SplitPane::new(
                "across",
                words("The list", window, cx),
                words("What is open", window, cx),
            )
            .default_share(0.35),
        ))
        .child(framed(
            SplitPane::new("down", words("The map", window, cx), words("Its table", window, cx)).down(),
        ))
}

fn edits(pane: bool, view: EditPreviewView, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let edit = words("# Night watch\n\nHands over at six.", window, cx).code_role(&t, TextRole::Body);
    let preview = col()
        .gap(px(8.0))
        .child(div().text_role(&t, TextRole::DetailTitle).child("Night watch"))
        .child(div().text_role(&t, TextRole::Body).child("Hands over at six."));
    let part = EditPreview::new("edit", edit, preview)
        .view(view)
        .edit_action(IconButton::new("format", icons::BOLD, "Bold").size(ControlSize::Sm))
        .preview_action(IconButton::new("copy", icons::COPY, "Copy").size(ControlSize::Sm));
    let part = if pane { part.pane() } else { part };
    col()
        .size_full()
        .when(pane, |frame| frame.border_1().border_color(t.color("border")))
        .child(part)
}

/// A pane that opens near the size of the window, a reference beside it there.
fn windowed(own: bool, open: bool, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let pane = WindowedPane::new("notes", "Night watch", move |_, window, cx| {
        let head = PaneHeader::new().title("Night watch");
        let head = if own {
            head.action(WindowedPaneButton::new().size(ControlSize::Sm).label("Pop out"))
        } else {
            head
        };
        col()
            .size_full()
            .child(head)
            .child(words("Hands over at six, by the harbor desk.", window, cx))
    })
    .aside(words("What the desk writes down.", window, cx));
    let pane = if own { pane.own_button().keep_pane() } else { pane };
    let pane = if open { pane.open(true) } else { pane };
    div().size_full().p(px(16.0)).child(
        div()
            .w_full()
            .h(px(180.0))
            .border_1()
            .border_color(t.color("border"))
            .child(pane),
    )
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("document tabs", "", (760.0, 120.0), |_, cx| tabs(4, "Retry a run", cx))
            .act("hover", |s| s.hover("nightly-export"))
            .act("keys", |s| s.keys("tab right")),
        Story::new("document tabs", "scrolled", (560.0, 120.0), |_, cx| {
            tabs(7, "Harbor plan", cx)
        })
        .light_only(),
        Story::new("pane header", "", (560.0, 400.0), |_, cx| still(cx, headers)),
        Story::new("pane header", "narrow", (260.0, 620.0), |_, cx| still(cx, headers)).light_only(),
        Story::new("windowed pane", "", (860.0, 480.0), |_, cx| {
            still(cx, |window, cx| windowed(false, false, window, cx))
        })
        .act("opened", |s| s.click("Expand")),
        Story::new("windowed pane", "own button", (860.0, 480.0), |_, cx| {
            still(cx, |window, cx| windowed(true, true, window, cx))
        })
        .light_only(),
        Story::new("windowed pane", "narrow", (420.0, 480.0), |_, cx| {
            still(cx, |window, cx| windowed(true, true, window, cx))
        })
        .light_only(),
        Story::new("split pane", "", (760.0, 440.0), |_, cx| still(cx, split))
            .act("keys", |s| s.keys("tab right right")),
        Story::new("split pane", "narrow", (420.0, 440.0), |_, cx| still(cx, split)).light_only(),
        Story::new("edit preview", "", (860.0, 400.0), |_, cx| {
            still(cx, |window, cx| edits(false, EditPreviewView::Both, window, cx))
        }),
        Story::new("edit preview", "narrow", (420.0, 420.0), |_, cx| {
            still(cx, |window, cx| edits(false, EditPreviewView::Both, window, cx))
        })
        .light_only()
        .act("switched", |s| s.click("Preview")),
        Story::new("edit preview", "pane", (860.0, 400.0), |_, cx| {
            still(cx, |window, cx| edits(true, EditPreviewView::Both, window, cx))
        }),
        Story::new("edit preview", "pane narrow", (420.0, 420.0), |_, cx| {
            still(cx, |window, cx| edits(true, EditPreviewView::Both, window, cx))
        })
        .light_only(),
        Story::new("edit preview", "options", (420.0, 420.0), |_, cx| {
            still(cx, |window, cx| {
                let options = words("Title, metric and thresholds.", window, cx);
                let preview = words("The panel as it will be.", window, cx);
                EditPreview::new("options", options, preview)
                    .pane()
                    .edit_label("Options")
            })
        })
        .light_only(),
        Story::new("edit preview", "pane read", (860.0, 400.0), |_, cx| {
            still(cx, |window, cx| edits(true, EditPreviewView::Preview, window, cx))
        })
        .light_only(),
    ]
}
