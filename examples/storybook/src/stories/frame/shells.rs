use gpui::{AnyView, App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Banner, Button, Crumb, IconButton, InputState, PageHeader, PaneTab, PanelSection, Rail, RailMode, SearchField,
    Shell, ShellHead, ShellPage, ShellPanel, SidePanel, StatusItem, StatusLine, StatusTone, TextExt, TextRole,
    ToolbarItem, TopBar, TrailEnds, col, desktop, icons, place_commands, row, tokens,
};
use sokkel_gpui_dock::{DockLayout, DockLayoutInput, DockLayoutValue, DockPaneInput, DockPanel, DockSide, dock_layout};

use super::rails::{account, places};
use crate::Story;

/// How a story's app stands in its shell.
#[derive(Clone, Copy, Default)]
struct Frame {
    own_panel: bool,
    head: bool,
    strip: bool,
    hidden: bool,
    bare: bool,
    window: bool,
    topless: bool,
}

/// Where macOS draws a window's own buttons when its title bar is hidden: a picture has none.
pub fn window_buttons() -> impl IntoElement {
    let inks = [0xff5f57, 0xfebc2e, 0x28c840];
    row()
        .absolute()
        .left(px(12.0))
        .top(px(16.0))
        .gap(px(9.0))
        .children(inks.map(|ink| div().size(px(14.0)).rounded_full().bg(gpui::rgb(ink))))
}

struct Framed {
    frame: Frame,
    shown: SharedString,
    collapsed: bool,
}

fn crumbs(shown: &str) -> [Crumb; 3] {
    [
        Crumb::new("Jobs").on_click(|_, _, _| {}),
        Crumb::new("nightly-export").code().on_click(|_, _, _| {}),
        Crumb::new(shown.to_owned()),
    ]
}

fn details() -> impl IntoElement {
    col()
        .child(PanelSection::new("Owner").child("grace"))
        .child(PanelSection::new("Schedule").child("Every night at 02:00"))
        .child(
            PanelSection::new("Notes")
                .last(true)
                .child("Skips stations with no reading."),
        )
}

impl Render for Framed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let this = cx.weak_entity();
        let go = move |id: SharedString, cx: &mut App| {
            this.update(cx, |this: &mut Self, cx| {
                this.shown = id;
                cx.notify();
            })
            .ok();
        };
        let frame = self.frame;
        let rail = Rail::new("rail", "Tidevann", places(&self.shown, go))
            .on_home(|_, _, _| {})
            .collapsed(self.collapsed)
            .on_collapsed_change(cx.listener(|this, to: &bool, _, cx| {
                this.collapsed = *to;
                cx.notify();
            }))
            .foot(account);
        let top = TopBar::new("top").action(IconButton::new("help", icons::CIRCLE_QUESTION_MARK, "Help"));
        let header = || {
            PageHeader::new("header", "Runs of the nightly export")
                .trail(crumbs("Runs"))
                .description("Every run since March, newest first.")
                .primary(ToolbarItem::new("run", "Run now", |_, _| {}))
        };
        let runs = (0..24).map(|i| {
            row()
                .flex_none()
                .h(px(32.0))
                .justify_between()
                .border_b_1()
                .border_color(t.color("border"))
                .text_role(&t, TextRole::Body)
                .child(format!("Run {}", 118 - i))
                .child(div().text_color(t.color("muted-foreground")).child("1 min 12 s"))
        });
        let page = ShellPage::new()
            .when(!frame.head, |p| p.child(header()))
            .child(col().children(runs));
        let commands = place_commands(&places(&self.shown, |_, _| {}), cx);
        let shell = Shell::new("shell")
            .commands(commands)
            .rail(rail)
            .when(!frame.topless, |s| s.top(top))
            .route(self.shown.clone())
            .phone_tabs(4)
            .when(frame.hidden, |s| s.rail_mode(RailMode::Hidden))
            .when(!frame.bare, |s| {
                s.panel(SidePanel::new(
                    "panel",
                    [
                        PaneTab::new("details", "Details").icon(icons::INFO).content(details()),
                        PaneTab::new("history", "History")
                            .icon(icons::HISTORY)
                            .content(details()),
                    ],
                ))
                .banner(Banner::new("restart", "The server restarts at 22:00."))
                .foot(
                    StatusLine::new()
                        .note("nightly-export is running")
                        .tone(StatusTone::Live)
                        .live()
                        .item(StatusItem::new("harbor").label("project"))
                        .item(StatusItem::new("a91f3c").label("commit").code()),
                )
            })
            .when(frame.strip, |s| s.panel_strip());
        let shell = shell
            .when(frame.head, |s| s.child(ShellHead::new().child(header())))
            .when(frame.own_panel, |s| {
                s.child(
                    ShellPanel::new(SidePanel::new(
                        "run",
                        [PaneTab::new("run", "Run 118").content(details())],
                    ))
                    .words("Show the run", "Hide the run"),
                )
            })
            .child(page);
        div()
            .relative()
            .size_full()
            .child(desktop::buttons(frame.window, shell))
            .when(frame.window, |page| page.child(window_buttons()))
    }
}

fn framed(frame: Frame, cx: &mut App) -> AnyView {
    cx.new(|_| Framed {
        frame,
        shown: "runs".into(),
        collapsed: false,
    })
    .into()
}

/// An editor: no rail, and the button of its top bar folds the left pane.
struct Editor {
    layout: DockLayoutInput,
    window: bool,
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = dock_layout(Some(&self.layout), &["files", "console"]);
        let open = layout.is_open(DockSide::Left);
        let top = TopBar::new("top")
            .sidebar(
                open,
                cx.listener(move |this: &mut Self, open: &bool, _, cx| {
                    this.layout = layout.with_open(DockSide::Left, *open).into();
                    cx.notify();
                }),
            )
            .trail([
                Crumb::new("harbor").on_click(|_, _, _| {}),
                Crumb::new("nightly-export"),
            ])
            .action(IconButton::new("help", icons::CIRCLE_QUESTION_MARK, "Help"));
        let panels = [
            DockPanel::new("files", "Files")
                .icon(icons::FOLDER)
                .content(col().p(px(12.0)).children(["nightly-export", "sync-inventory"])),
            DockPanel::new("console", "Console")
                .icon(icons::TERMINAL)
                .content(div().p(px(12.0)).child("Export finished")),
        ];
        let dock = DockLayout::new("workspace", panels)
            .value(self.layout.clone())
            .on_change(cx.listener(|this, layout: &DockLayoutValue, _, cx| {
                this.layout = layout.into();
                cx.notify();
            }))
            .toggle_outside([DockSide::Left])
            .child(div().p(px(16.0)).child("Every night at 02:00"));
        let shell = Shell::new("editor").rail_mode(RailMode::None).top(top).child(dock);
        div()
            .relative()
            .size_full()
            .child(desktop::buttons(self.window, shell))
            .when(self.window, |page| page.child(window_buttons()))
    }
}

fn editor(window: bool, cx: &mut App) -> AnyView {
    let layout = DockLayoutInput {
        left: Some(DockPaneInput::with(["files"])),
        bottom: Some(DockPaneInput::with(["console"])),
        ..Default::default()
    };
    cx.new(|_| Editor { layout, window }).into()
}

fn top_bars(window: &mut Window, cx: &mut App) -> AnyView {
    let search = cx.new(|cx| InputState::new(window, cx));
    crate::still(cx, move |window, cx| {
        let t = tokens(window, cx);
        let help = || IconButton::new("help", icons::CIRCLE_QUESTION_MARK, "Help");
        col()
            .w_full()
            .gap(px(16.0))
            .child(
                TopBar::new("palette")
                    .mark("T")
                    .trail(crumbs("Runs"))
                    .on_search(|_, _, _| {})
                    .shortcut("Ctrl K")
                    .action(help())
                    .action(Button::new("share", "Share").outline()),
            )
            .child(
                TopBar::new("field")
                    .search(SearchField::new(&search).placeholder("Search runs"))
                    .trail(crumbs("Runs"))
                    .trail_ends(TrailEnds::Ancestor)
                    .on_search(|_, _, _| {})
                    .shortcut("Ctrl K")
                    .action(help()),
            )
            .child(
                TopBar::new("center")
                    .trail(crumbs("Runs"))
                    .center(Button::new("play", "Play").outline().icon(icons::PLAY))
                    .center(IconButton::new("stop", icons::SQUARE, "Stop"))
                    .action(help()),
            )
            .child(
                div()
                    .text_role(&t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child("A palette's button, a field beside it, and controls in the middle."),
            )
    })
}

/// The places above the page give way before its own name does.
fn long_trail(_: &mut Window, cx: &mut App) -> AnyView {
    crate::still(cx, |_, _| {
        TopBar::new("long").on_search(|_, _, _| {}).trail([
            Crumb::new("Exports of the harbor and its piers").on_click(|_, _, _| {}),
            Crumb::new("Runs").on_click(|_, _, _| {}),
            Crumb::new("nightly-export, December 30, 02:00"),
        ])
    })
}

pub fn stories() -> Vec<Story> {
    let phone = |name, build| Story::new("shell", name, (390.0, 720.0), build).phone();
    vec![
        Story::new("top bar", "", (900.0, 260.0), top_bars).act("focus", |s| s.keys("tab")),
        Story::new("top bar", "phone", (390.0, 260.0), top_bars)
            .phone()
            .light_only(),
        Story::new("top bar", "long trail", (640.0, 100.0), long_trail).light_only(),
        Story::new("shell", "", (1360.0, 720.0), |_, cx| framed(Frame::default(), cx))
            .act("panel shut", |s| s.click("Hide the panel"))
            .act("collapsed", |s| s.click("Collapse the navigation"))
            .act("palette", |s| {
                s.keys("cmd-k");
                s.type_text("pier");
            })
            .act("shortcuts", |s| s.keys("shift-?")),
        Story::new("shell", "page's own", (1100.0, 560.0), |_, cx| {
            let frame = Frame {
                own_panel: true,
                head: true,
                ..Default::default()
            };
            framed(frame, cx)
        })
        .light_only(),
        Story::new("shell", "narrow", (900.0, 560.0), |_, cx| framed(Frame::default(), cx))
            .light_only()
            .act("sheet", |s| s.click("Show the panel")),
        Story::new("shell", "rail hidden", (900.0, 480.0), |_, cx| {
            let frame = Frame {
                hidden: true,
                bare: true,
                ..Default::default()
            };
            framed(frame, cx)
        })
        .light_only()
        .act("drawer", |s| s.click("Open the navigation")),
        Story::new("shell", "in a window", (1360.0, 480.0), |_, cx| {
            let frame = Frame {
                window: true,
                ..Default::default()
            };
            framed(frame, cx)
        })
        .act("collapsed", |s| s.click("Collapse the navigation"))
        .act("button", |s| {
            s.click("Collapse the navigation");
            s.hover("Expand the navigation");
            s.advance(std::time::Duration::from_secs(1));
        })
        .act("focus", |s| s.keys("tab")),
        Story::new("shell", "in a window without a top bar", (900.0, 400.0), |_, cx| {
            let frame = Frame {
                window: true,
                topless: true,
                bare: true,
                ..Default::default()
            };
            framed(frame, cx)
        })
        .light_only()
        .act("collapsed", |s| s.click("Collapse the navigation")),
        Story::new("shell", "editor", (900.0, 400.0), |_, cx| editor(false, cx))
            .light_only()
            .act("folded", |s| s.click("Hide the sidebar")),
        Story::new("shell", "editor in a window", (900.0, 400.0), |_, cx| editor(true, cx))
            .light_only()
            .act("folded", |s| s.click("Hide the sidebar")),
        phone("phone", |_, cx| framed(Frame::default(), cx))
            .act("drawer", |s| s.click("Open the navigation"))
            .act("sheet", |s| s.click("Show the panel"))
            .act("menu focus", |s| s.keys("tab")),
        phone("phone strip", |_, cx| {
            let frame = Frame {
                strip: true,
                ..Default::default()
            };
            framed(frame, cx)
        })
        .light_only()
        .act("raised", |s| s.click("History")),
    ]
}
