//! Chart (sokkel-design `parts/chart`): rows drawn in one of the kinds. It shows the figures at the
//! pointer, or at the place that the user chose with the arrow keys.

use std::rc::Rc;

use gpui::{
    App, Bounds, CursorStyle, ElementId, HitboxBehavior, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Role, ScrollEvent, SharedString, Window, canvas, div, prelude::*, px,
};
use sokkel_gpui::{
    Align, PaintExt, Place, Side, TextExt, TextRole, Tokens, Weight, attach, col, focus, focus_outline, probe, ring,
    row, tokens,
};

use crate::pen::{Painter, Pos2, Rect, pos2};
use crate::sheet::{Axes, Grip, Sheet, Tip, View};
use crate::spec::{ChartKind, ChartSpec};
use crate::{flows, line_kinds, radial, series, slices, spread_kinds, stacked};

/// What a chart keeps from one frame to the next.
#[derive(Default)]
struct Kept {
    /// Where the pointer is, in the window.
    pointer: Option<Pos2>,
    /// The place the arrow keys are at.
    stop: Option<usize>,
    stops: usize,
    view: Option<View>,
    /// The zoom the view was opened by; another one opens it afresh.
    zoom: Option<crate::Zoom>,
    opened: Vec<String>,
    /// What is dragged, and how far across it was last.
    held: Option<(Grip, f32)>,
    grips: Vec<(Rect, Grip)>,
    press: Option<Vec<String>>,
    tip: Option<(Pos2, Tip)>,
    said: String,
}

/// One kind of chart from the rows of its spec. It has the width of its container, and the default
/// height is 240.
#[derive(IntoElement)]
pub struct Chart {
    id: ElementId,
    kind: ChartKind,
    spec: Rc<ChartSpec>,
    named: SharedString,
    height: Option<Pixels>,
    pub(crate) shared: Option<Axes>,
}

impl Chart {
    pub fn new(id: impl Into<ElementId>, kind: ChartKind, spec: impl Into<Rc<ChartSpec>>) -> Self {
        Self {
            id: id.into(),
            kind,
            spec: spec.into(),
            named: SharedString::default(),
            height: Some(px(240.0)),
            shared: None,
        }
    }

    pub fn height(mut self, height: impl Into<Pixels>) -> Self {
        self.height = Some(height.into());
        self
    }

    /// Makes the chart fill the height of its container, in a column that grows.
    pub fn fill(mut self) -> Self {
        self.height = None;
        self
    }

    /// The accessible name when the spec has no `label`, such as the title of its panel.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.named = name.into();
        self
    }
}

pub(crate) fn draw(s: &Sheet, kind: ChartKind, spec: &ChartSpec) {
    match kind {
        ChartKind::Bar => series::bars(s, spec),
        ChartKind::Line | ChartKind::Area | ChartKind::Step => series::lines(s, spec, kind),
        ChartKind::Pie => slices::slices_chart(s, spec, false),
        ChartKind::Donut => slices::slices_chart(s, spec, true),
        ChartKind::Heatmap => slices::heatmap_chart(s, spec),
        ChartKind::Scatter => slices::scatter_chart(s, spec),
        ChartKind::Histogram => spread_kinds::histogram(s, spec),
        ChartKind::Boxplot => spread_kinds::boxplot(s, spec),
        ChartKind::Waterfall => spread_kinds::waterfall(s, spec),
        ChartKind::Funnel => spread_kinds::funnel(s, spec),
        ChartKind::Bullet => spread_kinds::bullet(s, spec),
        ChartKind::Range => line_kinds::range(s, spec),
        ChartKind::Fan => line_kinds::fan(s, spec),
        ChartKind::Stream => line_kinds::stream(s, spec),
        ChartKind::Dual => line_kinds::dual(s, spec),
        ChartKind::Linked => stacked::linked_chart(s, spec),
        ChartKind::Candlestick => stacked::candlestick_chart(s, spec),
        ChartKind::Radar => radial::radar_chart(s, spec),
        ChartKind::Rose => radial::rose_chart(s, spec),
        ChartKind::Gauge => radial::gauge_chart(s, spec),
        ChartKind::Rings => radial::rings_chart(s, spec),
        ChartKind::Treemap => flows::treemap_chart(s, spec),
        ChartKind::Sunburst => flows::sunburst_chart(s, spec),
        ChartKind::Sankey => flows::sankey_chart(s, spec),
        ChartKind::Calendar => flows::calendar_chart(s, spec),
        ChartKind::Parallel => flows::parallel_chart(s, spec),
    }
}

/// The figures at one place, on every popup's look: the title, then a row each of a swatch, a name
/// and the figure at the end.
fn tooltip(tip: &Tip, t: &Tokens) -> gpui::Div {
    let paint = |piece: &str| t.paint(&format!("chart.base.rest.{piece}"));
    col()
        .min_w(px(144.0))
        .gap(px(4.0))
        .px(px(10.0))
        .py(px(6.0))
        .border_1()
        .rounded(t.radius("surface"))
        .elevation(t, "pop")
        .paint(paint("tooltip"))
        .text_role(t, TextRole::Help)
        .when(!tip.title.is_empty(), |el| {
            el.child(div().weight(t, Weight::Medium).child(tip.title.clone()))
        })
        .children(tip.rows.iter().map(|one| {
            row()
                .gap(px(8.0))
                .when_some(one.color, |el, color| {
                    el.child(div().square(px(10.0)).rounded(t.radius("mini")).bg(color))
                })
                .child(div().paint(paint("tooltipLabel")).child(one.label.clone()))
                .child(
                    div()
                        .ml_auto()
                        .pl(px(8.0))
                        .code_role(t, TextRole::Help)
                        .font_family(t.mono(t.weight(Weight::Medium)))
                        .tabular()
                        .paint(paint("tooltipValue"))
                        .child(one.value.clone()),
                )
        }))
}

impl RenderOnce for Chart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let kept = window.use_keyed_state((self.id.clone(), "chart"), cx, |_, _| Kept::default());
        let focus = focus(self.id.clone(), window, cx);
        let spec = Rc::new(Rc::unwrap_or_clone(self.spec).said(cx));
        let kind = self.kind;
        let label: SharedString = if spec.label.is_empty() {
            self.named
        } else {
            spec.label.clone().into()
        };
        if kept.read(cx).zoom != spec.zoom {
            kept.update(cx, |kept, _| {
                kept.zoom.clone_from(&spec.zoom);
                kept.view = None;
            });
        }
        if !focus.handle.is_focused(window) && kept.read(cx).stop.is_some() {
            kept.update(cx, |kept, _| kept.stop = None);
        }
        let (tip, said) = {
            let kept = kept.read(cx);
            (kept.tip.clone(), SharedString::from(kept.said.clone()))
        };
        let popup = {
            let t = t.clone();
            tip.map(|(at, tip)| {
                let place = Place::new(Side::Right, Align::Start).gap(px(12.0));
                attach(div().size(px(1.0)))
                    .place(place)
                    .popup(move |_, _, _| tooltip(&tip, &t))
                    .map(|popup| div().absolute().left(px(at.x)).top(px(at.y)).child(popup))
            })
        };
        let keys = kept.clone();
        div()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .map(|el| match self.height {
                Some(height) => el.h(height).flex_none(),
                None => el.flex_1().min_h_0(),
            })
            .rounded(t.radius("md"))
            .track_focus(&focus.handle.clone().tab_stop(true))
            .role(Role::Image)
            .aria_label(label.clone())
            .when(!said.is_empty(), |el| el.aria_value(said))
            .on_key_down(move |event, window, cx| {
                if key(event, &keys, cx) {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            })
            .child(plot(kind, spec, self.shared, t.clone(), kept))
            .children(popup)
            .child(probe(label))
            .when(focus.visible, |el| {
                el.child(ring(focus_outline(&t), t.radius("md"), px(0.0)))
            })
    }
}

/// The arrows, Home and End step from figure to figure, Escape leaves them; in a chart that zooms
/// Page Up and Page Down move the part in view, plus and minus change how much it holds; Enter and
/// Space open the group stepped to, as a press on it does.
fn key(event: &KeyDownEvent, kept: &gpui::Entity<Kept>, cx: &mut App) -> bool {
    let stroke = &event.keystroke;
    if stroke.modifiers.control || stroke.modifiers.platform || stroke.modifiers.alt {
        return false;
    }
    kept.update(cx, |kept, cx| {
        let last = kept.stops.saturating_sub(1);
        let step = |by: isize| match kept.stop {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by > 0 => 0,
            None => last,
        };
        let span = |view: View| view.to - view.from;
        match stroke.key.as_str() {
            _ if kept.stops == 0 => return false,
            "right" | "down" => kept.stop = Some(step(1)),
            "left" | "up" => kept.stop = Some(step(-1)),
            "home" => kept.stop = Some(0),
            "end" => kept.stop = Some(last),
            "escape" if kept.stop.is_some() => kept.stop = None,
            "enter" | "space" if kept.stop.is_some() && kept.press.is_some() => {
                kept.opened = kept.press.take().unwrap_or_default();
            }
            "pagedown" if kept.view.is_some() => kept.view = kept.view.map(|view| view.moved(span(view))),
            "pageup" if kept.view.is_some() => kept.view = kept.view.map(|view| view.moved(-span(view))),
            "+" | "=" if kept.view.is_some() => kept.view = kept.view.map(|view| view.zoomed(1.5, 0.5)),
            "-" if kept.view.is_some() => kept.view = kept.view.map(|view| view.zoomed(1.0 / 1.5, 0.5)),
            _ => return false,
        }
        kept.pointer = None;
        cx.notify();
        true
    })
}

fn plot(
    kind: ChartKind,
    spec: Rc<ChartSpec>,
    shared: Option<Axes>,
    t: Rc<Tokens>,
    kept: gpui::Entity<Kept>,
) -> impl IntoElement {
    let painting = kept.clone();
    canvas(
        move |bounds, window, cx| {
            let painter = lay(kind, &spec, shared, &t, bounds, &kept, window, cx);
            (painter, window.insert_hitbox(bounds, HitboxBehavior::Normal))
        },
        move |bounds, (painter, hitbox), window, cx| {
            painter.paint(window, cx);
            let kept = painting;
            let over = {
                let kept = kept.read(cx);
                let grip = kept.pointer.and_then(|at| grip_at(&kept.grips, at));
                match kept.held.map(|(grip, _)| grip).or(grip) {
                    Some(Grip::End { .. }) => Some(CursorStyle::ResizeLeftRight),
                    Some(Grip::Pan(per)) if per > 0.0 => Some(CursorStyle::OpenHand),
                    _ => kept.press.as_ref().map(|_| CursorStyle::PointingHand),
                }
            };
            if let Some(style) = over {
                window.set_cursor_style(style, &hitbox);
            }
            listen(bounds, &hitbox, &kept, window);
        },
    )
    .absolute()
    .inset_0()
}

fn grip_at(grips: &[(Rect, Grip)], at: Pos2) -> Option<Grip> {
    grips
        .iter()
        .rev()
        .find(|(over, _)| over.contains(at))
        .map(|(_, grip)| *grip)
}

/// Draws the chart onto a pen, and keeps what it says of the place under the pointer or the keys.
fn lay(
    kind: ChartKind,
    spec: &ChartSpec,
    shared: Option<Axes>,
    t: &Tokens,
    bounds: Bounds<Pixels>,
    kept: &gpui::Entity<Kept>,
    window: &mut Window,
    cx: &mut App,
) -> Painter {
    let rect = Rect::from(bounds);
    let state = kept.read(cx);
    let sheet = |pointer: Option<Pos2>| {
        let mut sheet = Sheet::new(t, Painter::new(window), rect, pointer);
        sheet.opened = &state.opened;
        sheet.held = state.held.map(|(grip, _)| grip);
        sheet.view.set(state.view);
        sheet.shared = shared;
        draw(&sheet, kind, spec);
        sheet
    };
    let mut drawn = sheet(state.pointer);
    let mut at = state.pointer;
    let mut stop = state.stop;
    if let Some(index) = stop {
        // the stops are known once the chart is drawn, so it is drawn again at the one asked for
        let stops = drawn.stops.take();
        stop = stops.len().checked_sub(1).map(|last| index.min(last));
        at = stop.map(|index| stops[index]);
        drawn = sheet(at);
    }
    let tip = drawn.tip.take();
    let said = tip.as_ref().map_or_else(|| drawn.said.take(), Tip::said);
    let tip = at
        .zip(tip)
        .map(|(at, tip)| (pos2(at.x - rect.left(), at.y - rect.top()), tip));
    let (stops, view, grips, press) = (
        drawn.stops.take().len(),
        drawn.view.get(),
        drawn.grips.take(),
        drawn.press.take(),
    );
    let painter = drawn.painter;
    let entity = kept.clone();
    let changed = kept.update(cx, |kept, _| {
        let changed = kept.tip != tip || kept.said != said;
        kept.stop = stop;
        kept.stops = stops;
        kept.view = view;
        kept.grips = grips;
        kept.press = press;
        kept.tip = tip;
        kept.said = said;
        changed
    });
    if changed {
        // the tooltip and what is read out are elements of the next frame
        window.defer(cx, move |_, cx| entity.update(cx, |_, cx| cx.notify()));
    }
    painter
}

fn listen(bounds: Bounds<Pixels>, hitbox: &gpui::Hitbox, kept: &gpui::Entity<Kept>, window: &mut Window) {
    let (moving, over) = (kept.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if !phase.bubble() {
            return;
        }
        let at = over.is_hovered(window).then(|| Pos2::from(event.position));
        moving.update(cx, |kept, cx| {
            if let Some((grip, last)) = kept.held {
                let x = f32::from(event.position.x);
                kept.view = kept.view.map(|view| match grip {
                    Grip::Pan(per) => view.moved(f64::from(x - last) * per),
                    Grip::End { end, left, per } => view.end_at(end, f64::from(x - left) * per),
                });
                kept.held = Some((grip, x));
                kept.pointer = at;
                cx.notify();
            } else if kept.pointer != at {
                if at.is_some() {
                    kept.stop = None;
                }
                kept.pointer = at;
                cx.notify();
            }
        });
    });
    let (down, over) = (kept.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if !phase.bubble() || event.button != MouseButton::Left || !over.is_hovered(window) {
            return;
        }
        let at = Pos2::from(event.position);
        down.update(cx, |kept, cx| {
            if let Some(grip) = grip_at(&kept.grips, at) {
                kept.held = Some((grip, at.x));
                window.capture_pointer(over.id);
                cx.notify();
            } else if let Some(opened) = kept.press.take() {
                kept.opened = opened;
                cx.notify();
            }
        });
    });
    let up = kept.clone();
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase.capture() && up.read(cx).held.is_some() {
            up.update(cx, |kept, cx| {
                kept.held = None;
                cx.notify();
            });
        }
    });
    let (wheel, over) = (kept.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        let zooms = event.modifiers.control || event.modifiers.platform;
        if !phase.bubble() || !zooms || !over.is_hovered(window) || wheel.read(cx).view.is_none() {
            return;
        }
        let by = f64::from(f32::from(event.delta.pixel_delta(px(16.0)).y) / 200.0).exp();
        let anchor = f64::from((event.position.x - bounds.left()) / bounds.size.width);
        wheel.update(cx, |kept, cx| {
            kept.view = kept.view.map(|view| view.zoomed(by, anchor));
            cx.notify();
        });
        cx.stop_propagation();
    });
}
