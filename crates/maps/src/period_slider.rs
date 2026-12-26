//! A row of periods to step through beside a map, as `PeriodSlider` of sokkel-ui.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, ElementId, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{IconButton, Paint, Slider, TextExt, TextRole, Weight, col, icons, row, spoken, tokens, word};

use crate::control::{Heard, plate};

/// One period, such as a month, and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Period {
    pub id: SharedString,
    pub label: SharedString,
}

impl Period {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// Steps through periods in their order. It has a slider with a stop for each period, and buttons
/// for the previous and the next period. Another button plays the periods one after the other until
/// the last.
#[derive(IntoElement)]
pub struct PeriodSlider {
    id: ElementId,
    label: SharedString,
    periods: Vec<Period>,
    value: SharedString,
    interval: Duration,
    change: Option<Heard<SharedString>>,
}

impl PeriodSlider {
    /// A slider for periods. `label` is the name of the periods, such as "Rainfall month".
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        periods: impl IntoIterator<Item = Period>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            periods: periods.into_iter().collect(),
            value: SharedString::default(),
            interval: Duration::from_millis(1200),
            change: None,
        }
    }

    /// The id of the current period. The default is the first period.
    pub fn value(mut self, id: impl Into<SharedString>) -> Self {
        self.value = id.into();
        self
    }

    /// The time that each period shows while they play. The default is 1.2 seconds.
    pub fn interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// Called with the id of the new period.
    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// What it keeps between frames: whether it plays, and the wait for the next step.
#[derive(Default)]
struct Playing {
    on: bool,
    /// The period that is waited on, so that another frame of it does not begin the wait anew.
    at: Option<usize>,
    wait: Option<Task<()>>,
    /// What is after it, and who hears it, as last drawn.
    next: Option<SharedString>,
    change: Option<Heard<SharedString>>,
}

impl Playing {
    fn stop(&mut self) {
        (self.on, self.at, self.wait) = (false, None, None);
    }

    /// Waits on the period at `at`, once.
    fn wait_on(&mut self, at: usize, interval: Duration, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == Some(at) {
            return;
        }
        self.at = Some(at);
        self.wait = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(interval).await;
            let told = this.update(cx, |this, _| this.next.clone().zip(this.change.clone()));
            if let Ok(Some((next, change))) = told {
                cx.update(|window, cx| change(&next, window, cx)).ok();
            }
        }));
    }
}

impl RenderOnce for PeriodSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let periods: Rc<[Period]> = self.periods.into();
        let last = periods.len().saturating_sub(1);
        let at = periods.iter().position(|one| one.id == self.value).unwrap_or(0);
        let few = periods.len() < 2;
        let state = window.use_keyed_state((self.id.clone(), "playing"), cx, |_, _| Playing::default());
        let playing = state.update(cx, |state, cx| {
            state.next = periods.get(at + 1).map(|next| next.id.clone());
            state.change = self.change.clone();
            if state.on && at >= last {
                state.stop();
            } else if state.on {
                state.wait_on(at, self.interval, window, cx);
            }
            state.on
        });
        let change = self.change;
        let step = {
            let periods = periods.clone();
            move |to: usize, window: &mut Window, cx: &mut App| {
                if let (Some(period), Some(change)) = (periods.get(to), &change) {
                    change(&period.id, window, cx);
                }
            }
        };
        let (back, on, slid, again) = (step.clone(), step.clone(), step.clone(), step);
        let label = |nth: usize| periods.get(nth).map(|one| one.label.clone()).unwrap_or_default();
        let (icon, says) = if playing {
            (icons::PAUSE, "periodSlider.pause")
        } else {
            (icons::PLAY, "periodSlider.play")
        };
        let ends = t.role(TextRole::TwoXs);
        let look = Paint {
            ground: Some(t.color_at("card", 0.95)),
            ring: Some((t.color_at("foreground", 0.1), px(1.0))),
            ..Paint::default()
        };
        plate(look, t.radius("surface"), &t)
            .id(self.id)
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(6.0))
            .child(
                IconButton::new("play", icon, word(cx, says))
                    .disabled(few)
                    .on_click(move |_, window, cx| {
                        if !playing && at >= last {
                            again(0, window, cx);
                        }
                        state.update(cx, |state, cx| {
                            state.stop();
                            state.on = !playing;
                            cx.notify();
                        });
                    }),
            )
            .child(
                IconButton::new("previous", icons::CHEVRON_LEFT, word(cx, "periodSlider.previous"))
                    .disabled(at == 0)
                    .on_click(move |_, window, cx| back(at - 1, window, cx)),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .px(px(4.0))
                    .child(
                        Slider::new("period", self.label)
                            .max(last.max(1) as f64)
                            .value(at as f64)
                            .written(label(at))
                            .disabled(few)
                            .on_change(move |to, window, cx| slid(*to as usize, window, cx)),
                    )
                    .child(
                        row()
                            .justify_between()
                            .gap(px(4.0))
                            .text_role(&t, TextRole::TwoXs)
                            .line_height(px(ends.size))
                            .text_color(t.color("muted-foreground"))
                            .items_start()
                            .child(div().min_w_0().child(label(0)))
                            .child(div().min_w_0().text_right().child(label(last))),
                    ),
            )
            .child(
                IconButton::new("next", icons::CHEVRON_RIGHT, word(cx, "periodSlider.next"))
                    .disabled(at >= last)
                    .on_click(move |_, window, cx| on(at + 1, window, cx)),
            )
            .child(
                div()
                    .flex_none()
                    .min_w(px(80.0))
                    .pr(px(4.0))
                    .text_right()
                    .text_role(&t, TextRole::Sm)
                    .weight(&t, Weight::Medium)
                    .tabular()
                    .child(spoken("shown", label(at)).around(div().child(label(at)))),
            )
    }
}
