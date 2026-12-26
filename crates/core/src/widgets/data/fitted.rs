//! An element whose height comes from its width, and that draws itself for the size that it gets.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    Size, Style, Window, prelude::*, px, relative, size,
};

type Draw = Box<dyn FnOnce(Size<Pixels>, &mut Window, &mut App) -> AnyElement>;

/// An element as wide as its container. `height` gives its height for that width, and the element is less high if its
/// parent is. `draw` is called for the content when the size is known.
pub fn fitted<E: IntoElement>(
    height: impl Fn(Pixels, &App) -> Pixels + 'static,
    draw: impl FnOnce(Size<Pixels>, &mut Window, &mut App) -> E + 'static,
) -> Fitted {
    Fitted {
        height: Rc::new(height),
        natural: None,
        draw: Some(Box::new(|size, window, cx| draw(size, window, cx).into_any_element())),
    }
}

pub struct Fitted {
    height: Rc<dyn Fn(Pixels, &App) -> Pixels>,
    natural: Option<Pixels>,
    draw: Option<Draw>,
}

impl Fitted {
    /// The maximum width, for an element in a line with others.
    pub fn natural(mut self, width: Pixels) -> Self {
        self.natural = Some(width);
        self
    }
}

impl Element for Fitted {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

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
        _: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style {
            flex_shrink: 1.0,
            ..Default::default()
        };
        let natural = self.natural;
        if natural.is_none() {
            style.size.width = relative(1.0).into();
        }
        style.min_size.width = px(0.0).into();
        style.min_size.height = px(0.0).into();
        let height = self.height.clone();
        let id = window.request_measured_layout(style, move |known, available, _, cx| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(room) => natural.map_or(room, |width| width.min(room)),
                AvailableSpace::MaxContent => natural.unwrap_or_default(),
                AvailableSpace::MinContent => px(0.0),
            });
            size(width, known.height.unwrap_or_else(|| height(width, cx)))
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let mut content = self.draw.take()?(bounds.size, window, cx);
        content.layout_as_root(bounds.size.map(AvailableSpace::Definite), window, cx);
        content.prepaint_at(bounds.origin, window, cx);
        Some(content)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        content: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(content) = content {
            content.paint(window, cx);
        }
    }
}
