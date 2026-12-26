//! Call stage (sokkel-design `parts/call-stage`): the people on a call, dark in both schemes, with the call bar on top
//! of the bottom edge.

use gpui::{
    AnyElement, App, ElementId, KeyDownEvent, Pixels, Role, ScrollHandle, Size, Window, canvas, div, point, prelude::*,
    px,
};

use crate::{
    Appearance, CallTile, PaintExt, Scheme, appearance, focus, probe, scroll_state, scrollbar, themed, tokens, word,
};

const GAP: Pixels = px(8.0);
const PAD: Pixels = px(12.0);
/// A column is never narrower.
const COLUMN: Pixels = px(160.0);

#[derive(IntoElement)]
pub struct CallStage {
    id: ElementId,
    tiles: Vec<CallTile>,
    bar: Option<AnyElement>,
    overlay: Option<AnyElement>,
    fill: bool,
}

impl CallStage {
    pub fn new(id: impl Into<ElementId>, tiles: impl IntoIterator<Item = CallTile>) -> Self {
        Self {
            id: id.into(),
            tiles: tiles.into_iter().collect(),
            bar: None,
            overlay: None,
            fill: false,
        }
    }

    /// The [`crate::CallBar`], which floats on top of the bottom edge.
    pub fn bar(mut self, bar: impl IntoElement) -> Self {
        self.bar = Some(bar.into_any_element());
        self
    }

    /// Content above the tiles and below the bar: captions, or a new reaction.
    pub fn overlay(mut self, overlay: impl IntoElement) -> Self {
        self.overlay = Some(overlay.into_any_element());
        self
    }

    /// As high as its container and with square corners. The tiles scroll below the bar.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}

impl RenderOnce for CallStage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let dark = Appearance {
            scheme: Scheme::Dark,
            ..appearance(cx).clone()
        };
        themed(dark, Dark(self))
    }
}

/// Two columns for up to four people, three for up to nine and four past that, fewer in a room
/// that has not a column's least width for each.
fn columns(people: usize, room: Pixels) -> usize {
    let most = match people {
        0..=4 => 2,
        5..=9 => 3,
        _ => 4,
    };
    let fit = ((room + GAP) / (COLUMN + GAP)).floor() as usize;
    fit.clamp(1, most)
}

/// The stage, drawn in the dark scheme.
#[derive(IntoElement)]
struct Dark(CallStage);

impl RenderOnce for Dark {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let CallStage {
            id,
            tiles,
            bar,
            overlay,
            fill,
        } = self.0;
        // the stage's own box and its bar's, as last drawn
        let drawn = window.use_keyed_state((id.clone(), "drawn"), cx, |_, _| [Size::<Pixels>::default(); 2]);
        let [stage, foot] = *drawn.read(cx);
        let ruler = |which: usize| {
            let drawn = drawn.clone();
            canvas(
                move |bounds, window, cx| {
                    if drawn.read(cx)[which] != bounds.size {
                        window.defer(cx, move |_, cx| {
                            drawn.update(cx, |drawn, cx| {
                                drawn[which] = bounds.size;
                                cx.notify();
                            })
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        // not measured yet: every column the people ask for
        let room = if stage.width > px(0.0) {
            stage.width - PAD * 2.0
        } else {
            Pixels::MAX
        };
        let count = columns(tiles.len(), room);
        let under = if bar.is_some() { foot.height + PAD * 2.0 } else { PAD };
        let grid = div()
            .grid()
            .grid_cols(count as u16)
            .gap(GAP)
            .px(PAD)
            .pt(PAD)
            .pb(under)
            .flex_none()
            .children(tiles);
        let focus = focus(id.clone(), window, cx);
        let paint = t.paint("call-stage.base.rest.container");
        let edge = t.paint("call-stage.base.focus.container").ring;
        let scroll = scroll_state(id.clone(), window, cx);
        let name = word(cx, "callStage.label");
        let stage = div()
            .relative()
            .w_full()
            .overflow_hidden()
            .paint(paint)
            .when(!fill, |stage| stage.rounded(t.radius("surface")))
            .when(fill, |stage| stage.h_full())
            .child(ruler(0))
            .map(|stage| {
                if !fill {
                    return stage.child(grid);
                }
                stage
                    .child(
                        div()
                            .id(id.clone())
                            .role(Role::Region)
                            .aria_label(name.clone())
                            .track_focus(&focus.handle.clone().tab_stop(true))
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .on_key_down(scrolls(scroll.clone()))
                            .child(grid),
                    )
                    .child(scrollbar((id.clone(), "bar"), &scroll, &t))
            })
            .children(overlay.map(|overlay| div().absolute().inset_0().child(overlay)))
            .children(bar.map(|bar| {
                div()
                    .absolute()
                    .left(PAD)
                    .right(PAD)
                    .bottom(PAD)
                    .child(ruler(1))
                    .child(bar)
            }))
            .children(
                edge.filter(|_| fill && focus.visible)
                    .map(|(color, width)| div().absolute().inset_0().border(width).border_color(color)),
            )
            .child(probe(name));
        // what clips is squeezed by a full column, and the box around it is not
        div()
            .w_full()
            .min_w_0()
            .when(fill, |place| place.h_full().min_h_0())
            .child(stage)
    }
}

/// The keys that scroll the filled stage while it has the focus itself.
fn scrolls(scroll: ScrollHandle) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        let view = scroll.bounds().size.height;
        let end = scroll.max_offset().y;
        let now = -scroll.offset().y;
        let to = match event.keystroke.key.as_str() {
            "up" => now - px(40.0),
            "down" => now + px(40.0),
            "pageup" => now - view,
            "pagedown" | "space" => now + view,
            "home" => px(0.0),
            "end" => end,
            _ => return,
        };
        cx.stop_propagation();
        scroll.set_offset(point(px(0.0), -to.clamp(px(0.0), end)));
        window.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_follow_the_people_and_the_room() {
        assert_eq!(columns(4, px(900.0)), 2);
        assert_eq!(columns(5, px(900.0)), 3);
        assert_eq!(columns(12, px(900.0)), 4);
        assert_eq!(columns(12, px(500.0)), 3);
        assert_eq!(columns(12, px(327.0)), 1);
        assert_eq!(columns(12, px(328.0)), 2);
        assert_eq!(columns(3, px(100.0)), 1);
    }
}
