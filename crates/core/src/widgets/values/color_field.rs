//! Color field (sokkel-design `parts/color-field`): a color that the user types, or picks by saturation and brightness,
//! hue, alpha and swatches.

use std::rc::Rc;

use gpui::{
    App, Background, Div, ElementId, Hsla, KeyDownEvent, MouseButton, Pixels, Role, SharedString, TextAlign, Window,
    checkerboard, div, hsla, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use gpui_base::input::InputAccessibility;

use super::{
    color_value::{Hsv, alpha_of, from_hsv, read_color, read_color_alpha, to_hsv, with_alpha, with_kept},
    drag::{DragAt, DragPhase, drag_area},
    entry::{Change, Typed, TypedField, Ways, entry},
    line::input_or_text,
    number_field::{key_steps, read_number, write_number},
    slider::Slider,
};
use crate::widgets::forms::hold_open;
use crate::{
    Field, Fielded, Issue, PaintExt, TextExt, Tokens, Tooltip, col, focus, focus_outline, parse_hex, phrase,
    popover_state, popup_surface, probe, ring, row, style_input, tokens, word,
};

const BLACK: &str = "#000000";

/// A color to pick with one press, and its name.
#[derive(Clone, Debug)]
pub struct ColorSwatch {
    pub value: SharedString,
    pub name: SharedString,
}

impl ColorSwatch {
    pub fn new(value: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            name: name.into(),
        }
    }
}

/// `color` over a checkerboard of 4 squares, which shows through where the color is clear.
fn over_checker(color: impl Into<Background>, radius: Pixels, t: &Tokens, window: &Window) -> Div {
    // a pattern is measured in the screen's own pixels
    let side = 4.0 * window.scale_factor();
    let layer = |ground: Background| div().absolute().inset_0().rounded(radius).bg(ground);
    div()
        .relative()
        .size_full()
        .rounded(radius)
        .bg(t.color("background"))
        .child(layer(checkerboard(t.color("border-strong"), side)))
        .child(layer(color.into()))
}

/// What marks a place in the picker: a dot of `side` around `face`, edged in the ground's color and
/// ringed so it shows on any color.
fn mark(side: Pixels, face: impl IntoElement, t: &Tokens) -> Div {
    div()
        .relative()
        .square(side)
        .rounded_full()
        .elevation(t, "surface")
        .bg(t.color("background"))
        .p(px(2.0))
        .child(face)
        .child(
            div()
                .absolute()
                .inset(px(-1.0))
                .rounded_full()
                .border_1()
                .border_color(t.color_at("foreground", 0.4)),
        )
}

fn dot(color: Hsla) -> Div {
    div().size_full().rounded_full().bg(color)
}

fn pure(hue: f32) -> Hsla {
    hsla(hue / 360.0, 1.0, 0.5, 1.0)
}

/// A color picker. It has a plane with saturation across and brightness up, a hue strip, an alpha strip with
/// [`ColorPicker::alpha`], and swatches.
#[derive(IntoElement)]
pub struct ColorPicker {
    id: ElementId,
    value: SharedString,
    alpha: bool,
    swatches: Vec<ColorSwatch>,
    change: Option<Change<SharedString>>,
}

impl ColorPicker {
    /// `value` is `#rrggbb`, or `#rrggbbaa` with [`ColorPicker::alpha`]. If it is not a color, the picker uses black.
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            alpha: false,
            swatches: Vec::new(),
            change: None,
        }
    }

    pub fn alpha(mut self, alpha: bool) -> Self {
        self.alpha = alpha;
        self
    }

    pub fn swatches(mut self, swatches: impl IntoIterator<Item = ColorSwatch>) -> Self {
        self.swatches = swatches.into_iter().collect();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

fn read(text: &str, alpha: bool) -> Option<String> {
    let color = read_color_alpha(text)?;
    Some(if alpha { color } else { color[..7].to_owned() })
}

/// The color `text` names; nothing is drawn for one that names none.
fn paint_of(text: &str) -> Hsla {
    let color = read_color_alpha(text).and_then(|color| parse_hex(&color));
    color.unwrap_or(gpui::transparent_black())
}

impl RenderOnce for ColorPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id;
        let with = self.alpha;
        let value = read(&self.value, with);
        let current = value.clone().unwrap_or_else(|| BLACK.to_owned());
        let opacity = alpha_of(&current);
        let kept = window.use_keyed_state((id.clone(), "kept"), cx, |_, _| to_hsv(&current));
        let shown = {
            let kept = *kept.read(cx);
            // a hex holds fewer hues than the strip has places, and a gray none
            if from_hsv(kept) == current[..7] {
                kept
            } else {
                with_kept(to_hsv(&current), kept)
            }
        };
        let change = self.change;
        let pick = move |next: Hsv, opacity: f32, window: &mut Window, cx: &mut App| {
            kept.update(cx, |kept, cx| {
                *kept = next;
                cx.notify();
            });
            if let Some(change) = &change {
                let hex = from_hsv(next);
                let hex = if with { with_alpha(&hex, opacity) } else { hex };
                change(&hex.into(), window, cx);
            }
        };

        let radius = t.radius("control");
        let own = focus((id.clone(), "area"), window, cx);
        let drag = {
            let (pick, handle) = (pick.clone(), own.handle.clone());
            drag_area((id.clone(), "drag"), window, cx, move |at: &DragAt, window, cx| {
                if at.phase == DragPhase::Start {
                    window.focus(&handle, cx);
                    window.prevent_default();
                }
                if at.phase != DragPhase::End {
                    let (s, down) = at.share();
                    pick(
                        Hsv {
                            s,
                            v: 1.0 - down,
                            ..shown
                        },
                        opacity,
                        window,
                        cx,
                    );
                }
            })
        };
        let keys = {
            let pick = pick.clone();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let step = if event.keystroke.modifiers.shift { 0.1 } else { 0.01 };
                let (s, v) = match event.keystroke.key.as_str() {
                    "left" => (-step, 0.0),
                    "right" => (step, 0.0),
                    "up" => (0.0, step),
                    "down" => (0.0, -step),
                    _ => return,
                };
                cx.stop_propagation();
                let next = Hsv {
                    s: (shown.s + s).clamp(0.0, 1.0),
                    v: (shown.v + v).clamp(0.0, 1.0),
                    ..shown
                };
                pick(next, opacity, window, cx);
            }
        };
        let percent = |part: f32| f64::from((part * 100.0).round());
        let said = phrase(
            cx,
            "colorPicker.areaValue",
            &[
                ("saturation", percent(shown.s).into()),
                ("brightness", percent(shown.v).into()),
            ],
        );
        let across =
            |from: Hsla, to: Hsla| linear_gradient(90.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0));
        let black = linear_gradient(
            0.0,
            linear_color_stop(gpui::black(), 0.0),
            linear_color_stop(gpui::transparent_black(), 1.0),
        );
        let solid = paint_of(&from_hsv(shown));
        let color = solid.opacity(opacity);
        let area_name = word(cx, "colorPicker.area");
        let area = div()
            .id((id.clone(), "area"))
            .role(Role::Slider)
            .key_context("Slider")
            .aria_label(area_name.clone())
            .aria_value(said)
            .track_focus(&own.handle.clone().tab_stop(true))
            .on_key_down(keys)
            .relative()
            .w_full()
            .h(px(144.0))
            .rounded(radius)
            .cursor_crosshair()
            .bg(across(gpui::white(), pure(shown.h)))
            .child(div().absolute().inset_0().rounded(radius).bg(black))
            .child(
                div()
                    .absolute()
                    .left(relative(shown.s))
                    .top(relative(1.0 - shown.v))
                    .ml(px(-7.0))
                    .mt(px(-7.0))
                    .child(mark(px(14.0), dot(solid), &t)),
            )
            .child(drag)
            .when(own.visible, |a| a.child(ring(focus_outline(&t), radius, px(0.0))))
            .child(probe(area_name));

        // a gradient has two stops: the hues around the circle are six of them end to end
        let hues = (0..6).map(|sixth| {
            let hue = |at: i32| pure(at as f32 * 60.0);
            div()
                .flex_1()
                .h_full()
                .when(sixth == 0, |d| d.rounded_l_full())
                .when(sixth == 5, |d| d.rounded_r_full())
                .bg(across(hue(sixth), hue(sixth + 1)))
        });
        let strip = || div().w_full().h(px(12.0)).flex();
        let hue = {
            let pick = pick.clone();
            Slider::new((id.clone(), "hue"), word(cx, "colorPicker.hue"))
                .value(f64::from(shown.h.round()))
                .max(359.0)
                .dress(strip().children(hues), mark(px(16.0), dot(pure(shown.h)), &t))
                .on_change(move |hue, window, cx| {
                    pick(
                        Hsv {
                            h: *hue as f32,
                            ..shown
                        },
                        opacity,
                        window,
                        cx,
                    )
                })
        };
        let alpha = with.then(|| {
            let pick = pick.clone();
            let share = percent(opacity);
            let clear = across(solid.opacity(0.0), solid);
            Slider::new((id.clone(), "alpha"), word(cx, "colorPicker.alpha"))
                .value(share)
                .written(format!("{share}%"))
                .dress(
                    strip().child(over_checker(clear, px(6.0), &t, window)),
                    mark(px(16.0), over_checker(color, px(6.0), &t, window), &t),
                )
                .on_change(move |share, window, cx| pick(shown, *share as f32 / 100.0, window, cx))
        });

        let mut swatches = Vec::with_capacity(self.swatches.len());
        for (at, swatch) in self.swatches.into_iter().enumerate() {
            let Some(hex) = read(&swatch.value, with) else {
                continue;
            };
            let chosen = value.as_ref() == Some(&hex);
            let own_id = ElementId::from((id.clone(), format!("swatch-{at}")));
            let own = focus(own_id.clone(), window, cx);
            let edge = |inset: f32, width: f32, color: Hsla| {
                div()
                    .absolute()
                    .inset(px(inset))
                    .rounded((radius - px(inset)).max(px(0.0)))
                    .border(px(width))
                    .border_color(color)
            };
            let pick = pick.clone();
            let (next, opacity) = (to_hsv(&hex), alpha_of(&hex));
            let square = div()
                .id(own_id.clone())
                .role(Role::Button)
                .aria_label(swatch.name.clone())
                .aria_toggled(chosen.into())
                .track_focus(&own.handle.clone().tab_stop(true))
                .relative()
                .w_full()
                .aspect_square()
                .rounded(radius)
                .cursor_pointer()
                .bg(paint_of(&hex))
                .on_click(move |_, window, cx| pick(next, opacity, window, cx))
                .child(edge(0.0, 1.0, t.color_at("foreground", 0.15)))
                .when(chosen, |s| {
                    s.child(edge(-4.0, 2.0, t.color("foreground")))
                        .child(edge(-2.0, 2.0, t.color("popover")))
                })
                .when(own.visible, |s| s.child(ring(focus_outline(&t), radius, px(0.0))))
                .child(probe(swatch.name.clone()));
            swatches.push(Tooltip::new(swatch.name).on((own_id, "name"), own.visible, square, window, cx));
        }
        col()
            .w(px(224.0))
            .gap(px(12.0))
            .child(area)
            .child(hue)
            .children(alpha)
            .when(!swatches.is_empty(), |c| {
                c.child(
                    div()
                        .id((id, "swatches"))
                        .role(Role::Group)
                        .aria_label(word(cx, "colorPicker.swatches"))
                        .grid()
                        .grid_cols(8)
                        .gap(px(6.0))
                        .children(swatches),
                )
            })
    }
}

/// The alpha of the color typed beside it, as a whole percent.
#[derive(IntoElement)]
struct AlphaPercent {
    id: ElementId,
    value: Option<f32>,
    change: Rc<dyn Fn(f32, &mut Window, &mut App)>,
}

impl RenderOnce for AlphaPercent {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let change = self.change;
        let ways = Ways {
            read: Rc::new(|text: &str| {
                read_number(text.strip_suffix('%').unwrap_or(text)).filter(|share| (0.0..=100.0).contains(share))
            }),
            write: Rc::new(|share| write_number(*share)),
            change: Some(Rc::new(
                move |share: &Option<f64>, window: &mut Window, cx: &mut App| {
                    if let Some(share) = share {
                        change(*share as f32 / 100.0, window, cx);
                    }
                },
            )),
            keep: true,
        };
        let value = self.value.map(|alpha| f64::from((alpha * 100.0).round()));
        let entry = entry(self.id.clone(), value, ways, false, window, cx);
        let input = entry.read(cx).input().clone();
        let ink = t.paint("text-field.base.rest.control");
        style_input(&input, ink, &t, cx);
        let name = word(cx, "colorPicker.alpha");
        input.update(cx, |state, cx| {
            state.set_disabled(value.is_none(), cx);
            state.set_text_align(TextAlign::Right, cx);
            state.set_accessibility(InputAccessibility::new(Some(Role::TextInput)).with_label(Some(name.clone())));
        });
        let keys = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let Some((steps, share)) = key_steps(event).zip(entry.read(cx).value().copied()) else {
                return;
            };
            cx.stop_propagation();
            entry.update(cx, |entry, cx| {
                entry.set(Some((share + steps).clamp(0.0, 100.0)), window, cx)
            });
        };
        row()
            .relative()
            .flex_none()
            .h_full()
            .pl(px(6.0))
            .pr(px(2.0))
            .border_l_1()
            .border_color(t.color("input"))
            .tabular()
            .text_color(t.color("muted-foreground"))
            .on_key_down(keys)
            // a press here is not one on the hex
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .w(px(26.0))
                    .text_color(t.color("foreground"))
                    .text_right()
                    .child(input_or_text(&input, &name, value.is_none(), ink, &t, cx)),
            )
            .child("%")
            .child(probe(name))
    }
}

/// A color that the user picks, or types as `#rrggbb`, `#rgb` or `rgb(r, g, b)`. Its value is `#rrggbb`, or `#rrggbbaa`
/// with [`ColorField::alpha`].
#[derive(IntoElement)]
pub struct ColorField {
    inner: TypedField<SharedString>,
    alpha: bool,
    swatches: Vec<ColorSwatch>,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
}

impl ColorField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let inner = TypedField::new(
            id,
            label,
            "colorField",
            |text| read_color(text).map(SharedString::from),
            |color: &SharedString| color.to_string(),
            |_, _| false,
        );
        Self {
            inner: inner.clear().placeholder("#rrggbb").unreadable(|_, cx| {
                Issue::critical(word(cx, "colorField.unreadable")).detail(word(cx, "colorField.example"))
            }),
            alpha: false,
            swatches: Vec::new(),
            open: None,
            default_open: false,
            open_change: None,
        }
    }

    /// Adds the alpha to the color. The user types it as a percent beside the hex, or picks it on a strip.
    pub fn alpha(mut self) -> Self {
        self.alpha = true;
        self
    }

    /// Colors to pick with one press.
    pub fn swatches(mut self, swatches: impl IntoIterator<Item = ColorSwatch>) -> Self {
        self.swatches = swatches.into_iter().collect();
        self
    }

    /// Whether the picker is open, when the app controls it. Use it together with [`ColorField::on_open_change`].
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }
}

impl Fielded for ColorField {
    fn field_mut(&mut self) -> &mut Field {
        self.inner.field_mut()
    }
}

impl Typed for ColorField {
    type Value = SharedString;

    fn typed_mut(&mut self) -> &mut TypedField<SharedString> {
        &mut self.inner
    }
}

impl RenderOnce for ColorField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut inner = self.inner;
        let with = self.alpha;
        let id = inner.field.id.clone();
        let picker = popover_state((id.clone(), "picker"), window, cx);
        hold_open(&picker, &id, self.open, self.open_change, window, cx);
        inner.held = Some(picker);
        let ground = paint_of(inner.value.as_deref().unwrap_or_default());
        if with {
            let kept = inner.value.as_ref().and_then(|value| read(value, true));
            let kept = kept.map_or(1.0, |color| alpha_of(&color));
            inner.read = Rc::new(move |text| {
                let plain = read_color(text).map(|hex| with_alpha(&hex, kept));
                plain.or_else(|| read_color_alpha(text)).map(SharedString::from)
            });
            // a value that is no color stands as its text, said to be wrong
            inner.write = Rc::new(|color| read(color, false).unwrap_or_else(|| color.to_string()));
            let id = ElementId::from((id.clone(), "percent"));
            inner = inner.end(move |entry, _, cx| {
                let value = entry
                    .read(cx)
                    .value()
                    .and_then(|color| read(color, true))
                    .map(|color| alpha_of(&color));
                let entry = entry.clone();
                AlphaPercent {
                    id,
                    value,
                    change: Rc::new(move |alpha, window, cx| {
                        entry.update(cx, |entry, cx| {
                            if let Some(color) = entry
                                .value()
                                .and_then(|color| read(color, false))
                                .map(|color| with_alpha(&color, alpha))
                            {
                                entry.set(Some(color.into()), window, cx);
                            }
                        })
                    }),
                }
            });
        }
        let radius = t.radius("mini");
        let face = if with {
            over_checker(ground, radius, &t, window)
        } else {
            div().relative().size_full().rounded(radius).bg(ground)
        };
        let face = div().square(px(16.0)).child(
            face.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .border_1()
                    .border_color(t.color_at("foreground", 0.2)),
            ),
        );
        let swatches = self.swatches;
        inner.picker(
            word(cx, "colorField.pick"),
            face,
            self.default_open,
            move |entry, _, _, _, cx| {
                let value = entry.read(cx).value().cloned().unwrap_or_default();
                let entry = entry.clone();
                popup_surface(&t).p(px(12.0)).child(
                    ColorPicker::new((id, "colors"), value)
                        .alpha(with)
                        .swatches(swatches)
                        .on_change(move |color, window, cx| {
                            entry.update(cx, |entry, cx| entry.set(Some(color.clone()), window, cx))
                        }),
                )
            },
        )
    }
}
