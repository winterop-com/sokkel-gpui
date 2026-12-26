//! The edge that resizes a panel. The user can drag it, or move it 16 for each press of an arrow. Home and End move it
//! to its limits, and a double click or Enter puts it back.

use std::rc::Rc;

use gpui::{
    App, CursorStyle, ElementId, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Orientation, Pixels, Role, SharedString, Window, div, prelude::*, px,
};

use crate::{Focus, Side, focus, probe, tokens, widgets::values::Change};

const STEP: Pixels = px(16.0);

#[derive(Clone, Copy, Default)]
struct Drag {
    /// Where the pointer took it, along the axis, and the size then.
    from: Option<(Pixels, Pixels)>,
    folding: bool,
    /// The folded panel has been asked open.
    opened: bool,
}

/// A size kept inside its limits, on whole pixels.
fn held(size: Pixels, (least, most): (Pixels, Pixels)) -> Pixels {
    size.min(most).max(least).round()
}

/// The edge. Make it the last child of the panel that it resizes. The panel must be `relative()` and must not clip,
/// because the target is 8 wide and is on both sides of the panel's edge.
#[derive(IntoElement)]
pub struct ResizeEdge {
    id: ElementId,
    label: SharedString,
    size: Pixels,
    limits: (Pixels, Pixels),
    reset: Option<Pixels>,
    side: Side,
    collapsed: bool,
    keys_alone: bool,
    tab_stop: bool,
    change: Option<Change<Pixels>>,
    collapse: Option<Change<bool>>,
    folding: Option<Change<bool>>,
    focus: Option<FocusHandle>,
}

impl ResizeEdge {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, size: Pixels) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            size,
            limits: (px(0.0), Pixels::MAX),
            reset: None,
            side: Side::Right,
            collapsed: false,
            keys_alone: false,
            tab_stop: true,
            change: None,
            collapse: None,
            folding: None,
            focus: None,
        }
    }

    pub fn limits(mut self, least: impl Into<Pixels>, most: impl Into<Pixels>) -> Self {
        self.limits = (least.into(), most.into());
        self
    }

    /// The size after a double click or Enter.
    pub fn reset(mut self, size: impl Into<Pixels>) -> Self {
        self.reset = Some(size.into());
        self
    }

    /// The side of the panel for the edge. A drag in that direction makes the panel larger.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// The panel is folded, so the edge has no size. A drag outward, Enter, Space or the arrow that makes the panel
    /// larger opens it.
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// Lets the edge fold the panel and open a folded one. The panel folds when the user releases a drag below half of
    /// the minimum size. It also folds when the panel has its minimum size and the user presses the arrow that makes it
    /// smaller.
    pub fn on_collapsed_change(mut self, collapse: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.collapse = Some(Rc::new(collapse));
        self
    }

    /// The edge works only from the keyboard, and the pointer goes through it.
    pub fn keyboard_alone(mut self, alone: bool) -> Self {
        self.keys_alone = alone;
        self
    }

    /// Whether Tab reaches the edge. Use false for one of many edges beside a part that has keys of its own.
    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.tab_stop = stop;
        self
    }

    /// The focus it takes, for the part around it to hand it.
    pub(crate) fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Called during a drag, with whether a release at that place would fold the panel.
    pub fn on_folding(mut self, folding: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.folding = Some(Rc::new(folding));
        self
    }
}

impl RenderOnce for ResizeEdge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let focus = match self.focus {
            Some(own) => Focus::of(own, window),
            None => focus(self.id.clone(), window, cx),
        };
        let state = window.use_keyed_state((self.id.clone(), "drag"), cx, |_, _| Drag::default());
        let over = window.use_keyed_state((self.id.clone(), "over"), cx, |_, _| false);
        let dragging = state.read(cx).from.is_some();
        let lit = dragging || focus.visible || *over.read(cx);
        let line = t.color("primary");

        let side = self.side;
        let flat = matches!(side, Side::Top | Side::Bottom);
        let onward = matches!(side, Side::Right | Side::Bottom);
        let along = move |at: gpui::Point<Pixels>| if flat { at.y } else { at.x };
        let sign = if onward { 1.0 } else { -1.0 };
        let limits = self.limits;
        let below = limits.0 / 2.0;
        let set = {
            let change = self.change.clone();
            move |size: Pixels, window: &mut Window, cx: &mut App| {
                if let Some(change) = &change {
                    change(&held(size, limits), window, cx);
                }
            }
        };
        let restore = {
            let (set, reset) = (set.clone(), self.reset);
            move |window: &mut Window, cx: &mut App| {
                if let Some(size) = reset {
                    set(size, window, cx);
                }
            }
        };

        let size = self.size;
        let collapsed = self.collapsed;
        let (forward, back) = match side {
            Side::Right => ("right", "left"),
            Side::Left => ("left", "right"),
            Side::Bottom => ("down", "up"),
            Side::Top => ("up", "down"),
        };
        let keys = {
            let (set, restore) = (set.clone(), restore.clone());
            let collapse = self.collapse.clone();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let key = event.keystroke.key.as_str();
                if collapsed {
                    if let Some(collapse) = &collapse
                        && (key == "enter" || key == "space" || key == forward)
                    {
                        cx.stop_propagation();
                        collapse(&false, window, cx);
                    }
                    return;
                }
                match key {
                    _ if key == forward => set(size + STEP, window, cx),
                    _ if key == back && size <= limits.0 && collapse.is_some() => {
                        // a held key stops at the narrowest
                        if let Some(collapse) = collapse.as_ref().filter(|_| !event.is_held) {
                            collapse(&true, window, cx);
                        }
                    }
                    _ if key == back => set(size - STEP, window, cx),
                    "home" => set(limits.0, window, cx),
                    "end" => set(limits.1, window, cx),
                    "enter" => restore(window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }
        };

        let take = {
            let state = state.clone();
            let restore = restore.clone();
            move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                window.prevent_default();
                if event.click_count == 2 && !collapsed {
                    restore(window, cx);
                    return;
                }
                state.update(cx, |drag, cx| {
                    drag.from = Some((along(event.position), size));
                    cx.notify();
                });
            }
        };
        let follow = {
            let (collapse, folding) = (self.collapse.clone(), self.folding.clone());
            gpui::canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    if !dragging {
                        return;
                    }
                    let moved = state.clone();
                    let preview = folding.clone();
                    let turn = collapse.clone();
                    let put_back = set.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        let Some((at, was)) = moved.read(cx).from.filter(|_| phase.capture()) else {
                            return;
                        };
                        let raw = was + (along(event.position) - at) * sign;
                        if collapsed {
                            let asks = raw > was + px(4.0) && !moved.read(cx).opened;
                            if let Some(turn) = turn.as_ref().filter(|_| asks) {
                                moved.update(cx, |drag, _| drag.opened = true);
                                turn(&false, window, cx);
                                set(raw, window, cx);
                            }
                            return;
                        }
                        let now = turn.is_some() && raw < below;
                        if moved.read(cx).folding != now {
                            moved.update(cx, |drag, _| drag.folding = now);
                            if let Some(preview) = &preview {
                                preview(&now, window, cx);
                            }
                        }
                        set(raw, window, cx);
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                        let drag = *state.read(cx);
                        let Some((_, was)) = drag.from.filter(|_| phase.capture()) else {
                            return;
                        };
                        state.update(cx, |drag, cx| {
                            *drag = Drag::default();
                            cx.notify();
                        });
                        if let Some(collapse) = collapse.as_ref().filter(|_| drag.folding) {
                            // it opens again as it was before the drag
                            put_back(was, window, cx);
                            if let Some(folding) = &folding {
                                folding(&false, window, cx);
                            }
                            collapse(&true, window, cx);
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        };

        let reach = px(-4.0);
        // whole inside a panel its neighbor is drawn after, across the edge of one drawn after it
        let inset = if onward { px(4.0) } else { px(3.0) };
        let bar = div()
            .absolute()
            .bg(line)
            .map(|l| {
                if flat {
                    l.left_0().right_0().h(px(2.0))
                } else {
                    l.top_0().bottom_0().w(px(2.0))
                }
            })
            .map(|l| match side {
                Side::Right => l.right(inset),
                Side::Left => l.left(inset),
                Side::Bottom => l.bottom(inset),
                Side::Top => l.top(inset),
            });
        div()
            .id(self.id.clone())
            .role(Role::Splitter)
            .aria_label(self.label.clone())
            .aria_orientation(if flat {
                Orientation::Horizontal
            } else {
                Orientation::Vertical
            })
            .when(!collapsed, |e| {
                e.aria_numeric_value(f32::from(size) as f64)
                    .aria_min_numeric_value(f32::from(limits.0) as f64)
                    .aria_max_numeric_value(f32::from(limits.1) as f64)
            })
            .track_focus(&focus.handle.clone().tab_stop(self.tab_stop))
            .on_key_down(keys)
            .absolute()
            .map(|e| match side {
                Side::Right => e.top_0().bottom_0().w(px(8.0)).right(reach),
                Side::Left => e.top_0().bottom_0().w(px(8.0)).left(reach),
                Side::Bottom => e.left_0().right_0().h(px(8.0)).bottom(reach),
                Side::Top => e.left_0().right_0().h(px(8.0)).top(reach),
            })
            .when(!self.keys_alone, |e| {
                e.cursor(if flat {
                    CursorStyle::ResizeUpDown
                } else {
                    CursorStyle::ResizeLeftRight
                })
                .on_mouse_down(MouseButton::Left, take)
                .on_hover(move |on, _, cx| {
                    let on = *on;
                    over.update(cx, |over, cx| {
                        *over = on;
                        cx.notify();
                    })
                })
            })
            .when(lit, |e| e.child(bar))
            .child(follow)
            .child(probe(self.label))
    }
}

/// How wide a panel stands and what sets it: held by the app, or its own from `rest`.
pub(crate) fn held_size(
    id: impl Into<ElementId>,
    size: Option<Pixels>,
    rest: Pixels,
    (least, most): (Pixels, Pixels),
    sized: Option<Change<Pixels>>,
    window: &mut Window,
    cx: &mut App,
) -> (Pixels, Change<Pixels>) {
    let own = window.use_keyed_state((id.into(), "size"), cx, |_, _| rest);
    let now = size.unwrap_or(*own.read(cx)).min(most).max(least);
    let set = move |to: &Pixels, window: &mut Window, cx: &mut App| {
        if size.is_none() {
            own.update(cx, |own, cx| {
                *own = *to;
                cx.notify();
            });
        }
        if let Some(sized) = &sized {
            sized(to, window, cx);
        }
    };
    (now, Rc::new(set))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_stays_inside_its_limits_on_whole_pixels() {
        let limits = (px(192.0), px(400.0));
        assert_eq!(held(px(120.0), limits), px(192.0));
        assert_eq!(held(px(255.6), limits), px(256.0));
        assert_eq!(held(px(900.0), limits), px(400.0));
    }
}
