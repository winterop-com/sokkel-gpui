//! The buttons of the map. They are small squares with the background of the card, and they are lit
//! while their function is on.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, Div, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Icon, Paint, PaintExt, Side, TextExt, TextRole, Tokens, Tooltip, focus, focus_outline, probe, ring, tokens,
};

use crate::MapCorner;

/// What the app hears of a change on the map.
pub(crate) type Heard<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// Where a button stands in a group of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Joined {
    #[default]
    Alone,
    First,
    Middle,
    Last,
}

/// One button of the map. A tooltip shows its name, and opens away from the corner of the button.
#[derive(IntoElement)]
pub struct MapButton {
    id: ElementId,
    label: SharedString,
    icon: AnyElement,
    pressed: Option<bool>,
    open: Option<bool>,
    corner: MapCorner,
    joined: Joined,
    worded: bool,
    click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl MapButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, icon: Icon) -> Self {
        Self::drawn(id, label, icon.size(px(16.0)))
    }

    /// With a drawing of its own in the icon's place.
    pub(crate) fn drawn(id: impl Into<ElementId>, label: impl Into<SharedString>, icon: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: icon.into_any_element(),
            pressed: None,
            open: None,
            corner: MapCorner::TopRight,
            joined: Joined::Alone,
            worded: false,
            click: None,
        }
    }

    /// Makes a button that is on or off.
    pub fn pressed(mut self, on: bool) -> Self {
        self.pressed = Some(on);
        self
    }

    /// The corner of the map for the button.
    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Its label stands beside its icon, in place of a tooltip.
    pub(crate) fn worded(mut self) -> Self {
        self.worded = true;
        self
    }

    /// It opens a menu, which is open or not.
    pub(crate) fn menu(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub(crate) fn joined(mut self, joined: Joined) -> Self {
        self.joined = joined;
        self
    }

    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(click));
        self
    }
}

/// A chip or a card in a corner of the map: it stands over the map, and keeps the pointer from it.
pub(crate) fn plate(look: Paint, radius: Pixels, t: &Tokens) -> Div {
    div()
        .relative()
        .max_w_full()
        .rounded(radius)
        .paint(look)
        .elevation(t, "surface")
        .occlude()
        .when_some(look.ring, |plate, (color, width)| {
            plate.child(
                div()
                    .absolute()
                    .inset(-width)
                    .rounded(radius + width)
                    .border(width)
                    .border_color(color),
            )
        })
}

/// The side a tooltip opens to from a corner.
pub(crate) fn away(corner: MapCorner) -> Side {
    if corner.left() { Side::Right } else { Side::Left }
}

impl RenderOnce for MapButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let focus = focus(self.id.clone(), window, cx);
        let on = self.pressed == Some(true);
        let rest = t.paint(if on {
            "map-layer-toggle.base.on.button"
        } else {
            "map-layer-toggle.base.rest.button"
        });
        let mut hover = if on {
            rest
        } else {
            t.paint("map-layer-toggle.base.hover.button")
        };
        // the hover paint is a tint: laid on the card, or the map would show through
        hover.ground = hover.ground.map(|tint| t.color("card").blend(tint));
        let side = t.target(t.density("control-sm"));
        let radius = t.radius("control").min(px(12.0));
        let square = px(0.0);
        let shadow = self.joined == Joined::Alone;
        let button = div()
            .id(self.id.clone())
            .role(Role::Button)
            .aria_label(self.label.clone())
            .when_some(self.pressed, |b, on| b.aria_toggled(on.into()))
            .when_some(self.open, |b, open| b.aria_expanded(open))
            .relative()
            .map(|b| match self.worded {
                true => b
                    .h(side)
                    .max_w_full()
                    .px(px(10.0))
                    .gap(px(6.0))
                    .text_role(&t, TextRole::Action),
                false => b.square(side),
            })
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .rounded(radius)
            .map(|b| match self.joined {
                Joined::Alone => b,
                Joined::First => b.rounded_b(square).border_b(px(0.0)),
                Joined::Middle => b.rounded(square).border_b(px(0.0)),
                Joined::Last => b.rounded_t(square),
            })
            .paint(rest)
            .when(shadow, |b| b.elevation(&t, "surface"))
            .occlude()
            .cursor_pointer()
            .hover(|b| b.paint(hover))
            .active(|b| b.top(px(1.0)))
            .track_focus(&focus.handle.clone().tab_stop(true))
            .when_some(self.click, |b, click| {
                b.on_click(move |event, window, cx| click(event, window, cx))
            })
            .when(focus.visible, |b| b.child(ring(focus_outline(&t), radius, px(1.0))))
            .child(probe(self.label.clone()))
            .child(self.icon);
        if self.worded {
            let words = div().min_w_0().truncate().child(self.label);
            return button.child(words).into_any_element();
        }
        Tooltip::new(self.label)
            .side(away(self.corner))
            .on(self.id, focus.visible, button, window, cx)
            .into_any_element()
    }
}
