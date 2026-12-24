//! A button that shows or hides one layer (sokkel-design `parts/map-layer-toggle`).

use std::rc::Rc;

use gpui::{App, SharedString, Window};
use sokkel_gpui::Icon;

use crate::control::Heard;
use crate::{Drawn, MapButton, MapCorner, MapFrame, MapPart};

/// Pressed while its layer is shown. The app draws the layer by what it hears here.
#[derive(Clone)]
pub struct MapLayerToggle {
    label: SharedString,
    icon: Icon,
    corner: MapCorner,
    visible: Option<bool>,
    default_visible: bool,
    change: Option<Heard<bool>>,
}

impl MapLayerToggle {
    /// `label` is what the layer is called.
    pub fn new(label: impl Into<SharedString>, icon: Icon) -> Self {
        Self {
            label: label.into(),
            icon,
            corner: MapCorner::TopRight,
            visible: None,
            default_visible: true,
            change: None,
        }
    }

    /// Whether the layer is shown, held by the app.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    /// Whether the layer is shown at first, when the button holds it.
    pub fn default_visible(mut self, visible: bool) -> Self {
        self.default_visible = visible;
        self
    }

    pub fn on_visible_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }
}

impl MapPart for MapLayerToggle {
    fn draw(self: Box<Self>, _: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let held = window.use_keyed_state("shown", cx, |_, _| self.default_visible);
        let shown = self.visible.unwrap_or(*held.read(cx));
        let change = self.change;
        let id = SharedString::from(format!("toggle-{}", self.label));
        let button = MapButton::new(id, self.label, self.icon)
            .pressed(shown)
            .corner(self.corner)
            .on_click(move |_, window, cx| {
                held.update(cx, |held, cx| {
                    *held = !shown;
                    cx.notify();
                });
                if let Some(change) = &change {
                    change(&!shown, window, cx);
                }
            });
        Drawn::new().corner(self.corner, button)
    }
}
