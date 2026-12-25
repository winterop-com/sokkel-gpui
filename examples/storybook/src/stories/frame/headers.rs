use gpui::{AnyElement, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, Crumb, InlineEdit, MenuItem, PageHeader, TextExt, TextRole, ToolbarItem, col, icons, row,
    tokens,
};

use crate::{Story, still};

fn button(id: &'static str, label: &'static str) -> Button {
    Button::new(id, label).size(ControlSize::Sm).on_click(|_, _, _| {})
}

fn items() -> Vec<ToolbarItem> {
    vec![
        ToolbarItem::new("edit", "Edit", |_, _| {}).icon(icons::PENCIL),
        ToolbarItem::new("copy", "Duplicate", |_, _| {}).icon(icons::COPY),
        ToolbarItem::new("pause", "Pause", |_, _| {})
            .icon(icons::PAUSE)
            .reason(Some("It has not run yet".into())),
        ToolbarItem::new("delete", "Delete", |_, _| {})
            .icon(icons::TRASH_2)
            .destructive(),
    ]
}

fn run() -> ToolbarItem {
    ToolbarItem::new("run", "Run nightly-export", |_, _| {})
        .face("Run")
        .icon(icons::PLAY)
        .ways([
            MenuItem::action("Run without cache", |_, _, _| {}).into(),
            MenuItem::action("Run a single step", |_, _, _| {}).into(),
        ])
}

fn trail() -> [Crumb; 2] {
    [
        Crumb::new("Jobs").on_click(|_, _, _| {}),
        Crumb::new("harbor").code().on_click(|_, _, _| {}),
    ]
}

fn folding(width: f32) -> impl IntoElement {
    div().w(px(width)).child(
        PageHeader::new(("fold", width as usize), "nightly-export")
            .description("Writes yesterday's readings to the archive.")
            .items(items())
            .primary(run()),
    )
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Page header", "Plain", (760.0, 420.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                let tile = div()
                    .size(px(48.0))
                    .rounded(t.radius("surface"))
                    .bg(t.color("primary"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(t.color("primary-foreground"))
                    .text_role(&t, TextRole::DetailTitle)
                    .child("H")
                    .into_any_element();
                col()
                    .w_full()
                    .gap(px(32.0))
                    .child(
                        PageHeader::new("jobs", "Jobs")
                            .count("28 of 214")
                            .action(button("import", "Import").outline())
                            .action(button("new", "New").icon(icons::PLUS)),
                    )
                    .child(
                        PageHeader::new("harbor", "Harbor stations")
                            .code("harbor-stations")
                            .description("Every station that reports a water level, and when it last did.")
                            .meta("ada, December 3")
                            .meta("12 stations")
                            .aside(tile)
                            .on_back(|_, _, _| {})
                            .trail(trail())
                            .action(button("edit", "Edit").outline()),
                    )
                    .child(PageHeader::of_code("run", "run-2026-12-03-0214").on_back(|_, _, _| {}))
            })
        })
        .act("crumb", |s| s.hover("Jobs"))
        .act("focus", |s| s.keys("tab tab")),
        Story::new("Page header", "Edited", (820.0, 160.0), |_, cx| {
            still(cx, |_, _| {
                let title = InlineEdit::text("name", "Name", "Harbor stations").title();
                let about = InlineEdit::text("about", "Description", "Every station that reports a water level.");
                PageHeader::new("edited", "Harbor stations")
                    .title_element(title.on_save(|_, _, _| {}))
                    .description_element(about.on_save(|_, _, _| {}))
                    .meta("12 stations")
                    .on_back(|_, _, _| {})
                    .action(button("new", "New").icon(icons::PLUS))
            })
        }),
        Story::new("Page header", "Items", (820.0, 520.0), |_, cx| {
            still(cx, |_, _| -> AnyElement {
                col()
                    .gap(px(28.0))
                    .children([770.0, 520.0, 360.0, 260.0].map(folding))
                    .into_any_element()
            })
        })
        .act("more", |s| s.click("More"))
        .act("ways", |s| s.click("More ways")),
        Story::new("Page header", "Phone", (390.0, 420.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(28.0))
                    .child(
                        PageHeader::new("jobs", "Jobs")
                            .count("28")
                            .action(button("new", "New").icon(icons::PLUS)),
                    )
                    .child(
                        PageHeader::new("long", "Readings from the harbor stations of the north")
                            .description("A long title wraps, and its actions stand under it.")
                            .action(button("a", "Import").outline())
                            .action(button("b", "Export").outline())
                            .action(button("c", "New")),
                    )
                    .child(
                        row()
                            .w_full()
                            .child(PageHeader::new("fold", "nightly-export").items(items()).primary(run())),
                    )
            })
        })
        .phone()
        .light_only(),
    ]
}
