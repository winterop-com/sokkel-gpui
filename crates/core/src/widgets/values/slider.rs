//! Slider field (sokkel-design `parts/slider-field`): only the slider, and a setting on a slider. The setting shows its
//! value as text, or in a box where the user types.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ElementId, Hsla, KeyDownEvent, Pixels, Role, SharedString, Window, div, prelude::*, px,
    relative,
};

use super::{
    checkbox::title,
    drag::{DragAt, DragPhase, drag_area},
    entry::{Change, Typed},
    number_field::{NumberField, key_steps, read_number, step_number, write_number},
};
use crate::widgets::field::explain;
use crate::{ControlSize, PaintExt, TextExt, TextRole, col, focus, focus_outline, probe, ring, row, tokens};

/// Only the slider, with `label` as its name.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    label: SharedString,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    disabled: bool,
    fill: Option<Hsla>,
    dress: Option<(AnyElement, AnyElement)>,
    written: Option<SharedString>,
    change: Option<Change<f64>>,
}

impl Slider {
    /// A slider from 0 to 100 with a step of 1.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: 0.0,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            disabled: false,
            fill: None,
            dress: None,
            written: None,
            change: None,
        }
    }

    pub fn value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    pub fn min(mut self, min: f64) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f64) -> Self {
        self.max = max;
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The color of the part before the thumb, in place of the primary color.
    pub fn fill(mut self, color: Hsla) -> Self {
        self.fill = Some(color);
        self
    }

    /// A track of its own, and the face of its round thumb, then 16 across.
    pub(crate) fn dress(mut self, track: impl IntoElement, thumb: impl IntoElement) -> Self {
        self.dress = Some((track.into_any_element(), thumb.into_any_element()));
        self
    }

    /// The value for a screen reader, such as `1.5 times`.
    pub fn written(mut self, words: impl Into<SharedString>) -> Self {
        self.written = Some(words.into());
        self
    }

    pub fn on_change(mut self, change: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// The value on the grid of steps nearest `share` of the way from `min` to `max`.
pub(crate) fn value_at(share: f64, min: f64, max: f64, step: f64) -> f64 {
    let steps = ((max - min) * share / step).round();
    // a step of none lands on the grid's own decimals
    let on_grid = step_number(Some(min + steps * step), 0.0, step, Some(min), Some(max));
    if share >= 1.0 { max } else { on_grid }
}

/// Where the thumb's center stands `share` of the way along `track`: from half of it inside one end
/// to as far inside the other.
fn thumb_center(track: Bounds<Pixels>, thumb: Pixels, share: f32) -> Pixels {
    track.left() + thumb / 2.0 + (track.size.width - thumb) * share
}

/// How far along `track` a thumb with its center at `x` stands, 0 to 1.
fn thumb_share(x: Pixels, track: Bounds<Pixels>, thumb: Pixels) -> f32 {
    let room = track.size.width - thumb;
    if room <= px(0.0) {
        return 0.0;
    }
    ((x - track.left() - thumb / 2.0) / room).clamp(0.0, 1.0)
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        let (min, max, step, value) = (self.min, self.max, self.step, self.value);
        let share = if max > min {
            ((value - min) / (max - min)).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let tell = self.change.filter(|_| !self.disabled).map(|change| {
            move |next: f64, window: &mut Window, cx: &mut App| {
                if next != value {
                    change(&next, window, cx);
                }
            }
        });
        let keys = tell.clone().map(|tell| {
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let next = match event.keystroke.key.as_str() {
                    "home" => min,
                    "end" => max,
                    key => {
                        let by = match key {
                            "left" => Some(-1.0),
                            "right" => Some(1.0),
                            _ => key_steps(event),
                        };
                        let Some(by) = by else { return };
                        step_number(Some(value), by, step, Some(min), Some(max))
                    }
                };
                cx.stop_propagation();
                tell(next, window, cx);
            }
        });
        let thumb = px(if self.dress.is_some() { 16.0 } else { 12.0 });
        // how far from its center the thumb was taken
        let grab = window.use_keyed_state((self.id.clone(), "grab"), cx, |_, _| px(0.0));
        let drag = tell.map(|tell| {
            let handle = own.handle.clone();
            drag_area((self.id.clone(), "drag"), window, cx, move |at: &DragAt, window, cx| {
                let mut taken = false;
                if at.phase == DragPhase::Start {
                    window.focus(&handle, cx);
                    window.prevent_default();
                    let off = at.position.x - thumb_center(at.bounds, thumb, share);
                    taken = off.abs() <= thumb / 2.0;
                    grab.update(cx, |grab, _| *grab = if taken { off } else { px(0.0) });
                }
                if at.phase != DragPhase::End && !taken {
                    let share = thumb_share(at.position.x - *grab.read(cx), at.bounds, thumb);
                    tell(value_at(f64::from(share), min, max, step), window, cx);
                }
            })
            // a press beside the track counts
            .top(px(-8.0))
            .bottom(px(-8.0))
        });
        let (track, face) = self.dress.unwrap_or_else(|| {
            let track = div()
                .w_full()
                .h(px(4.0))
                .rounded_full()
                .paint(t.paint("slider-field.base.rest.slider"))
                .child(
                    div()
                        .h_full()
                        .w(relative(share))
                        .rounded_full()
                        .bg(self.fill.unwrap_or(t.color("primary"))),
                );
            let face = div()
                .size_full()
                .rounded_full()
                .border_1()
                .border_color(t.color("ring"))
                .bg(t.color("on-shade"));
            (track.into_any_element(), face.into_any_element())
        });
        div()
            .id(self.id.clone())
            .role(Role::Slider)
            .key_context("Slider")
            .aria_label(self.label.clone())
            .aria_numeric_value(value)
            .aria_min_numeric_value(min)
            .aria_max_numeric_value(max)
            .when_some(self.written, |s, words| s.aria_value(words))
            .relative()
            .flex()
            .items_center()
            .w_full()
            .h(thumb)
            .when(!self.disabled, |s| {
                s.track_focus(&own.handle.clone().tab_stop(true)).cursor_pointer()
            })
            .when(self.disabled, |s| {
                s.opacity(t.number("disabled-opacity")).cursor_not_allowed()
            })
            .when_some(keys, |s, keys| s.on_key_down(keys))
            .child(track)
            .child(
                // the thumb's center runs from half of it inside one end to as far inside the other
                div().absolute().top_0().left_0().right(thumb).h_full().child(
                    div()
                        .absolute()
                        .left(relative(share))
                        .square(thumb)
                        .child(face)
                        .when(own.visible, |d| d.child(ring(focus_outline(&t), thumb / 2.0, px(0.0)))),
                ),
            )
            .children(drag)
            .child(probe(self.label))
    }
}

/// A number that the user sets on a slider, with its value beside it.
#[derive(IntoElement)]
pub struct SliderField {
    slider: Slider,
    reason: Option<SharedString>,
    unit: Option<SharedString>,
    help: Option<SharedString>,
    inline: bool,
    editable: bool,
    size: ControlSize,
    write: Rc<dyn Fn(f64) -> String>,
}

impl SliderField {
    /// A slider from 0 to 100 with a step of 1.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            slider: Slider::new(id, label),
            reason: None,
            unit: None,
            help: None,
            inline: false,
            editable: false,
            size: ControlSize::Md,
            write: Rc::new(write_number),
        }
    }

    pub fn value(mut self, value: f64) -> Self {
        self.slider.value = value;
        self
    }

    pub fn min(mut self, min: f64) -> Self {
        self.slider.min = min;
        self
    }

    pub fn max(mut self, max: f64) -> Self {
        self.slider.max = max;
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        self.slider.step = step;
        self
    }

    /// The unit after the value: `ms`, `px`.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// The text of the value, such as with one decimal. With [`SliderField::editable`], it must be a plain number,
    /// because the box reads it back.
    pub fn format(mut self, write: impl Fn(f64) -> String + 'static) -> Self {
        self.write = Rc::new(write);
        self
    }

    /// A sentence below the slider. It does not show with [`SliderField::inline`].
    pub fn help(mut self, words: impl Into<SharedString>) -> Self {
        self.help = Some(words.into());
        self
    }

    /// Puts the value beside the slider and shows no label, for a row that already shows the label.
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }

    /// Shows the value in a number box where the user can type.
    pub fn editable(mut self) -> Self {
        self.editable = true;
        self
    }

    /// The size of the number box.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.slider.disabled = disabled;
        self
    }

    /// Why the user cannot move the slider now, in a tooltip. Tab still reaches the slider.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.slider = self.slider.on_change(change);
        self
    }
}

impl RenderOnce for SliderField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut slider = self.slider;
        slider.disabled |= self.reason.is_some();
        let id = slider.id.clone();
        let (value, min, max) = (slider.value, slider.min, slider.max);
        let words: SharedString = match &self.unit {
            Some(unit) => format!("{} {unit}", (self.write)(value)).into(),
            None => (self.write)(value).into(),
        };
        let label = slider.label.clone();
        let written = if self.editable {
            use crate::Fielded as _;
            let change = slider.change.clone();
            let write = self.write.clone();
            let field = NumberField::new((slider.id.clone(), "value"), label.clone())
                .bare()
                .size(self.size)
                .value(value)
                .min(min)
                .max(max)
                .step(slider.step)
                .format(move |value| write(value), read_number)
                .disabled(slider.disabled)
                .when_some(self.unit, |f, unit| f.suffix(unit))
                .on_change(move |next, window, cx| {
                    if let Some((next, change)) = next.zip(change.as_ref()) {
                        change(&next.clamp(min, max), window, cx);
                    }
                });
            let width = if self.size == ControlSize::Md { 96.0 } else { 64.0 };
            div().flex_none().w(px(width)).child(field)
        } else {
            div()
                .flex_none()
                .code_role(&t, TextRole::Xs)
                .tabular()
                .paint(t.paint("slider-field.base.rest.value"))
                .when(self.inline, |w| w.w(px(64.0)).text_right())
                .child(words.clone())
        };
        let slider = slider.written(words);
        if self.inline {
            let line = row()
                .w_full()
                .min_w_0()
                .gap(px(if self.editable { 8.0 } else { 12.0 }))
                .child(div().flex_1().min_w(px(80.0)).child(slider))
                .child(written);
            return explain((&id, &label), self.reason, line, window, cx);
        }
        let field = col()
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .child(
                row()
                    .justify_between()
                    .gap(px(12.0))
                    .when(!self.editable, |l| l.items_baseline())
                    .child(title(&t, label.clone()).min_w_0())
                    .child(written),
            )
            .child(slider)
            .children(self.help.map(|words| {
                div()
                    .text_role(&t, TextRole::Xs)
                    .text_color(t.color("muted-foreground"))
                    .child(words)
            }));
        explain((&id, &label), self.reason, field, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_stands_where_its_center_reads_the_same_share() {
        let track = Bounds::new(gpui::point(px(20.0), px(0.0)), gpui::size(px(200.0), px(12.0)));
        for share in [0.0, 0.25, 1.0] {
            let center = thumb_center(track, px(12.0), share);
            assert!((thumb_share(center, track, px(12.0)) - share).abs() < 0.001);
        }
        assert_eq!(thumb_share(px(20.0), track, px(12.0)), 0.0, "the track's own end");
        assert_eq!(thumb_share(px(500.0), track, px(12.0)), 1.0);
    }

    #[test]
    fn a_press_lands_on_the_nearest_step() {
        assert_eq!(value_at(0.5, 0.0, 10.0, 1.0), 5.0);
        assert_eq!(value_at(0.32, 0.0, 1.0, 0.1), 0.3);
        assert_eq!(value_at(0.0, -5.0, 5.0, 2.0), -5.0);
        // the end is reached also where no step falls on it
        assert_eq!(value_at(1.0, 0.0, 10.0, 4.0), 10.0);
    }
}
