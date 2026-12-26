//! Icons: those of Lucide, by name ([`crate::icons`]), or an app's own svg. They have the color of
//! the text around them.

use gpui::{
    AnimationExt as _, App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, IntoElement,
    LayoutId, Pixels, SharedString, Style, TransformationMatrix, Window, point, px, radians, size,
};

/// An icon by name. Its svg is drawn in one color, so only its shape is important.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Icon {
    name: &'static str,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Lucide,
    /// The same shape filled with its ink, as the web's `fill-current`.
    Filled,
    /// Drawn with a finer stroke, for an icon drawn large.
    Thin,
    /// A path the app's own asset source answers.
    Asset,
}

impl Icon {
    pub const fn lucide(name: &'static str) -> Self {
        Self {
            name,
            kind: Kind::Lucide,
        }
    }

    /// An svg of the app, by its path in the asset source of the app.
    pub const fn asset(path: &'static str) -> Self {
        Self {
            name: path,
            kind: Kind::Asset,
        }
    }

    /// The Lucide icon with that name, if there is one. Use it for a name that comes from data.
    pub fn named(name: &str) -> Option<Self> {
        crate::assets::lucide(name).map(|(name, _)| Self::lucide(name))
    }

    pub const fn filled(self) -> Self {
        Self {
            name: self.name,
            kind: Kind::Filled,
        }
    }

    /// The icon with a thinner stroke, for a large icon.
    pub const fn thin(self) -> Self {
        Self {
            name: self.name,
            kind: Kind::Thin,
        }
    }

    pub fn name(self) -> &'static str {
        self.name
    }

    fn path(self) -> SharedString {
        match self.kind {
            Kind::Lucide => format!("sokkel/lucide/{}.svg", self.name).into(),
            Kind::Filled => format!("sokkel/filled/{}.svg", self.name).into(),
            Kind::Thin => format!("sokkel/thin/{}.svg", self.name).into(),
            Kind::Asset => self.name.into(),
        }
    }

    /// Paints it here, for a part that lays its icons out itself.
    pub(crate) fn paint(self, bounds: Bounds<Pixels>, ink: Hsla, window: &mut Window, cx: &mut App) {
        let drawn = window.paint_svg(bounds, self.path(), None, TransformationMatrix::unit(), ink, cx);
        if let Err(error) = drawn {
            debug_assert!(false, "the icon {} did not draw: {error}", self.name);
        }
    }

    /// The icon at a size, in the color of the text around it.
    pub fn size(self, size: impl Into<Pixels>) -> IconElement {
        IconElement {
            path: self.path(),
            size: size.into(),
            ink: None,
            turn: 0.0,
        }
    }
}

/// An icon in the layout, as a square that never becomes smaller.
pub struct IconElement {
    path: SharedString,
    size: Pixels,
    ink: Option<Hsla>,
    /// Turned clockwise, in degrees.
    turn: f32,
}

impl IconElement {
    /// Sets a color for the icon. The states around the icon do not change it.
    pub fn ink(mut self, ink: impl Into<Option<Hsla>>) -> Self {
        self.ink = ink.into();
        self
    }

    pub fn turn(mut self, degrees: f32) -> Self {
        self.turn = degrees;
        self
    }

    /// Turns the icon one time each second, as a spinner. It does not move with reduced motion. It
    /// draws 30 steps in a second, not one for each frame of the screen.
    pub fn spin(self, id: impl Into<ElementId>) -> impl IntoElement {
        let second = gpui::Animation::new(std::time::Duration::from_secs(1))
            .repeat_synced()
            .with_max_fps(crate::parts::MOTION_FPS);
        self.with_animation(id, second, |icon, share| icon.turn(share * 360.0))
    }
}

impl Element for IconElement {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        let side = self.size.into();
        let style = Style {
            size: size(side, side),
            min_size: size(side, side),
            flex_shrink: 0.0,
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // read here and not when laid out, so a hover's ink on the parent reaches the icon
        let ink = self.ink.unwrap_or_else(|| window.text_style().color);
        let turn = if self.turn == 0.0 {
            TransformationMatrix::unit()
        } else {
            let center = bounds.center().scale(window.scale_factor());
            TransformationMatrix::unit()
                .translate(center)
                .rotate(radians(self.turn.to_radians()))
                .translate(point(-center.x, -center.y))
        };
        if let Err(error) = window.paint_svg(bounds, self.path.clone(), None, turn, ink, cx) {
            debug_assert!(false, "the icon {} did not draw: {error}", self.path);
        }
    }
}

/// The busy icon, in place of an icon.
pub fn spinner(id: impl Into<ElementId>, side: impl Into<Pixels>) -> impl IntoElement {
    crate::icons::LOADER_CIRCLE.size(side).spin(id)
}

/// The progress of something with a known end, in place of an icon. `share` is from 0 to 1. It is a
/// ring with the width `side`, which fills clockwise from the top. Without a known end, use
/// [`spinner`].
pub fn progress_ring<S: Into<Pixels>>(share: f32, side: S, t: &crate::Tokens) -> impl IntoElement + use<S> {
    progress_ring_in(share, side.into(), t.color("muted"), t.color("primary"))
}

/// The same in colors of a part's own.
pub(crate) fn progress_ring_in(share: f32, side: Pixels, track: Hsla, ink: Hsla) -> impl IntoElement + use<> {
    use gpui::Styled as _;
    let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (radius, width) = (side * 0.375, side * 0.125);
            let at = |turn: f32| {
                let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
                bounds.center() + gpui::point(radius * sin, radius * -cos)
            };
            let mut arc = |share: f32, ink: Hsla| {
                let mut path = gpui::PathBuilder::stroke(width);
                path.move_to(at(0.0));
                let steps = (share * 48.0).ceil().max(1.0) as usize;
                for step in 1..=steps {
                    path.line_to(at(share * step as f32 / steps as f32));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, ink);
                }
            };
            arc(1.0, track);
            if share > 0.0 {
                arc(share, ink);
            }
        },
    )
    .flex_none()
    .size(side)
}

/// A round dot with the width `side`.
pub fn dot(side: impl Into<Pixels>, color: Hsla) -> gpui::Div {
    use gpui::Styled as _;
    let side = side.into();
    gpui::div().flex_none().size(side).rounded(side.max(px(1.0))).bg(color)
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc, time::Duration};

    use gpui::{Context, Render, TestAppContext, Window, div, prelude::*, px};

    struct Page(Rc<Cell<usize>>);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.set(self.0.get() + 1);
            div()
                .size_full()
                .child(crate::icons::LOADER_CIRCLE.size(px(16.0)).spin("spinner"))
        }
    }

    #[gpui::test]
    fn a_spinner_draws_its_view_thirty_times_a_second(cx: &mut TestAppContext) {
        let drawn = Rc::new(Cell::new(0));
        let _window = cx.add_window({
            let drawn = drawn.clone();
            move |_, _| Page(drawn)
        });
        cx.run_until_parked();
        let first = drawn.get();
        // two seconds, in the steps of a screen of 60 Hz
        for _ in 0..120 {
            cx.executor().advance_clock(Duration::from_micros(16_667));
            cx.run_until_parked();
        }
        let drawn = drawn.get() - first;
        assert!((58..=61).contains(&drawn), "{drawn} times in two seconds");
    }
}
