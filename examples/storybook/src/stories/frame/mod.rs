use crate::Story;
pub(super) use rails::{account, places};
pub(super) use shells::window_buttons;

mod app_bars;
mod headers;
mod kiosks;
mod notices;
mod palettes;
mod panels;
mod rails;
mod screens;
mod servers;
mod settings_pages;
mod shells;
mod steps;
mod toasts;

pub fn stories() -> Vec<Story> {
    [
        notices::stories(),
        headers::stories(),
        app_bars::stories(),
        kiosks::stories(),
        palettes::stories(),
        panels::stories(),
        rails::stories(),
        screens::stories(),
        servers::stories(),
        settings_pages::stories(),
        shells::stories(),
        steps::stories(),
        toasts::stories(),
    ]
    .concat()
}
