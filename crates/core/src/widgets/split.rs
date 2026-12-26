//! Split (sokkel-ui `Split`): the main content with an aside beside it.

use gpui::{AnyElement, App, ElementId, Pixels, Window, div, prelude::*, px};

use crate::parts::own_width;

const GAP: Pixels = px(24.0);

/// The width of a [`Split`]'s aside beside the main content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AsideWidth {
    Sm,
    #[default]
    Md,
    Lg,
    /// A third of the split.
    Third,
}

/// Details, help or a summary beside the content that they are about. Each side has its own height. If the container is
/// too narrow for both, the aside goes below the main content, or above it with [`Split::at_start`].
#[derive(IntoElement)]
pub struct Split {
    id: ElementId,
    main: AnyElement,
    aside: AnyElement,
    width: AsideWidth,
    start: bool,
}

impl Split {
    pub fn new(id: impl Into<ElementId>, main: impl IntoElement, aside: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            main: main.into_any_element(),
            aside: aside.into_any_element(),
            width: AsideWidth::default(),
            start: false,
        }
    }

    pub fn width(mut self, width: AsideWidth) -> Self {
        self.width = width;
        self
    }

    /// Puts the aside before the main content.
    pub fn at_start(mut self) -> Self {
        self.start = true;
        self
    }
}

impl RenderOnce for Split {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let width = width.unwrap_or(window.viewport_size().width);
        let beside = width >= px(768.0);
        let part = || div().flex().flex_col().min_w_0();
        let main = part()
            .map(|main| if beside { main.flex_1() } else { main.w_full() })
            .child(self.main);
        let aside = part()
            .flex_none()
            .map(|aside| match self.width {
                _ if !beside => aside.w_full(),
                AsideWidth::Sm => aside.w(px(256.0)),
                AsideWidth::Md => aside.w(px(320.0)),
                AsideWidth::Lg => aside.w(px(384.0)),
                AsideWidth::Third => aside.w((width - GAP) / 3.0),
            })
            .child(self.aside);
        let (first, second) = if self.start { (aside, main) } else { (main, aside) };
        div()
            .id(self.id)
            .relative()
            .flex()
            .when(!beside, |split| split.flex_col())
            .items_start()
            .w_full()
            .min_w_0()
            .gap(GAP)
            .child(first)
            .child(second)
            .child(ruler)
    }
}
