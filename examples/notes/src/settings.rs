//! The reader's settings, in a dialog over the page they were opened from.

use gpui::{App, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, CodeEditor, CodeLanguage, ControlSize, Segment, Segmented, Select, SelectOption, Setting, SettingLayout,
    SettingsGroup, SettingsSection, Switch, icons,
};
use tidevann_shared::{Demo as _, appearance_section, settings_dialog};

use crate::app::{Hand, Notes};
use crate::model::{FontSize, Order, Prefs, View};
use tidevann_shared::order::locale_compare;

/// One of a few, side by side: each value and its label, and what it sets.
fn choose<T: Copy + PartialEq + 'static, const N: usize>(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    options: [(T, &'static str); N],
    now: T,
    put: fn(&mut Prefs, T),
    hand: &Hand,
) -> Setting {
    let chosen = options.iter().find(|(value, _)| *value == now).map(|(_, label)| *label);
    let control = Segmented::new(id, title, options.map(|(_, label)| Segment::new(label, label)))
        .value(chosen.map(SharedString::from))
        .on_change(hand.hear(move |app, to: &SharedString, _, cx| {
            if let Some((value, _)) = options.iter().find(|(_, label)| to == label) {
                app.set_prefs(cx, |prefs| put(prefs, *value));
            }
        }));
    Setting::new(title, control).description(description)
}

fn toggle(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    on: bool,
    put: fn(&mut Prefs, bool),
    hand: &Hand,
) -> Setting {
    let switch = Switch::new(id, title)
        .checked(on)
        .on_change(hand.hear(move |app, on: &bool, _, cx| app.set_prefs(cx, |prefs| put(prefs, *on))));
    Setting::new(title, switch).description(description)
}

/// A setting that is a button: what it does, and whether there is anything to do it to.
fn press(
    title: &'static str,
    description: String,
    verb: &'static str,
    none: bool,
    act: impl Fn(&mut Notes, &mut Window, &mut Context<Notes>) + 'static,
    hand: &Hand,
) -> Setting {
    let button = Button::new(title, verb)
        .size(ControlSize::Sm)
        .outline()
        .disabled(none)
        .on_click(hand.press(act));
    Setting::new(title, button).description(description)
}

fn editor(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let settings = [
        choose(
            "font-size",
            "Text size",
            "The editor's text, from the size of help text to a step over the body.",
            [
                (FontSize::Sm, "Small"),
                (FontSize::Md, "Medium"),
                (FontSize::Lg, "Large"),
            ],
            prefs.font_size,
            |prefs, size| prefs.font_size = size,
            hand,
        )
        .keywords(["font", "zoom"]),
        toggle(
            "wrap",
            "Wrap long lines",
            "Long lines fold at the edge rather than scroll sideways.",
            prefs.wrap,
            |prefs, on| prefs.wrap = on,
            hand,
        ),
        toggle(
            "line-numbers",
            "Line numbers",
            "A number before each line of the editor.",
            prefs.line_numbers,
            |prefs, on| prefs.line_numbers = on,
            hand,
        ),
        toggle(
            "properties",
            "Show properties",
            "The properties at the top of a note, between its two --- lines, shown above its page.",
            prefs.properties,
            |prefs, on| prefs.properties = on,
            hand,
        )
        .keywords(["frontmatter", "yaml", "metadata"]),
        choose(
            "default-view",
            "Open notes in",
            "What a note shows when it is opened: the editor, both side by side, or the page to read.",
            View::ALL,
            prefs.default_view,
            |prefs, view| prefs.default_view = view,
            hand,
        )
        .keywords(["preview", "reading", "split"]),
    ];
    SettingsSection::new("editor", "Editor", settings).icon(icons::PEN_LINE)
}

fn daily(app: &mut Notes, hand: &Hand, window: &mut Window, cx: &mut Context<Notes>) -> SettingsSection {
    let vault = app.vault().clone();
    let mut folders: Vec<(String, String)> = vault
        .folders
        .iter()
        .map(|folder| (folder.id.clone(), vault.path(Some(&folder.id))))
        .collect();
    folders.sort_by(|(_, a), (_, b)| locale_compare(a, b, false));
    // the empty value is the vault's top, which has no id
    let options = [SelectOption::new("", "Top of the vault")]
        .into_iter()
        .chain(folders.into_iter().map(|(id, path)| SelectOption::new(id, path)));
    let folder = Select::new("daily-folder", "Folder for daily notes", options)
        .value(Some(SharedString::from(
            app.backend.prefs.daily_folder.clone().unwrap_or_default(),
        )))
        .on_change(hand.hear(|app, to: &SharedString, _, cx| {
            let folder = Some(to.to_string()).filter(|to| !to.is_empty());
            app.set_prefs(cx, |prefs| prefs.daily_folder = folder);
        }));
    let template = CodeEditor::new(&app.template(window, cx), "Daily note template")
        .language(CodeLanguage::Markdown)
        .wrap(true)
        .line_numbers(false);
    let settings = [
        Setting::new("Folder", folder).description("Where a new day's note goes."),
        Setting::new("Template", div().w_full().h(px(192.0)).child(template))
            .description("What a new day's note starts with. {{date}} becomes the day, {{long}} the day written out.")
            .layout(SettingLayout::Below),
    ];
    SettingsSection::new("daily", "Daily notes", settings).icon(icons::CALENDAR_DAYS)
}

fn vault(app: &Notes, hand: &Hand) -> SettingsSection {
    let prefs = &app.backend.prefs;
    let (tabs, recent, notes) = (prefs.tabs.len(), prefs.recent.len(), app.vault().notes.len());
    let settings = [
        choose(
            "order",
            "Order",
            "How each folder lists its notes and folders: by name, or in the order you drag them into.",
            [(Order::Name, "Name"), (Order::Manual, "Manual")],
            prefs.order,
            |prefs, order| prefs.order = order,
            hand,
        )
        .keywords(["sort", "drag", "manual"]),
        press(
            "Close every tab",
            format!("{tabs} notes are open as tabs."),
            "Close all",
            tabs == 0,
            |app, _, cx| app.close_every_tab(cx),
            hand,
        ),
        press(
            "Forget the recent notes",
            format!("{recent} notes are listed as recent."),
            "Forget",
            recent == 0,
            |app, _, cx| app.set_prefs(cx, |prefs| prefs.recent.clear()),
            hand,
        ),
        press(
            "Reset the demo data",
            format!("Puts back the vault as it started, {notes} notes now."),
            "Reset",
            false,
            |app, _, _| app.frame_mut().resetting = true,
            hand,
        )
        .keywords(["seed", "start over"]),
    ];
    SettingsSection::new("vault", "Vault", settings).icon(icons::DATABASE)
}

pub fn draw(
    app: &mut Notes,
    section: SharedString,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Notes>,
) -> impl IntoElement + use<> {
    let writing = [editor(&app.backend.prefs, hand), daily(app, hand, window, cx)];
    let own = [appearance_section::<Notes>(cx as &App), vault(app, hand)];
    let groups = [
        SettingsGroup::new(Some("Notes".into()), writing),
        SettingsGroup::new(Some("App".into()), own),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
