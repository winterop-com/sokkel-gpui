//! A button that shows or hides one layer (sokkel-design `parts/map-layer-toggle`).

use std::rc::Rc;

use gpui::{App, SharedString, Window};
use sokkel_gpui::Icon;

use crate::control::Heard;
use crate::{Drawn, MapButton, MapCorner, MapFrame, MapPart};

/// A button that shows as pressed while its layer shows. The app draws the layer from the state
/// that it gets here.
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
    /// A toggle with the name of the layer, `label`, and its icon.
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

    /// Whether the layer shows, when the app controls it.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    /// Whether the layer shows at the start, when the button controls it.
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
