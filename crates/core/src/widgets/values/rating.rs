//! Rating (sokkel-design `parts/rating`): stars that show a rating, or stars that the user chooses.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px, relative};

use super::entry::Change;
use super::radio::Radios;
use crate::widgets::field::explain;
use crate::{PaintExt, icons, numbers::to_fixed, phrase, probe, ring, row, tokens};

#[derive(IntoElement)]
pub struct Rating {
    id: ElementId,
    label: SharedString,
    value: f64,
    max: usize,
    small: bool,
    disabled: bool,
    reason: Option<SharedString>,
    change: Option<Change<usize>>,
}

impl Rating {
    /// Five stars, with none chosen.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: 0.0,
            max: 5,
            small: false,
            disabled: false,
            reason: None,
            change: None,
        }
    }

    /// The number of chosen stars. If the rating only shows, this can be a fraction.
    pub fn value(mut self, stars: f64) -> Self {
        self.value = stars;
        self
    }

    pub fn max(mut self, max: usize) -> Self {
        self.max = max;
        self
    }

    /// Stars with a width of 14, for a table or a line of text.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot change the rating now, in a tooltip. Tab still reaches the rating.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Lets the user choose. Called with the number of chosen stars, or with zero when the user presses the chosen star
    /// again.
    pub fn on_change(mut self, change: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Rating {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let side = px(if self.small { 14.0 } else { 20.0 });
        let lit = t.paint("rating.base.rest.star").ink.unwrap_or(t.color("warning"));
        let unlit = t.color_at("muted-foreground", 0.4);
        let max = self.max;
        let Some(change) = self.change else {
            let given = self.value.clamp(0.0, max as f64);
            let written = to_fixed(given, 1);
            let written = written.strip_suffix(".0").unwrap_or(&written);
            let name = phrase(cx, "rating.rated", &[("stars", written.into()), ("total", max.into())]);
            let shown = row()
                .id(self.id)
                .role(Role::Image)
                .aria_label(name.clone())
                .relative()
                .flex_none()
                .gap(px(2.0))
                .children((0..max).map(|star| {
                    let share = (given - star as f64).clamp(0.0, 1.0) as f32;
                    div()
                        .relative()
                        .flex_none()
                        .square(side)
                        .child(icons::STAR.size(side).ink(unlit))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .h_full()
                                .w(relative(share))
                                .overflow_hidden()
                                .child(icons::STAR.filled().size(side).ink(lit)),
                        )
                }))
                .child(probe(name));
            return shown.into_any_element();
        };

        let over = window.use_keyed_state((self.id.clone(), "over"), cx, |_, _| None::<usize>);
        let hovered = *over.read(cx);
        let given = self.value.round() as usize;
        let radios = Radios::new(&self.id, max, given.checked_sub(1), window, cx);
        let shut = self.disabled || self.reason.is_some();
        let finger = t.length("spacing-finger");
        let pad = px(2.0);
        let gap = if t.phone { finger - side - pad * 2.0 } else { pad };
        let outline = t.paint("rating.base.focus.star").outline;
        let keys = {
            let change = change.clone();
            radios.keys(move |at, window, cx| change(&(at + 1), window, cx))
        };
        let stars = (1..=max).map(|star| {
            let ink = match hovered {
                Some(over) if star <= over => lit.opacity(0.7),
                None if star <= given => lit,
                _ => unlit,
            };
            let name = phrase(cx, "rating.star", &[("count", star.into()), ("total", max.into())]);
            let icon = if ink == unlit {
                icons::STAR
            } else {
                icons::STAR.filled()
            };
            let (change, over) = (change.clone(), over.clone());
            div()
                .id((self.id.clone(), format!("star-{star}")))
                .role(Role::RadioButton)
                .aria_label(name.clone())
                .aria_toggled((star == given).into())
                .relative()
                .flex_none()
                .p(pad)
                .rounded(t.radius("mini"))
                .child(icon.size(side).ink(ink))
                .map(|s| {
                    if shut {
                        return s.cursor_not_allowed();
                    }
                    let reach = div()
                        .id("finger")
                        .absolute()
                        .inset(-gap / 2.0)
                        .on_hover(move |entered, _, cx| {
                            over.update(cx, |over, cx| {
                                if *entered {
                                    *over = Some(star);
                                } else if *over == Some(star) {
                                    *over = None;
                                }
                                cx.notify();
                            });
                        });
                    s.track_focus(&radios.handle(star - 1))
                        .cursor_pointer()
                        .on_click(move |_, window, cx| {
                            change(&if star == given { 0 } else { star }, window, cx);
                        })
                        .child(reach)
                })
                .when_some(outline.filter(|_| radios.visible(star - 1)), |s, outline| {
                    s.child(ring(outline, t.radius("mini"), px(0.0)))
                })
                .child(probe(name))
        });
        let stars = stars.collect::<Vec<_>>();
        let (id, label) = (self.id.clone(), self.label.clone());
        let group = row()
            .id(self.id)
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .relative()
            .max_w_full()
            .when(t.phone, |g| g.flex_wrap())
            .gap(gap)
            .when(shut, |g| g.opacity(t.number("disabled-opacity")))
            .when(!shut, |g| g.on_key_down(keys))
            .children(stars);
        explain((&id, &label), self.reason, div().max_w_full().child(group), window, cx)
    }
}
