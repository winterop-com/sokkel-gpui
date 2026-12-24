use gpui::{AnyView, App, Window, px};
use sokkel_gpui::{Button, Menu, MenuItem, icons};

use crate::{Story, still};

fn actions(open: bool) -> fn(&mut Window, &mut App) -> AnyView {
    fn items() -> Vec<MenuItem> {
        vec![
            MenuItem::label("nightly-export"),
            MenuItem::action("Run now", |_, _, _| {})
                .icon(icons::PLAY)
                .shortcut("Ctrl R")
                .into(),
            MenuItem::action("Rename", |_, _, _| {}).icon(icons::PENCIL).into(),
            MenuItem::action("Move to larkspur", |_, _, _| {})
                .icon(icons::FOLDER_INPUT)
                .disabled(true)
                .into(),
            MenuItem::sub(
                "Copy",
                [
                    MenuItem::action("Name", |_, _, _| {}).into(),
                    MenuItem::action("Address", |_, _, _| {}).into(),
                ],
            ),
            MenuItem::Separator,
            MenuItem::action("Delete", |_, _, _| {})
                .icon(icons::TRASH_2)
                .destructive()
                .into(),
        ]
    }
    fn build(open: bool, cx: &mut App) -> AnyView {
        still(cx, move |_, _| {
            Menu::new("actions", items()).default_open(open).trigger(|menu, _, cx| {
                Button::new("more", "Actions")
                    .outline()
                    .icon_end(icons::CHEVRON_DOWN)
                    .menu(menu.is_open(cx))
                    .on_click(menu.toggles())
            })
        })
    }
    if open {
        |_, cx| build(true, cx)
    } else {
        |_, cx| build(false, cx)
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Dropdown menu", "Actions", (360.0, 320.0), actions(true))
            .act("hover", |s| s.hover("Rename"))
            .act("destructive", |s| s.hover("Delete"))
            .act("submenu", |s| s.click("Copy"))
            .act("closed", |s| s.keys("escape")),
        Story::new("Dropdown menu", "Keyboard", (360.0, 320.0), actions(false))
            .act("opened", |s| s.keys("tab enter down"))
            .light_only(),
        Story::new("Dropdown menu", "Checks", (300.0, 260.0), |_, cx| {
            still(cx, |_, _| {
                Menu::new(
                    "columns",
                    [
                        MenuItem::label("Columns"),
                        MenuItem::check("Owner", true, |_, _, _| {}),
                        MenuItem::check("Last run", false, |_, _, _| {}),
                        MenuItem::Separator,
                        MenuItem::radio("Newest first", true, |_, _, _| {}),
                        MenuItem::radio("By name", false, |_, _, _| {}),
                    ],
                )
                .default_open(true)
                .min_width(px(160.0))
                .trigger(|menu, _, cx| {
                    Button::new("view", "View")
                        .outline()
                        .menu(menu.is_open(cx))
                        .on_click(menu.toggles())
                })
            })
        }),
    ]
}
