//! The pages, one of them drawn at a time, and what more than one of them draws.

pub mod chat;
mod chat_settings;
pub mod compare;
pub mod discover;
mod disk;
mod downloads;
mod library;
mod model;
mod pull;
mod runner;

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Badge, BadgeVariant, Button, Chip, ControlSize, Select, SelectOption, TextExt, TextRole, row, tokens,
};

use crate::app::{Hand, Models};
use crate::data::format::round_percent;
use crate::data::model::{FORMATS, Format, LoadState, Loaded, Model};

pub use chat_settings::panel as chat_panel;

/// The page an address names, and what of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Library,
    Model(String),
    Disk,
    Discover,
    Downloads,
    Chat(Option<String>),
    Compare(Option<String>),
    Runner,
    Nowhere,
}

impl Page {
    pub fn of(path: &[String]) -> Self {
        let rest = path.get(1..).unwrap_or_default().join("/");
        let rest = (!rest.is_empty()).then_some(rest);
        match (path.first().map_or("", String::as_str), rest) {
            ("library", Some(id)) => Self::Model(id),
            ("" | "library", None) => Self::Library,
            ("disk", _) => Self::Disk,
            ("discover", _) => Self::Discover,
            ("downloads", _) => Self::Downloads,
            ("chat", id) => Self::Chat(id),
            ("compare", id) => Self::Compare(id),
            ("runner", _) => Self::Runner,
            _ => Self::Nowhere,
        }
    }

    /// The place in the rail it belongs to, and that place's name.
    pub fn place(&self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::Library | Self::Model(_) => ("library", "Models"),
            Self::Disk => ("disk", "Disk usage"),
            Self::Discover => ("discover", "Discover"),
            Self::Downloads => ("downloads", "Downloads"),
            Self::Chat(_) => ("chat", "Chat"),
            Self::Compare(_) => ("compare", "Compare"),
            Self::Runner => ("runner", "Runner"),
            Self::Nowhere => return None,
        })
    }

    /// Its parts share the window's height rather than the page growing with them.
    pub fn fills(&self) -> bool {
        matches!(self, Self::Library | Self::Discover | Self::Downloads)
    }
}

/// The parts of the page, one under another; none for an address that leads nowhere.
pub fn draw(
    app: &mut Models,
    page: &Page,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Models>,
) -> Option<Vec<AnyElement>> {
    Some(match page {
        Page::Library => library::draw(app, hand, cx),
        Page::Model(id) => model::draw(app, id, hand, window, cx),
        Page::Disk => disk::draw(app, hand, window, cx),
        Page::Discover => discover::draw(app, hand, window, cx),
        Page::Downloads => downloads::draw(app, hand, window, cx),
        Page::Chat(id) => vec![chat::draw(app, id.as_deref(), hand, window, cx)],
        Page::Compare(id) => compare::draw(app, id.as_deref(), hand, window, cx),
        Page::Runner => runner::draw(app, hand, window, cx),
        Page::Nowhere => return None,
    })
}

/// A text in the code face, cut on its line.
fn code(text: impl Into<SharedString>, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    div().min_w_0().truncate().font_family(t.mono(400.0)).child(text.into())
}

/// What the runner holds of a model, as a chip.
fn memory_chip(held: Option<&Loaded>, window: &Window, cx: &App) -> AnyElement {
    match held {
        None => {
            let t = tokens(window, cx);
            div()
                .text_color(t.color("muted-foreground"))
                .child("-")
                .into_any_element()
        }
        Some(held) => state_chip(held, "in memory", cx).into_any_element(),
    }
}

/// How far a model is into memory, `ready` said once it is there.
fn state_chip(held: &Loaded, ready: &'static str, cx: &App) -> Chip {
    match held.state {
        LoadState::Ready => Chip::status("held", "ready", cx).label(ready),
        LoadState::Loading => {
            Chip::status("held", "loading", cx).label(format!("loading {}%", round_percent(held.progress)))
        }
    }
}

/// A model's format as a quiet chip in the code face.
fn format_badge(format: Format) -> Badge {
    Badge::new("format", format.key())
        .variant(BadgeVariant::Secondary)
        .mono()
}

/// The library's models to choose from, grouped by format.
pub fn model_select(
    id: &'static str,
    label: impl Into<SharedString>,
    value: &str,
    models: &[Model],
    change: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
) -> Select {
    let options = FORMATS.into_iter().flat_map(|format| {
        models
            .iter()
            .filter(move |model| model.format == format)
            .map(move |model| {
                let (name, quant) = (model.name.clone(), model.quant.clone());
                SelectOption::new(model.id.clone(), format!("{name} {quant}"))
                    .group(format.key())
                    .row(move || OptionWords {
                        name: name.clone(),
                        quant: quant.clone(),
                    })
            })
    });
    Select::new(id, label, options.collect::<Vec<_>>())
        .value(Some(value.to_owned().into()))
        .size(ControlSize::Sm)
        .on_change(change)
}

#[derive(IntoElement)]
struct OptionWords {
    name: String,
    quant: String,
}

impl RenderOnce for OptionWords {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        row().min_w_0().gap(px(8.0)).child(code(self.name, window, cx)).child(
            div()
                .flex_none()
                .text_color(t.color("muted-foreground"))
                .child(self.quant),
        )
    }
}

/// A small button of a page's head or a section's.
fn small(id: &'static str, label: impl Into<SharedString>) -> Button {
    Button::new(id, label).size(ControlSize::Sm)
}

/// The words under a part, small and quiet.
fn help(words: impl IntoElement, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    div()
        .text_role(&t, TextRole::Help)
        .text_color(t.color("muted-foreground"))
        .child(words)
}
