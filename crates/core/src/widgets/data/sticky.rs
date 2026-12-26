//! A head that stays at the top of a scroll area while its section scrolls below it.

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Position, Style, Window, point, px, relative,
};

/// Puts `head` at the top of its parent section, which must be `relative()`. The head stays at the top of the visible
/// area until the end of the section moves it out. Put it after the content that scrolls below it.
pub fn sticky(head: impl IntoElement) -> Sticky {
    Sticky(head.into_any_element())
}

/// The element that [`sticky`] returns.
pub struct Sticky(AnyElement);

impl Element for Sticky {
    type RequestLayoutState = LayoutId;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        let head = self.0.request_layout(window, cx);
        let mut style = Style {
            position: Position::Absolute,
            flex_direction: gpui::FlexDirection::Column,
            display: gpui::Display::Flex,
            ..Default::default()
        };
        style.inset.top = px(0.0).into();
        style.inset.left = px(0.0).into();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [head], cx), head)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        section: Bounds<Pixels>,
        head: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let height = window.layout_bounds(*head).size.height;
        let view = window.content_mask().bounds.top();
        let down = held(view - section.top(), section.size.height - height);
        window.with_element_offset(point(px(0.0), down), |window| self.0.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(window, cx);
    }
}

/// How far down its section a head stands, when the view has scrolled `past` its top and the
/// section leaves it `room`.
fn held(past: Pixels, room: Pixels) -> Pixels {
    past.max(px(0.0)).min(room.max(px(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_stays_in_its_section() {
        assert_eq!(held(px(-40.0), px(200.0)), px(0.0));
        assert_eq!(held(px(60.0), px(200.0)), px(60.0));
        assert_eq!(held(px(260.0), px(200.0)), px(200.0));
    }
}
