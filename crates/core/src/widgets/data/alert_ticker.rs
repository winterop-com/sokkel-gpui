//! Alert ticker (sokkel-design `parts/alert-ticker`): the latest alerts in one strip, one at a time.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, ElementId, Entity, Role, SharedString, Task, Window, div, prelude::*, px,
};

use gpui_base::animation::cubic_bezier;

use super::press;
use crate::{Icon, PaintExt, TextExt, TextRole, dot, focus, live, phrase, probe, row, tokens, word};

/// The importance of an alert.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertTone {
    Critical,
    Warning,
    Good,
    #[default]
    Info,
    /// Of no importance.
    Quiet,
}

impl AlertTone {
    fn state(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::Warning => "warning",
            Self::Good => "good",
            Self::Info => "rest",
            Self::Quiet => "quiet",
        }
    }
}

/// One alert of an [`AlertTicker`].
#[derive(Clone)]
pub struct Alert {
    id: SharedString,
    text: SharedString,
    tone: AlertTone,
    when: Option<SharedString>,
    icon: Option<Icon>,
}

impl Alert {
    pub fn new(id: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            tone: AlertTone::default(),
            when: None,
            icon: None,
        }
    }

    pub fn tone(mut self, tone: AlertTone) -> Self {
        self.tone = tone;
        self
    }

    /// The time of the alert, in the app's own words.
    pub fn when(mut self, when: impl Into<SharedString>) -> Self {
        self.when = Some(when.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

type Moved = Rc<dyn Fn(&usize, &mut Window, &mut App)>;
type Select = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct AlertTicker {
    id: ElementId,
    label: SharedString,
    items: Vec<Alert>,
    interval: Duration,
    paused: bool,
    index: Option<usize>,
    first: usize,
    moved: Option<Moved>,
    select: Option<Select>,
}

impl AlertTicker {
    /// `label` tells what the strip shows. The alerts have the latest first.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        items: impl IntoIterator<Item = Alert>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            items: items.into_iter().collect(),
            interval: Duration::from_secs(5),
            paused: false,
            index: None,
            first: 0,
            moved: None,
            select: None,
        }
    }

    /// How long each alert shows. With zero, the first alert stays.
    pub fn interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    pub fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }

    /// The alert that shows, when the app controls it. The next one comes to the app through [`Self::on_index_change`].
    pub fn index(mut self, index: usize) -> Self {
        self.index = Some(index);
        self
    }

    pub fn default_index(mut self, index: usize) -> Self {
        self.first = index;
        self
    }

    pub fn on_index_change(mut self, moved: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    /// Makes the current alert a button. Called with the id of the alert.
    pub fn on_select(mut self, select: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }
}

struct Ticking {
    index: usize,
    /// The alert last shown, and how often another took its place.
    last: Option<SharedString>,
    changes: usize,
    over: bool,
    /// The wait under way: for which alert, and how many there were.
    waits: Option<(usize, usize, Duration)>,
    wait: Option<Task<()>>,
    /// Who hears of the next, as last drawn.
    moved: Option<Moved>,
}

impl RenderOnce for AlertTicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("alert-ticker.base.{state}.{piece}"));
        let first = self.first;
        let state = window.use_keyed_state((self.id.clone(), "ticking"), cx, |_, _| Ticking {
            index: first,
            last: None,
            changes: 0,
            over: false,
            waits: None,
            wait: None,
            moved: None,
        });
        state.update(cx, |state, _| state.moved = self.moved);
        let own = focus((self.id.clone(), "item"), window, cx);
        let count = self.items.len();
        let shown = self.index.unwrap_or(state.read(cx).index);
        let shown = shown.min(count.saturating_sub(1));
        let focused = own.handle.is_focused(window);
        let still = self.paused || focused || state.read(cx).over || count < 2 || self.interval.is_zero();
        wait(&state, shown, count, self.interval, still, window, cx);

        let item = self.items.into_iter().nth(shown);
        let changes = state.update(cx, |state, _| {
            let now = item.as_ref().map(|item| item.id.clone());
            if state.last != now {
                // the first one shown stands still
                state.changes += usize::from(state.last.is_some());
                state.last = now;
            }
            state.changes
        });
        let when = item.as_ref().and_then(|item| item.when.clone());
        let quiet = |piece: &str| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_role(&t, TextRole::Xs)
                .tabular()
                .paint(paint("rest", piece))
        };
        let drawn = match item {
            None => div()
                .flex_1()
                .min_w_0()
                .truncate()
                .paint(paint("rest", "empty"))
                .child(word(cx, "alertTicker.empty"))
                .into_any_element(),
            Some(item) => {
                let mark = paint(item.tone.state(), "dot");
                let mark = match mark.edge {
                    Some(edge) if item.tone == AlertTone::Quiet => div()
                        .flex_none()
                        .size(t.px(8.0))
                        .rounded_full()
                        .border_1()
                        .border_color(edge),
                    _ => dot(t.px(8.0), mark.mark.unwrap_or_default()),
                };
                let mark = if item.tone == AlertTone::Critical {
                    live((self.id.clone(), "dot"), mark).into_any_element()
                } else {
                    mark.into_any_element()
                };
                let line = row()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap(t.px(8.0))
                    .child(mark)
                    .children(item.icon.map(|icon| icon.size(t.px(16.0))))
                    .child(div().min_w_0().truncate().child(item.text.clone()));
                let line = match self.select {
                    None => line.id((self.id.clone(), "item")).child(probe(item.text)),
                    Some(select) => {
                        let id = item.id;
                        let click = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                            select(&id, window, cx);
                        });
                        let outline = paint("focus", "item").ring.filter(|_| own.visible);
                        press(line, (self.id.clone(), "item"), Role::Button, item.text, &own, click).when_some(
                            outline,
                            |el, (color, width)| {
                                let inside = div()
                                    .absolute()
                                    .top(px(2.0))
                                    .bottom(px(2.0))
                                    .left(px(-6.0))
                                    .right(px(-6.0))
                                    .corner(&t, "chip")
                                    .border(width)
                                    .border_color(color);
                                el.child(inside)
                            },
                        )
                    }
                };
                if changes == 0 {
                    line.into_any_element()
                } else {
                    let [x1, y1, x2, y2] = t.easing("motion-ease").unwrap_or([0.0, 0.0, 1.0, 1.0]);
                    let ease = Animation::new(t.duration("motion-base")).with_easing(cubic_bezier(x1, y1, x2, y2));
                    let id = ElementId::from((ElementId::from((self.id.clone(), "slide")), changes.to_string()));
                    line.with_animation(id, ease, |line, share| line.top(px(8.0) * (1.0 - share)).opacity(share))
                        .into_any_element()
                }
            }
        };
        let place = (count > 1).then(|| {
            let args = [("index", (shown + 1).into()), ("count", count.into())];
            quiet("position").child(phrase(cx, "alertTicker.position", &args))
        });
        row()
            .id(self.id)
            .role(Role::Region)
            .aria_label(self.label)
            .flex_none()
            .w_full()
            .min_w_0()
            .h(t.px(40.0))
            .px(t.px(12.0))
            .gap(t.px(12.0))
            .overflow_hidden()
            .border_1()
            .rounded(t.radius("surface"))
            .text_role(&t, TextRole::Sm)
            .paint(paint("rest", "container"))
            .on_hover(move |over, _, cx| {
                state.update(cx, |state, cx| {
                    state.over = *over;
                    cx.notify();
                })
            })
            .child(drawn)
            .children(when.map(|when| quiet("when").child(when)))
            .children(place)
    }
}

/// Waits out the alert shown, unless the ticker is held, and then moves to the next.
fn wait(
    state: &Entity<Ticking>,
    shown: usize,
    count: usize,
    interval: Duration,
    still: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let waits = (!still).then_some((shown, count, interval));
    if state.read(cx).waits == waits {
        return;
    }
    let wait = waits.map(|_| {
        let state = state.downgrade();
        window.spawn(cx, async move |cx| {
            cx.background_executor().timer(interval).await;
            let next = (shown + 1) % count;
            cx.update(|window, cx| {
                let moved = state.update(cx, |state, cx| {
                    state.index = next;
                    state.waits = None;
                    cx.notify();
                    state.moved.clone()
                });
                if let Ok(Some(moved)) = moved {
                    moved(&next, window, cx);
                }
            })
            .ok();
        })
    });
    state.update(cx, |state, _| {
        state.waits = waits;
        state.wait = wait;
    });
}
