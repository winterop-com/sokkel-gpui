//! A short instruction or state on top of a map (sokkel-design `parts/map-note`).

use gpui::{App, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Icon, TextExt, TextRole, spoken};

use crate::control::plate;
use crate::{Drawn, MapCorner, MapFrame, MapPart};

/// A short instruction or the state of the map, in a corner. A screen reader speaks it when it
/// changes.
#[derive(Clone, Debug)]
pub struct MapNote {
    text: SharedString,
    icon: Option<Icon>,
    corner: MapCorner,
}

impl MapNote {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            corner: MapCorner::TopLeft,
        }
    }

    /// An icon before the words.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }
}

impl MapPart for MapNote {
    fn draw(self: Box<Self>, frame: &mut MapFrame, _: &mut Window, _: &mut App) -> Drawn {
        let t = &frame.t;
        let ink = t.paint("map-note.base.rest.icon").ink;
        let note = plate(t.paint("map-note.base.rest.note"), t.radius("control"), t)
            .id("note")
            .role(Role::Status)
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(4.0))
            .text_role(t, TextRole::Xs)
            .when_some(self.icon, |note, icon| {
                let icon = icon.size(px(14.0));
                note.child(match ink {
                    Some(ink) => icon.ink(ink),
                    None => icon,
                })
            })
            .child(
                div()
                    .min_w_0()
                    .child(spoken("said", self.text.clone()).around(self.text)),
            );
        Drawn::new().corner(self.corner, note)
    }
}
