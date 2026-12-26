//! `viewport-overlay`: floating items at a corner or the middle of an edge of the box that contains
//! them.

use gpui::{AnyElement, App, ElementId, Orientation, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{PaintExt, Side, tokens, within};

use crate::context::OverlayContext;

/// The place of a bar on top of a viewport: a corner, or the middle of an edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ViewportPlacement {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

/// Which end of an axis something stands at.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Start,
    Middle,
    Far,
}

impl ViewportPlacement {
    pub const ALL: [ViewportPlacement; 8] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Right,
        Self::BottomRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::Left,
    ];

    /// The name of the placement, as on the web (`top-left`, ...).
    pub fn name(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::Top => "top",
            Self::TopRight => "top-right",
            Self::Right => "right",
            Self::BottomRight => "bottom-right",
            Self::Bottom => "bottom",
            Self::BottomLeft => "bottom-left",
            Self::Left => "left",
        }
    }

    /// Where it stands across the box, and down it.
    fn ends(self) -> (End, End) {
        let across = match self {
            Self::TopLeft | Self::Left | Self::BottomLeft => End::Start,
            Self::Top | Self::Bottom => End::Middle,
            Self::TopRight | Self::Right | Self::BottomRight => End::Far,
        };
        let down = match self {
            Self::TopLeft | Self::Top | Self::TopRight => End::Start,
            Self::Left | Self::Right => End::Middle,
            Self::BottomLeft | Self::Bottom | Self::BottomRight => End::Far,
        };
        (across, down)
    }

    /// Whether the items go down. They go down in a corner or on a side edge, and across at the top
    /// or bottom edge.
    pub fn vertical(self) -> bool {
        !matches!(self, Self::Top | Self::Bottom)
    }

    /// The side toward the inside of the viewport. A tooltip on the bar opens on this side.
    pub fn inward(self) -> Side {
        match self.ends() {
            (End::Start, _) => Side::Right,
            (End::Far, _) => Side::Left,
            (End::Middle, End::Far) => Side::Top,
            (End::Middle, _) => Side::Bottom,
        }
    }
}

/// Floating items on top of the box that contains them. The box is a [`crate::SceneCanvas`] or any
/// `relative()` box. The items stay 8 from its edges, and are never larger than the remaining
/// space. As a bar, they have a background. Without it, they have none.
#[derive(IntoElement)]
pub struct ViewportOverlay {
    id: ElementId,
    placement: ViewportPlacement,
    bar: bool,
    vertical: Option<bool>,
    label: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl ViewportOverlay {
    pub fn new(id: impl Into<ElementId>, placement: ViewportPlacement) -> Self {
        Self {
            id: id.into(),
            placement,
            bar: false,
            vertical: None,
            label: None,
            children: Vec::new(),
        }
    }

    /// Draws a floating bar around the items, as for a tool bar.
    pub fn bar(mut self) -> Self {
        self.bar = true;
        self
    }

    /// Makes the items go down, or across with false. The default comes from the placement.
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = Some(vertical);
        self
    }

    /// The name of the bar. A bar with a label is a toolbar.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl ParentElement for ViewportOverlay {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ViewportOverlay {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let vertical = self.vertical.unwrap_or(self.placement.vertical());
        let context = OverlayContext {
            inward: self.placement.inward(),
            vertical,
        };
        let (across, down) = self.placement.ends();
        let pieces = div()
            .id(self.id)
            .occlude()
            .flex()
            .min_w_0()
            .max_w_full()
            .max_h_full()
            .map(|b| {
                if vertical {
                    b.flex_col()
                } else {
                    b.flex_row().flex_wrap()
                }
            })
            .map(|b| match across {
                End::Start => b.items_start(),
                End::Middle => b.items_center(),
                End::Far => b.items_end(),
            })
            .map(|b| match self.bar {
                true => b
                    .gap(px(2.0))
                    .p(px(2.0))
                    .border_1()
                    .corner(&t, "control")
                    .paint(t.paint("viewport-overlay.base.rest.bar"))
                    .elevation(&t, "surface"),
                false => b.gap(px(6.0)),
            })
            .when_some(self.label.filter(|_| self.bar), |b, label| {
                b.role(Role::Toolbar)
                    .aria_label(label)
                    .aria_orientation(match vertical {
                        true => Orientation::Vertical,
                        false => Orientation::Horizontal,
                    })
            })
            .children(self.children);
        div()
            .absolute()
            .inset(px(8.0))
            .flex()
            .map(|b| match across {
                End::Start => b.justify_start(),
                End::Middle => b.justify_center(),
                End::Far => b.justify_end(),
            })
            .map(|b| match down {
                End::Start => b.items_start(),
                End::Middle => b.items_center(),
                End::Far => b.items_end(),
            })
            .child(within(context, pieces))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_opens_its_tooltips_into_the_viewport() {
        assert_eq!(ViewportPlacement::TopLeft.inward(), Side::Right);
        assert_eq!(ViewportPlacement::Right.inward(), Side::Left);
        assert_eq!(ViewportPlacement::Bottom.inward(), Side::Top);
        assert_eq!(ViewportPlacement::Top.inward(), Side::Bottom);
    }
}
