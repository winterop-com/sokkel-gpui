//! The sliders of a player: a thin one for a position or a level, and one that shows the loudness of a track.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ElementId, KeyDownEvent, Pixels, Role, SharedString, Window, canvas, div, fill, point,
    prelude::*, px, relative, size,
};

use crate::seconds::format_length;
use crate::{DragAt, DragPhase, Tooltip, drag_area, focus, focus_outline, probe, ring, tokens, word};

type Told<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// A thin slider for a position or a level. The loaded ranges show below the played part.
#[derive(IntoElement)]
pub struct MediaSlider {
    id: ElementId,
    label: SharedString,
    value: f64,
    max: f64,
    step: f64,
    page: f64,
    loaded: Vec<(f64, f64)>,
    written: Rc<dyn Fn(f64) -> String>,
    disabled: bool,
    on_picture: bool,
    reason: Option<SharedString>,
    change: Option<Told<f64>>,
    scrub: Option<Told<Option<f64>>>,
}

impl MediaSlider {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: 0.0,
            max: 1.0,
            step: 1.0,
            page: 10.0,
            loaded: Vec::new(),
            written: Rc::new(|value| value.round().to_string()),
            disabled: false,
            on_picture: false,
            reason: None,
            change: None,
            scrub: None,
        }
    }

    pub fn value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    /// The end of the slider. The default is 1, and the start is always 0. If the length is zero or not known, the
    /// slider is disabled.
    pub fn max(mut self, max: f64) -> Self {
        self.max = max;
        self
    }

    /// The step of the arrow keys, and the step of Page Up and Page Down.
    pub fn steps(mut self, step: f64, page: f64) -> Self {
        (self.step, self.page) = (step, page);
        self
    }

    /// For a slider on top of a dark picture, in any scheme of the page.
    pub fn on_picture(mut self, on_picture: bool) -> Self {
        self.on_picture = on_picture;
        self
    }

    /// The loaded ranges, in the units of the slider.
    pub fn loaded(mut self, loaded: impl IntoIterator<Item = (f64, f64)>) -> Self {
        self.loaded = loaded.into_iter().collect();
        self
    }

    /// The text of a value for a screen reader.
    pub fn written(mut self, write: impl Fn(f64) -> String + 'static) -> Self {
        self.written = Rc::new(write);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot move the slider now, in its tooltip. Tab still reaches the slider.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Called with the value at the end of a drag, and for each key.
    pub fn on_change(mut self, change: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Called with the value below the pointer during a drag, and with `None` after it. The drag ends when the user
    /// releases it, or when the slider becomes disabled or goes away.
    pub fn on_scrub(mut self, scrub: impl Fn(&Option<f64>, &mut Window, &mut App) + 'static) -> Self {
        self.scrub = Some(Rc::new(scrub));
        self
    }

    fn end(&self) -> f64 {
        if self.max.is_finite() { self.max.max(0.0) } else { 0.0 }
    }

    fn shut(&self) -> bool {
        self.disabled || self.reason.is_some() || self.change.is_none() || self.end() <= 0.0
    }
}

/// A drag under way: the value under it, and who is told when it is over.
#[derive(Default)]
struct Grip {
    at: Option<f64>,
    scrub: Option<Told<Option<f64>>>,
}

impl Grip {
    /// Ends a drag that no release will, and says who is to be told.
    fn cut(&mut self) -> Option<Told<Option<f64>>> {
        self.at.take()?;
        self.scrub.clone()
    }
}

const THUMB: Pixels = px(12.0);

/// The value a key moves to, or none for a key that is not the slider's.
fn keyed(key: &str, value: f64, max: f64, step: f64, page: f64) -> Option<f64> {
    let to = match key {
        "left" | "down" => value - step,
        "right" | "up" => value + step,
        "pagedown" => value - page,
        "pageup" => value + page,
        "home" => 0.0,
        "end" => max,
        _ => return None,
    };
    Some(to.clamp(0.0, max))
}

/// What the thin slider and the waveform share: a named slider that takes the focus, its keys, and
/// the value under a drag, which stands until the drag is let go. `inset` is how far inside its ends
/// the values start.
struct Slides {
    shown: f64,
    focused: bool,
    el: gpui::Stateful<gpui::Div>,
    id: ElementId,
    reason: Option<SharedString>,
}

/// The slider as drawn, with why it is shut.
fn explained(
    id: ElementId,
    reason: Option<SharedString>,
    focused: bool,
    el: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match reason {
        Some(reason) => Tooltip::new(reason)
            .tap()
            .on(id, focused, el, window, cx)
            .into_any_element(),
        None => el.into_any_element(),
    }
}

fn slides(slider: &MediaSlider, inset: Pixels, window: &mut Window, cx: &mut App) -> Slides {
    let id = slider.id.clone();
    let (max, shut) = (slider.end(), slider.shut());
    let held = window.use_keyed_state((id.clone(), "held"), cx, |window, cx| {
        cx.on_release_in(window, |grip: &mut Grip, window, cx| {
            if let Some(scrub) = grip.cut() {
                scrub(&None, window, cx);
            }
        })
        .detach();
        Grip::default()
    });
    let cut = held.update(cx, |grip, _| {
        let cut = shut.then(|| grip.cut()).flatten();
        grip.scrub = slider.scrub.clone();
        cut
    });
    if let Some(scrub) = cut {
        window.defer(cx, move |window, cx| scrub(&None, window, cx));
    }
    let value = if slider.value.is_finite() { slider.value } else { 0.0 };
    let shown = held.read(cx).at.unwrap_or(value).clamp(0.0, max);
    let own = focus(id.clone(), window, cx);
    let mut el = div()
        .id(id.clone())
        .role(Role::Slider)
        .key_context("Slider")
        .aria_label(slider.label.clone())
        .aria_min_numeric_value(0.0)
        .aria_max_numeric_value(max)
        .aria_numeric_value(shown)
        .aria_value((slider.written)(shown))
        .relative()
        .child(probe(slider.label.clone()));
    if let Some(change) = slider.change.clone().filter(|_| !shut) {
        let (scrub, head, settle) = (slider.scrub.clone(), own.handle.clone(), change.clone());
        let drag = drag_area((id.clone(), "drag"), window, cx, move |at: &DragAt, window, cx| {
            if at.phase == DragPhase::Start {
                window.focus(&head, cx);
                window.prevent_default();
            }
            let room = (at.bounds.size.width - inset * 2.0).max(px(1.0));
            let share = ((at.position.x - at.bounds.left() - inset) / room).clamp(0.0, 1.0);
            let value = f64::from(share) * max;
            let over = at.phase == DragPhase::End;
            held.update(cx, |held, cx| {
                held.at = (!over).then_some(value);
                cx.notify();
            });
            if over {
                settle(&value, window, cx);
            }
            if let Some(scrub) = &scrub {
                scrub(&(!over).then_some(value), window, cx);
            }
        });
        let (step, page) = (slider.step, slider.page);
        el = el
            .track_focus(&own.handle.clone().tab_stop(true))
            .cursor_pointer()
            .child(drag)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(to) = keyed(&event.keystroke.key, shown, max, step, page) {
                    cx.stop_propagation();
                    change(&to, window, cx);
                }
            });
    } else {
        el = el
            .when(slider.reason.is_some(), |el| {
                el.track_focus(&own.handle.clone().tab_stop(true))
            })
            .opacity(tokens(window, cx).number("disabled-opacity"));
    }
    Slides {
        shown,
        focused: own.visible,
        el,
        id,
        reason: slider.reason.clone(),
    }
}

impl RenderOnce for MediaSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (max, shut) = (self.end(), self.shut());
        let Slides {
            shown,
            focused,
            el,
            id,
            reason,
        } = slides(&self, THUMB / 2.0, window, cx);
        let share = |value: f64| (value / max.max(f64::MIN_POSITIVE)).clamp(0.0, 1.0) as f32;
        let (track, buffer, edge, thumb) = match self.on_picture {
            true => {
                let ink = t.color("terminal-foreground");
                (ink.opacity(0.25), ink.opacity(0.45), ink, ink)
            }
            false => (
                t.color("muted"),
                t.color("border-strong"),
                t.color("primary"),
                t.color("background"),
            ),
        };
        let loaded = self.loaded.iter().map(|(from, to)| {
            let (from, to) = (share(*from), share(*to));
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(from))
                .w(relative((to - from).max(0.0)))
                .rounded(px(2.0))
                .bg(buffer)
        });
        let at = share(shown);
        let loaded: Vec<_> = loaded.collect();
        let radius = t.radius("mini");
        let el = el
            .flex_1()
            .min_w_0()
            .h(px(16.0))
            .flex()
            .items_center()
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(4.0))
                    .rounded(px(2.0))
                    .bg(track)
                    .children(loaded)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left_0()
                            .w(relative(at))
                            .rounded(px(2.0))
                            .bg(t.color("primary")),
                    ),
            )
            .when(!shut, |el| {
                // the thumb runs from edge to edge, never past the track's ends
                let rail = div().absolute().top_0().bottom_0().left_0().right(THUMB);
                let thumb = div()
                    .absolute()
                    .top(px(2.0))
                    .left(relative(at))
                    .size(THUMB)
                    .rounded_full()
                    .border_1()
                    .border_color(edge)
                    .bg(thumb)
                    .when(focused, |thumb| {
                        thumb.child(ring(focus_outline(&t), THUMB / 2.0, px(1.0)))
                    });
                el.child(rail.child(thumb))
            })
            .when(shut && focused, |el| el.child(ring(focus_outline(&t), radius, px(0.0))));
        explained(id, reason, focused, el, window, cx)
    }
}

/// How many bars of a waveform fit, each `bar` wide and `gap` apart, and the loudest level under each.
fn bars(levels: &[f32], width: f32, bar: f32, gap: f32) -> Vec<f32> {
    let count = (((width + gap) / (bar + gap)).floor() as usize).max(1);
    if levels.is_empty() {
        return vec![0.0; count];
    }
    let at = |nth: usize| nth * levels.len() / count;
    (0..count)
        .map(|nth| {
            let from = at(nth);
            let to = at(nth + 1).clamp(from + 1, levels.len());
            levels[from..to].iter().copied().fold(0.0, f32::max).clamp(0.0, 1.0)
        })
        .collect()
}

/// The loudness of a track from start to end, as a slider with the played part filled.
#[derive(IntoElement)]
pub struct AudioScrubber {
    slider: MediaSlider,
    levels: Rc<[f32]>,
    height: Pixels,
}

impl AudioScrubber {
    /// Each value in `levels` is from 0 to 1.
    pub fn new(id: impl Into<ElementId>, levels: impl Into<Rc<[f32]>>) -> Self {
        Self {
            slider: MediaSlider::new(id, "").max(0.0).steps(5.0, 30.0),
            levels: levels.into(),
            height: px(40.0),
        }
    }

    /// The current position in the track, in seconds.
    pub fn position(mut self, seconds: f64) -> Self {
        self.slider.value = seconds;
        self
    }

    /// The length of the track, in seconds. The slider is disabled until this is known.
    pub fn duration(mut self, seconds: f64) -> Self {
        self.slider.max = seconds;
        self
    }

    /// The name of the slider, in place of the word from the catalog.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.slider.label = label.into();
        self
    }

    pub fn height(mut self, height: impl Into<Pixels>) -> Self {
        self.height = height.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.slider.disabled = disabled;
        self
    }

    /// Why the user cannot move the slider now, in its tooltip. Tab still reaches the slider.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.slider.reason = reason.into();
        self
    }

    pub fn on_seek(mut self, seek: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.slider = self.slider.on_change(seek);
        self
    }

    /// The same as [`MediaSlider::on_scrub`].
    pub fn on_scrub(mut self, scrub: impl Fn(&Option<f64>, &mut Window, &mut App) + 'static) -> Self {
        self.slider = self.slider.on_scrub(scrub);
        self
    }
}

impl RenderOnce for AudioScrubber {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        if self.slider.label.is_empty() {
            self.slider.label = word(cx, "audioScrubber.label");
        }
        let max = self.slider.end();
        self.slider.written = Rc::new(move |at| format!("{} / {}", format_length(at), format_length(max)));
        let Slides {
            shown,
            focused,
            el,
            id,
            reason,
        } = slides(&self.slider, px(0.0), window, cx);
        let share = (shown / max.max(f64::MIN_POSITIVE)) as f32;
        let (played, rest) = (t.color("primary"), t.color("border-strong"));
        let (levels, height) = (self.levels, self.height);
        let broad = height >= px(64.0);
        let (bar, gap) = (if broad { 4.0 } else { 3.0 }, 2.0);
        let drawn = canvas(
            |_, _, _| (),
            move |room, _, window, _| {
                let heights = bars(&levels, room.size.width.into(), bar, gap);
                let across = room.left() + room.size.width * share;
                for (nth, level) in heights.iter().enumerate() {
                    let tall = (room.size.height * *level).max(px(2.0));
                    let x = room.left() + px(nth as f32 * (bar + gap));
                    let each = Bounds::new(point(x, room.center().y - tall / 2.0), size(px(bar), tall));
                    let mut paint = |color| {
                        window.paint_quad(fill(each, color).corner_radii(px(bar / 2.0).min(tall / 2.0)));
                    };
                    paint(rest);
                    // the bar the position stands in is filled as far as it has come
                    let filled = Bounds::from_corners(room.origin, point(across, room.bottom()));
                    window.with_content_mask(Some(gpui::ContentMask { bounds: filled }), |window| {
                        window.paint_quad(fill(each, played).corner_radii(px(bar / 2.0).min(tall / 2.0)));
                    });
                }
            },
        );
        let radius = t.radius("mini");
        let el = el
            .flex_1()
            .min_w_0()
            .h(height)
            .child(drawn.size_full())
            .when(focused, |el| el.child(ring(focus_outline(&t), radius, px(0.0))));
        explained(id, reason, focused, el, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_step_and_stay_within_the_ends() {
        let to = |key, value| keyed(key, value, 100.0, 5.0, 30.0);
        assert_eq!(to("right", 50.0), Some(55.0));
        assert_eq!(to("left", 2.0), Some(0.0));
        assert_eq!(to("pageup", 90.0), Some(100.0));
        assert_eq!(to("end", 0.0), Some(100.0));
        assert_eq!(to("a", 0.0), None);
    }

    #[test]
    fn each_bar_is_the_loudest_of_what_it_stands_for() {
        // three bars of 3 with 2 between them take 13
        assert_eq!(bars(&[0.1, 0.9, 0.2, 0.3, 0.5, 0.4], 13.0, 3.0, 2.0), [0.9, 0.3, 0.5]);
        // fewer levels than bars repeat
        assert_eq!(bars(&[0.2, 0.8], 18.0, 3.0, 2.0), [0.2, 0.2, 0.8, 0.8]);
        assert_eq!(bars(&[], 8.0, 3.0, 2.0), [0.0, 0.0]);
    }
}
