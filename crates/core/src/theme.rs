//! The appearance of the app and its tokens. Each part reads them one time with [`tokens`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Window, WindowAppearance, WindowId, px,
};

use crate::{Appearance, Motion, Scheme, Tokens, Within, bar_styles, innermost, within};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    appearance: Appearance,
    system_dark: bool,
    phone: bool,
    zoom: Zoom,
}

/// How much larger a subtree is drawn, in 64ths: steps a window that is resized comes back to, so
/// the tokens kept for each stay few.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Zoom(u16);

impl Zoom {
    const NONE: Self = Self(64);

    fn of(by: f32) -> Self {
        Self((by.clamp(0.25, 16.0) * 64.0).round() as u16)
    }

    fn by(self) -> f32 {
        f32::from(self.0) / 64.0
    }
}

/// How many sets of tokens are kept. A page reads few at a time, so more than this are those of
/// looks and zoom steps that are gone.
const KEPT: usize = 64;

/// The appearance of the app, as a global.
pub struct Theme {
    appearance: Appearance,
    resolved: RefCell<HashMap<Key, Rc<Tokens>>>,
    /// The appearances [`themed`] subtrees wear, innermost last.
    worn: RefCell<Vec<Appearance>>,
    phone: Option<bool>,
    /// The windows that say for themselves whether they are a phone's.
    phones: HashMap<WindowId, bool>,
}

impl Global for Theme {}

/// The md width: below it a window is a phone's.
pub(crate) const PHONE_BELOW: Pixels = px(768.0);

pub(crate) fn init(cx: &mut App) {
    cx.set_global(Theme {
        appearance: Appearance::default(),
        resolved: RefCell::default(),
        worn: RefCell::default(),
        phone: None,
        phones: HashMap::new(),
    });
    cx.on_window_closed(|cx, closed| {
        cx.global_mut::<Theme>().phones.remove(&closed);
    })
    .detach();
    set_appearance(Appearance::default(), cx);
}

/// The current appearance of the app.
pub fn appearance(cx: &App) -> &Appearance {
    &cx.global::<Theme>().appearance
}

/// Sets another appearance, and draws every window again.
pub fn set_appearance(appearance: Appearance, cx: &mut App) {
    let preference = match appearance.motion {
        Motion::System => gpui_base::ReduceMotionPreference::System,
        Motion::On => gpui_base::ReduceMotionPreference::Allow,
        Motion::Off => gpui_base::ReduceMotionPreference::Reduce,
    };
    gpui_base::set_reduce_motion_preference(preference, cx);
    let system = cx.window_appearance();
    cx.global_mut::<Theme>().appearance = appearance;
    dress_base(system, cx);
    cx.refresh_windows();
}

/// Puts the tokens on what gpui-base paints by itself, such as selected text and an editor's
/// scrollbars.
pub(crate) fn dress_base(system: WindowAppearance, cx: &mut App) {
    let t = Tokens::resolve(&cx.global::<Theme>().appearance, is_dark(system), false);
    let base = gpui_base::Theme::global_mut(cx);
    base.scrollbar = base.scrollbar.clone().with_styles(bar_styles(&t));
    let colors = &mut base.tokens.colors;
    colors.selection = t.color_at("primary", 0.25);
    colors.foreground = t.color("foreground");
    colors.muted_foreground = t.color("muted-foreground");
    colors.ring = t.color("ring");
    colors.border = t.color("border");
}

fn is_dark(system: WindowAppearance) -> bool {
    matches!(system, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

/// Draws the app as on a phone or as on a desktop, for any window width. `None` uses the width of
/// the window.
pub fn set_phone(phone: Option<bool>, cx: &mut App) {
    cx.global_mut::<Theme>().phone = phone;
    cx.refresh_windows();
}

/// The same as [`set_phone`], but for one window. It has priority over the setting for the app. For
/// example, a small window on a desktop is narrow but is not a phone. `None` uses the setting for
/// the app again.
pub fn set_window_phone(phone: Option<bool>, window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let phones = &mut cx.global_mut::<Theme>().phones;
    match phone {
        Some(phone) => phones.insert(id, phone),
        None => phones.remove(&id),
    };
    window.refresh();
}

/// The tokens at this place. They come from the appearance of the app (or of the [`themed`]
/// subtree), the scheme of the window and the width of the window.
pub fn tokens(window: &Window, cx: &App) -> Rc<Tokens> {
    let theme = cx.global::<Theme>();
    let key = Key {
        appearance: theme.worn.borrow().last().unwrap_or(&theme.appearance).clone(),
        system_dark: is_dark(window.appearance()),
        phone: (theme.phones.get(&window.window_handle().window_id()).copied())
            .or(theme.phone)
            .unwrap_or(window.viewport_size().width < PHONE_BELOW),
        zoom: zoom(cx).unwrap_or(Zoom::NONE),
    };
    let mut resolved = theme.resolved.borrow_mut();
    if resolved.len() >= KEPT && !resolved.contains_key(&key) {
        // those in use are made again, in less than a millisecond each
        resolved.clear();
    }
    resolved
        .entry(key)
        .or_insert_with_key(|key| {
            let plain = Tokens::resolve(&key.appearance, key.system_dark, key.phone);
            Rc::new(match key.zoom {
                Zoom::NONE => plain,
                zoom => plain.zoomed(zoom.by()),
            })
        })
        .clone()
}

/// The zoom of the [`zoomed`] subtree being drawn, if any.
pub(crate) fn zoom(cx: &App) -> Option<Zoom> {
    innermost(cx)
}

/// Draws `child` with its text, heights and spaces `by` times as large, with no effect from the
/// page around it. An example is a wall display that people read from a distance.
///
/// gpui has no zoom, so a part grows through its tokens. Its text and heights always grow. Its own
/// spaces grow only when it gets them from [`Tokens::px`]. The layers that the child opens above
/// the page also grow.
pub fn zoomed(by: f32, child: impl IntoElement) -> Within<impl Clone + 'static> {
    within(Zoom::of(by), child)
}

/// The appearance of the [`themed`] subtree being drawn, if any.
pub(crate) fn worn(cx: &App) -> Option<Appearance> {
    cx.global::<Theme>().worn.borrow().last().cloned()
}

/// Draws `child` in its own appearance, with no effect from the page around it, as in the preview
/// of a theme. The layers that the child opens above the page have the same appearance.
pub fn themed(appearance: Appearance, child: impl IntoElement) -> Themed {
    Themed {
        appearance,
        child: child.into_any_element(),
    }
}

/// Draws `child` in the dark scheme of the current theme, as for controls on a dark picture.
pub fn in_the_dark(child: impl IntoElement, cx: &App) -> Themed {
    let around = worn(cx).unwrap_or_else(|| appearance(cx).clone());
    let dark = Appearance {
        scheme: Scheme::Dark,
        ..around
    };
    themed(dark, child)
}

pub struct Themed {
    appearance: Appearance,
    child: AnyElement,
}

impl Themed {
    fn worn<R>(&mut self, cx: &mut App, f: impl FnOnce(&mut AnyElement, &mut App) -> R) -> R {
        cx.global::<Theme>().worn.borrow_mut().push(self.appearance.clone());
        let out = f(&mut self.child, cx);
        cx.global::<Theme>().worn.borrow_mut().pop();
        out
    }
}

impl Element for Themed {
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
        (self.worn(cx, |child, cx| child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.worn(cx, |child, cx| {
            child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.worn(cx, |child, cx| child.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, Render, TestAppContext, div, prelude::*};

    use super::*;

    #[derive(IntoElement)]
    struct Reads;

    impl RenderOnce for Reads {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            div().w(tokens(window, cx).px(10.0))
        }
    }

    struct Wall(f32);

    impl Render for Wall {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(zoomed(self.0, Reads))
        }
    }

    #[gpui::test]
    fn the_tokens_of_each_zoom_step_are_not_kept_for_ever(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let window = cx.add_window(|_, _| Wall(1.0));
        // a wall that grows by a 64th at a time, as a window that a person makes wider
        for step in 0..200 {
            let grow = |wall: &mut Wall, _: &mut Window, cx: &mut Context<Wall>| {
                wall.0 = 1.0 + step as f32 / 64.0;
                cx.notify();
            };
            window.update(cx, grow).unwrap();
            cx.run_until_parked();
        }
        let kept = cx.update(|cx| cx.global::<Theme>().resolved.borrow().len());
        assert!(kept <= 64, "{kept} sets of tokens are kept");
    }
}
