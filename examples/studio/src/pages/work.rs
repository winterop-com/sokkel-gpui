//! The open files and tables as tabs over the one shown: a pipeline, a schema or a query in its
//! editor, or a table's rows.

use gpui::{Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, ControlSize, DocumentTab, DocumentTabs, IconButton, Menu, MenuItem, PaletteCommand, PaletteGroup,
    ShellCommands, col, icons,
};

use super::{pipeline, query, schema, table};
use crate::app::{Hand, Studio};
use crate::desk::Bench;
use crate::palette::NOTHING_TO_SAVE;
use crate::shell::{gone, kind_icon, new_file};

/// The tabs but those `kept` says.
fn others(app: &Studio, kept: impl Fn(&String) -> bool) -> Vec<String> {
    let tabs = app.backend.prefs.tabs.iter();
    tabs.filter(|tab| !kept(tab)).cloned().collect()
}

fn close_others(app: &mut Studio, window: &mut Window, cx: &mut Context<Studio>) {
    let shown = app.tab();
    let others = others(app, |tab| Some(tab) == shown.as_ref());
    app.close(&others, window, cx);
}

/// What can be done with every tab.
fn tabs_menu(app: &Studio, dirty: &[String], hand: &Hand) -> Menu {
    let tabs = &app.backend.prefs.tabs;
    let close = |label: &'static str, none: bool, act: fn(&mut Studio, &mut Window, &mut Context<Studio>)| {
        MenuItem::action(label, hand.press(act))
            .icon(icons::X)
            .disabled(none)
            .into()
    };
    let save = MenuItem::action("Save all", hand.press(|app, _, cx| app.save_all(cx)));
    let items = vec![
        MenuItem::label("Tabs"),
        save.icon(icons::SAVE).disabled(dirty.is_empty()).into(),
        MenuItem::Separator,
        close("Close the others", tabs.len() < 2, close_others),
        close(
            "Close the saved ones",
            tabs.iter().all(|tab| dirty.contains(tab)),
            |app, _, cx| {
                let dirty = app.dirty(cx);
                app.close_now(&others(app, |tab| dirty.contains(tab)));
            },
        ),
        close("Close all", tabs.is_empty(), |app, window, cx| {
            app.close(&others(app, |_| false), window, cx);
        }),
    ];
    Menu::new("tabs-menu", items)
        .align(Align::End)
        .min_width(px(224.0))
        .trigger(|menu, _, cx| {
            IconButton::new("tabs-menu", icons::ELLIPSIS, "Tabs")
                .size(ControlSize::Xs)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

fn tabs(app: &Studio, dirty: &[String], hand: &Hand) -> DocumentTabs {
    let open = app.backend.prefs.tabs.iter().filter_map(|id| {
        if let Some(name) = id.strip_prefix("table:") {
            let tab = DocumentTab::new(id.clone(), name.to_owned())
                .icon(icons::SHEET)
                .title(format!("The {name} table"));
            return app.has_tab(id).then_some(tab);
        }
        let file = app.backend.file(id)?;
        let tab = DocumentTab::new(id.clone(), file.name.clone())
            .icon(kind_icon(file.kind))
            .dirty(dirty.contains(id))
            .title(format!("{} / {}", file.project.name(), file.name));
        Some(tab)
    });
    let shown = app.tab().filter(|tab| app.has_tab(tab));
    DocumentTabs::new("open-files", open.collect::<Vec<_>>())
        .active(shown.map(SharedString::from))
        .on_active_change(hand.hear(|app, id: &SharedString, _, _| app.open(id)))
        .on_remove(hand.hear(|app, id: &SharedString, window, cx| app.close(&[id.to_string()], window, cx)))
        .end(new_file("new-tab", ControlSize::Xs, hand))
        .end(tabs_menu(app, dirty, hand))
}

fn commands(app: &Studio, dirty: &[String], hand: &Hand) -> PaletteGroup {
    let save = app.file().map(|file| {
        let id = file.id.clone();
        let save = hand.act(move |app, _, cx| app.save(&id, cx));
        let command = PaletteCommand::new("tab-save", format!("Save {}", file.name), save).icon(icons::SAVE);
        if dirty.contains(&file.id) {
            command
        } else {
            command.reason(Some(NOTHING_TO_SAVE.into()))
        }
    });
    let all =
        PaletteCommand::new("tab-save-all", "Save all", hand.act(|app, _, cx| app.save_all(cx))).icon(icons::SAVE);
    let all = if dirty.is_empty() {
        all.reason(Some(NOTHING_TO_SAVE.into()))
    } else {
        all
    };
    let close = hand.act(|app, window, cx| {
        let shown: Vec<String> = app.tab().into_iter().collect();
        app.close(&shown, window, cx);
    });
    let close = PaletteCommand::new("tab-close", "Close the tab", close).icon(icons::X);
    let rest = PaletteCommand::new("tab-close-others", "Close the other tabs", hand.act(close_others)).icon(icons::X);
    let rest = if app.backend.prefs.tabs.len() < 2 {
        rest.reason(Some("No other tab is open.".into()))
    } else {
        rest
    };
    PaletteGroup::new("Tabs", save.into_iter().chain([all, close, rest]).collect::<Vec<_>>())
}

pub fn draw(app: &mut Studio, hand: &Hand, window: &mut Window, cx: &mut Context<Studio>) -> impl IntoElement + use<> {
    let dirty = app.dirty(cx);
    let head = tabs(app, &dirty, hand);
    let commands = commands(app, &dirty, hand);
    let file = app.file().cloned();
    let content = match (file, app.desk.as_ref().map(|desk| &desk.bench)) {
        (Some(file), Some(Bench::Pipeline(_))) => {
            pipeline::draw(app, &file, hand, window, cx).map(IntoElement::into_any_element)
        }
        (Some(file), Some(Bench::Schema(_))) => schema::draw(app, &file, hand, cx).map(IntoElement::into_any_element),
        (Some(file), Some(Bench::Query(bench))) => {
            query::draw(app, bench, &file, hand, cx).map(IntoElement::into_any_element)
        }
        _ => {
            let tab = app.tab().unwrap_or_default();
            let tables = app.tables();
            let shown = tab.strip_prefix("table:");
            let shown = shown.and_then(|name| tables.iter().find(|table| table.name == name));
            shown.map(|shown| table::draw(app, shown, cx).into_any_element())
        }
    };
    let content =
        content.unwrap_or_else(|| gone("The file was deleted, or the address is wrong.", hand).into_any_element());
    col()
        .size_full()
        .min_h_0()
        .child(ShellCommands(vec![commands]))
        .child(head)
        .child(div().flex_1().min_h_0().child(content))
}
