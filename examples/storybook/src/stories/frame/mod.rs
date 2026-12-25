use crate::Story;
pub(super) use shells::window_buttons;

mod headers;
mod kiosks;
mod notices;
mod palettes;
mod panels;
mod rails;
mod screens;
mod servers;
mod shells;
mod toasts;

pub fn stories() -> Vec<Story> {
    [
        notices::stories(),
        headers::stories(),
        kiosks::stories(),
        palettes::stories(),
        panels::stories(),
        rails::stories(),
        screens::stories(),
        servers::stories(),
        shells::stories(),
        toasts::stories(),
    ]
    .concat()
}
