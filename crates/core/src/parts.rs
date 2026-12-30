//! Drawing helpers for the parts in the other crates of this library. They are not for an app.

use std::sync::Arc;

use gpui::{
    App, Div, ElementId, FocusHandle, Hsla, ImageSource, ImgResourceLoader, Pixels, Point, RenderImage, Role,
    ScrollHandle, SharedString, Stateful, Subscription, Window, div, img, linear_color_stop, linear_gradient,
    prelude::*, px,
};

use crate::{Focus, focus, probe};

/// The number of steps in a second for a part that moves, or that has a large fade. Without a
/// limit, the screen asks for 60 or more, and each step builds the view again.
pub const MOTION_FPS: f32 = 30.0;
/// The number of steps in a second for a part with a small fade.
pub const PULSE_FPS: f32 = 15.0;

/// A press target for the drawing of a part. It has a name and is in the tab order. The caller
/// draws its look and, while the focus is visible, its ring.
pub fn pressable(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, Focus) {
    let (id, name) = (id.into(), name.into());
    let focus = focus(id.clone(), window, cx);
    let face = div()
        .id(id)
        .role(Role::Button)
        .aria_label(name.clone())
        .relative()
        .cursor_pointer()
        .track_focus(&focus.handle.clone().tab_stop(true))
        .child(probe(name));
    (face, focus)
}

/// The nearest of `places` from `from`, in the direction of `toward`, which is a step of one along
/// an axis. An arrow key uses it to go from one thing on a canvas to the next.
pub fn nearest_toward<T>(
    from: Point<f32>,
    toward: Point<f32>,
    places: impl IntoIterator<Item = (T, Point<f32>)>,
) -> Option<T> {
    places
        .into_iter()
        .filter_map(|(one, at)| {
            let by = at - from;
            let along = by.x * toward.x + by.y * toward.y;
            let across = (by.x * toward.y).abs() + (by.y * toward.x).abs();
            (along > 1.0 && across <= along * 2.0).then_some((along + 2.0 * across, one))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, one)| one)
}

/// The width of the box with the name `id` when it was last drawn, and the child that measures it.
/// The width is `None` the first time. Use it for a part whose layout depends on its own box. A
/// change draws the part again.
pub fn own_width<I: Into<ElementId>>(
    id: I,
    window: &mut Window,
    cx: &mut App,
) -> (Option<Pixels>, impl IntoElement + use<I>) {
    let state = window.use_keyed_state((id.into(), "width"), cx, |_, _| None::<Pixels>);
    let width = *state.read(cx);
    let ruler = gpui::canvas(
        move |bounds, window, cx| {
            let now = bounds.size.width;
            if state.read(cx).is_none_or(|was| (was - now).abs() > px(0.5)) {
                window.defer(cx, move |_, cx| {
                    state.update(cx, |width, cx| {
                        *width = Some(now);
                        cx.notify();
                    })
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0();
    (width, ruler)
}

/// The image of a source, after it has loaded.
pub fn loaded_image(source: &ImageSource, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    match source {
        ImageSource::Render(image) => Some(image.clone()),
        ImageSource::Image(image) => image.clone().use_render_image(window, cx),
        ImageSource::Resource(resource) => window.use_asset::<ImgResourceLoader>(resource, cx)?.ok(),
        ImageSource::Custom(load) => load(window, cx)?.ok(),
    }
}

/// A picture with the width of its container. Its height follows after the picture has loaded.
pub fn wide_picture(source: ImageSource, radius: Pixels, window: &mut Window, cx: &mut App) -> Div {
    let own = loaded_image(&source, window, cx).map(|image| image.size(0).map(|side| side.0 as f32));
    div()
        .relative()
        .w_full()
        .when_some(own, |el, own| el.aspect_ratio(own.width / own.height.max(1.0)))
        .child(img(source).size_full().rounded(radius))
}

/// The fades at the ends of a row that scrolls sideways, where the row has more content. The fade
/// goes to the color `ground`, and is complete when 96 or more are left to scroll. `round` is the
/// corner of the row's box. The row draws the fades on top of itself.
pub fn side_fades(area: &ScrollHandle, ground: Hsla, round: Pixels) -> impl Iterator<Item = Div> + use<> {
    let (at, most) = (-area.offset().x, area.max_offset().x);
    let width = (area.bounds().size.width * 0.12).min(px(40.0));
    [(at, 90.0), (most - at, 270.0)]
        .into_iter()
        .filter(|(left, _)| *left > px(0.5))
        .map(move |(left, angle)| {
            let share = (f32::from(left) / 96.0).clamp(0.0, 1.0);
            let fade = div().absolute().top_0().bottom_0().w(width).bg(linear_gradient(
                angle,
                linear_color_stop(ground.opacity(share), 0.0),
                linear_color_stop(ground.opacity(0.0), 1.0),
            ));
            if angle == 90.0 {
                fade.left_0().rounded_l(round)
            } else {
                fade.right_0().rounded_r(round)
            }
        })
}

struct Keeper {
    to: FocusHandle,
    _heard: Subscription,
}

/// The focus for an element that contains others. It takes the focus when the element inside that
/// had it is not drawn anymore.
pub fn home_focus(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> FocusHandle {
    let id = ElementId::from((id.into(), "home"));
    let home = window.use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle());
    let home = home.read(cx).clone();
    keep_focus(id, &home, &home, window, cx);
    home
}

/// Whether a text input has the focus, not a button beside it: Enter on a button is a press on that alone.
pub(crate) fn in_text(window: &Window) -> bool {
    window.context_stack().iter().any(|context| context.contains("Input"))
}

/// Gives `to` the focus when the element inside `around` that had it is not drawn anymore. An
/// example is a row that its own button removes.
///
/// gpui leaves the focus on such an element, and then no element gets the keys. When such areas are
/// inside each other, the innermost one that is still drawn sets the focus.
pub fn keep_focus(id: impl Into<ElementId>, around: &FocusHandle, to: &FocusHandle, window: &mut Window, cx: &mut App) {
    let state = window.use_keyed_state((id.into(), "keeper"), cx, |window, cx| Keeper {
        to: to.clone(),
        _heard: cx.on_focus_out(around, window, |_: &mut Keeper, left, window, cx| {
            let now = window.focused(cx);
            let gone = now.is_none() || now == left.blurred.upgrade();
            if !(gone && window.is_window_active()) {
                return;
            }
            // every keeper hears of it before one of them moves the focus, the inner ones last
            let keeper = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                if let Ok(to) = keeper.read_with(cx, |keeper, _| keeper.to.clone()) {
                    window.focus(&to, cx);
                }
            });
        }),
    });
    state.update(cx, |keeper, _| {
        if keeper.to != *to {
            keeper.to = to.clone();
        }
    });
}
