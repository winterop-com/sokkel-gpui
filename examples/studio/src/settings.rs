//! The reader's settings, in a dialog over the page they were opened from.

use gpui::{App, Context, IntoElement, SharedString, Window};
use sokkel_gpui::{Button, ControlSize, Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{Demo as _, appearance_section, settings_dialog};

use crate::app::{Hand, Studio};
use crate::model::{Prefs, TextSize, counted};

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

fn editor(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    const SIZES: [(TextSize, &str); 3] = [
        (TextSize::Sm, "Small"),
        (TextSize::Md, "Medium"),
        (TextSize::Lg, "Large"),
    ];
    let chosen = SIZES.iter().find(|(size, _)| *size == prefs.size);
    let size = Segmented::new("size", "Text size", SIZES.map(|(_, label)| Segment::from(label)))
        .value(chosen.map(|(_, label)| SharedString::from(*label)))
        .on_change(hand.hear(|app, to: &SharedString, _, cx| {
            if let Some((size, _)) = SIZES.iter().find(|(_, label)| to == label) {
                app.set_prefs(cx, |prefs| prefs.size = *size);
            }
        }));
    let settings = [
        Setting::new("Text size", size)
            .description("The editor's text, from the size of help text to a step over the body.")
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
            "A number before each line, in the editors and the logs.",
            prefs.line_numbers,
            |prefs, on| prefs.line_numbers = on,
            hand,
        )
        .keywords(["gutter"]),
        toggle(
            "folding",
            "Folding",
            "Arrows in the gutter fold a block of YAML or JSON away.",
            prefs.folding,
            |prefs, on| prefs.folding = on,
            hand,
        )
        .keywords(["collapse"]),
        toggle(
            "indent-guides",
            "Indent guides",
            "A faint rule at each step of indent.",
            prefs.indent_guides,
            |prefs, on| prefs.indent_guides = on,
            hand,
        ),
        toggle(
            "bracket-colors",
            "Bracket colors",
            "Brackets colored by depth, so a pair reads at a glance.",
            prefs.bracket_colors,
            |prefs, on| prefs.bracket_colors = on,
            hand,
        ),
        toggle(
            "line-wash",
            "Keep the line shaded",
            "The caret's line stays shaded while you work elsewhere, so you find your place again.",
            prefs.line_wash,
            |prefs, on| prefs.line_wash = on,
            hand,
        )
        .keywords(["highlight", "current line", "cursor"]),
    ];
    SettingsSection::new("editor", "Editor", settings).icon(icons::SQUARE_CODE)
}

fn workspace(app: &Studio, hand: &Hand, cx: &App) -> SettingsSection {
    let press =
        |id: &'static str, verb: &'static str, none: bool, act: fn(&mut Studio, &mut Window, &mut Context<Studio>)| {
            Button::new(id, verb)
                .size(ControlSize::Sm)
                .outline()
                .disabled(none)
                .on_click(hand.press(act))
        };
    let tabs = app.backend.prefs.tabs.len();
    let asks = if app.dirty(cx).is_empty() {
        ""
    } else {
        "; those with changes not saved ask first"
    };
    let close = press("close-all", "Close all", tabs == 0, |app, window, cx| {
        let tabs = app.backend.prefs.tabs.clone();
        app.close(&tabs, window, cx);
    });
    let reset = press("reset-all", "Reset", false, |app, _, _| {
        app.frame_mut().resetting = true
    });
    let (files, runs) = (app.backend.files.len(), app.backend.runs.len());
    let puts_back = format!(
        "Puts back the workspace as it started ({} and {} now).",
        counted(files as f64, "file", None),
        counted(runs as f64, "run", None)
    );
    let settings = [
        Setting::new("Close every tab", close)
            .description(format!("{} open{asks}.", counted(tabs as f64, "tab", None))),
        Setting::new("Reset the demo data", reset)
            .description(puts_back)
            .keywords(["seed", "start over"]),
    ];
    SettingsSection::new("workspace", "Workspace", settings).icon(icons::DATABASE)
}

pub fn draw(app: &Studio, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let groups = [
        SettingsGroup::new(Some("Studio".into()), [editor(&app.backend.prefs, hand)]),
        SettingsGroup::new(
            Some("App".into()),
            [appearance_section::<Studio>(cx), workspace(app, hand, cx)],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
