//! Words on their side, for a strip too narrow for them.

use gpui::{IntoElement, SharedString, Styled, TransformationMatrix, canvas, px};

use crate::{TextSpec, Tokens};

/// One line of words turned a quarter, read downward, or upward with `up`: `spec` high across and
/// as long as the words down, in the ink around it. gpui's own glyphs stand upright, so it is drawn
/// as a picture, in the reading face's regular cut.
pub fn sideways<W: Into<SharedString>>(
    words: W,
    spec: TextSpec,
    em: f32,
    up: bool,
    t: &Tokens,
    window: &gpui::Window,
) -> impl IntoElement + use<W> {
    let words = words.into();
    let step = spec.size * em;
    let long = f32::from(spec.width(&words, t, window)) + step * words.chars().count() as f32;
    let across = spec.line_height;
    let turn = if up {
        format!("translate(0 {long}) rotate(-90)")
    } else {
        format!("translate({across} 0) rotate(90)")
    };
    let words = words.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let picture: SharedString = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{across}" height="{long}" viewBox="0 0 {across} {long}"><text transform="{turn}" x="0" y="{}" font-family="'{}'" font-size="{}" letter-spacing="{step}" fill="#000">{words}</text></svg>"##,
        f32::from(spec.baseline()),
        t.sans(400.0),
        spec.size,
    )
    .into();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let ink = window.text_style().color;
            let bytes = picture.clone();
            window
                .paint_svg(
                    bounds,
                    picture,
                    Some(bytes.as_bytes()),
                    TransformationMatrix::unit(),
                    ink,
                    cx,
                )
                .ok();
        },
    )
    .flex_none()
    .w(px(across))
    .h(px(long))
}
