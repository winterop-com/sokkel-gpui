//! What a control offers one of, each choice named by its label.

use gpui::{Context, Hsla, SharedString, Window, prelude::*, px};
use sokkel_gpui::{Lead, Segment, Segmented, SelectOption, Tokens, row};

use crate::app::{Hand, Visualizer};
use crate::model::{Choice, PALETTES, THEME_TOKENS};

/// The choices side by side; `pick` hears the one pressed.
pub fn segments<T: Choice>(
    label: &'static str,
    now: T,
    hand: &Hand,
    pick: impl Fn(&mut Visualizer, T, &mut Window, &mut Context<Visualizer>) + 'static,
) -> Segmented {
    let all = T::ALL.iter().map(|one| Segment::new(one.id(), one.label()));
    Segmented::new(label, label, all)
        .value(SharedString::from(now.id()))
        .on_change(hears(hand, pick))
}

/// Hears a choice by its id.
pub fn hears<T: Choice>(
    hand: &Hand,
    pick: impl Fn(&mut Visualizer, T, &mut Window, &mut Context<Visualizer>) + 'static,
) -> impl Fn(&SharedString, &mut Window, &mut gpui::App) + 'static {
    hand.hear(move |app, id: &SharedString, window, cx| {
        if let Some(one) = T::named(id) {
            pick(app, one, window, cx);
        }
    })
}

/// A palette as an option, led by its colors as a row of dots.
pub fn palette_option(id: &'static str, label: String, tokens: Option<&[&str]>, t: &Tokens) -> SelectOption {
    let colors: Vec<Hsla> = tokens
        .unwrap_or(&THEME_TOKENS)
        .iter()
        .map(|token| t.color(token))
        .collect();
    let dots = move || {
        let dots = colors
            .iter()
            .map(|color| gpui::div().flex_none().size(px(8.0)).rounded_full().bg(*color));
        row().flex_none().gap(px(4.0)).children(dots)
    };
    SelectOption {
        lead: Lead::picture(dots),
        ..SelectOption::new(id, label)
    }
}

pub fn palette_options(t: &Tokens) -> impl Iterator<Item = SelectOption> {
    PALETTES
        .iter()
        .map(|palette| palette_option(palette.id, palette.label.to_owned(), palette.tokens, t))
}
