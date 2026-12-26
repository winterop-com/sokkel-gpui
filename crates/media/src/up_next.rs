//! The next item, on top of the picture when a video ends.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, ElementId, Entity, Pixels, Role, SharedString, Task, Window, div, prelude::*, px, relative};
use sokkel_gpui::parts::own_width;
use sokkel_gpui::{Button, PaintExt, TextExt, TextRole, col, icons, phrase, row, tokens, word};

use crate::artwork::Artwork;

/// The widths from which its picture shows and its title grows.
const PICTURE_FROM: Pixels = px(448.0);
const LARGE_FROM: Pixels = px(768.0);
const WIDEST: Pixels = px(576.0);

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// Light text on a dark background in both schemes, for a dim picture behind it. The app shows it
/// when the current item ends, and removes it after a press on either button.
#[derive(IntoElement)]
pub struct UpNext {
    id: ElementId,
    title: SharedString,
    subtitle: Option<SharedString>,
    cover: Artwork,
    countdown: Option<Duration>,
    paused: bool,
    play: Option<Act>,
    cancel: Option<(SharedString, Act)>,
}

impl UpNext {
    /// The next item with its title. Without another cover, it has a drawn cover from the title.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        let title = title.into();
        Self {
            id: id.into(),
            cover: Artwork::new(&title),
            title,
            subtitle: None,
            countdown: None,
            paused: false,
            play: None,
            cancel: None,
        }
    }

    /// The number of the episode, or the maker.
    pub fn subtitle(mut self, subtitle: impl Into<Option<SharedString>>) -> Self {
        self.subtitle = subtitle.into();
        self
    }

    pub fn cover(mut self, cover: Artwork) -> Self {
        self.cover = cover;
        self
    }

    /// The time until the item plays automatically. Without it, the item waits for a press. A new
    /// title starts the countdown again.
    pub fn countdown(mut self, countdown: impl Into<Option<Duration>>) -> Self {
        self.countdown = countdown.into();
        self
    }

    /// Whether the countdown is paused, for example while a menu on top of it is open.
    pub fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }

    /// Called on a press of Play now, or when the countdown ends.
    pub fn on_play(mut self, play: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.play = Some(Rc::new(play));
        self
    }

    /// Adds the button that stays on the current item, with its own words if there are any.
    pub fn on_cancel(
        mut self,
        words: impl Into<Option<SharedString>>,
        cancel: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.cancel = Some((words.into().unwrap_or_default(), Rc::new(cancel)));
        self
    }
}

/// A countdown as it runs: `spent` before `since`, held while `since` is none.
struct Count {
    of: (SharedString, Duration),
    spent: Duration,
    since: Option<Instant>,
    done: bool,
    /// Draws it again at the next whole second.
    tick: Option<Task<()>>,
}

impl Count {
    fn new(title: SharedString, whole: Duration) -> Self {
        Self {
            of: (title, whole),
            spent: Duration::ZERO,
            since: None,
            done: false,
            tick: None,
        }
    }

    fn left(&self, now: Instant) -> Duration {
        let running = self.since.map_or(Duration::ZERO, |since| now - since);
        self.of.1.saturating_sub(self.spent + running)
    }

    fn hold(&mut self, held: bool, now: Instant) {
        match self.since {
            Some(since) if held => {
                self.spent += now - since;
                self.since = None;
            }
            None if !held => self.since = Some(now),
            _ => {}
        }
    }
}

/// The whole seconds a countdown says, the one it is in counted.
fn said(left: Duration) -> usize {
    left.as_secs_f64().ceil() as usize
}

impl RenderOnce for UpNext {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let width = width.unwrap_or(WIDEST);
        let quiet = t.color("terminal-muted");
        let heading = word(cx, "upNext.heading");
        let countdown = self.countdown.filter(|whole| !whole.is_zero());
        let counting = countdown.map(|whole| {
            let count = self.count(whole, window, cx);
            let left = count.read(cx).left(cx.background_executor().now());
            let words = phrase(cx, "upNext.playingIn", &[("seconds", said(left).into())]);
            div()
                .text_role(&t, TextRole::Help)
                .tabular()
                .text_color(quiet)
                .child(words)
        });
        let play = self.play.clone();
        let play_now = Button::new((self.id.clone(), "play"), word(cx, "upNext.playNow"))
            .icon(icons::PLAY.filled())
            .on_click(move |_, window, cx| {
                if let Some(play) = &play {
                    play(window, cx)
                }
            });
        let cancel = self.cancel.map(|(words, cancel)| {
            let words = if words.is_empty() {
                word(cx, "upNext.cancel")
            } else {
                words
            };
            Button::new((self.id.clone(), "cancel"), words)
                .ghost()
                .on_picture()
                .on_click(move |_, window, cx| cancel(window, cx))
        });
        let radius = t.radius("surface");
        let picture = (width >= PICTURE_FROM).then(|| {
            div()
                .flex_none()
                .w(relative(0.4))
                .aspect_ratio(16.0 / 9.0)
                .rounded(radius)
                .elevation(&t, "pop")
                .relative()
                .child(div().absolute().inset_0().child(self.cover.wide().rounded(radius)))
        });
        let title = if width >= LARGE_FROM {
            TextRole::Page
        } else {
            TextRole::SectionTitle
        };
        let words = col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_role(&t, TextRole::Eyebrow)
                    .text_color(quiet)
                    .child(heading.to_uppercase()),
            )
            .child(div().text_role(&t, title).line_clamp(2).child(self.title))
            .children(self.subtitle.map(|subtitle| {
                div()
                    .truncate()
                    .text_role(&t, TextRole::Help)
                    .text_color(quiet)
                    .child(subtitle)
            }))
            .children(counting)
            .child(
                row()
                    .mt(px(12.0))
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(play_now)
                    .children(cancel),
            );
        let card = row()
            .id(self.id)
            .role(Role::Region)
            .aria_label(heading)
            .w_full()
            .max_w(WIDEST)
            .gap(px(16.0))
            .text_color(t.color("terminal-foreground"))
            .children(picture)
            .child(words);
        // the room it is given sizes it, not its own width
        row().relative().w_full().justify_center().child(ruler).child(card)
    }
}

impl UpNext {
    /// The countdown kept from frame to frame, begun again for a new title or a new length.
    fn count(&self, whole: Duration, window: &mut Window, cx: &mut App) -> Entity<Count> {
        let (title, paused, play) = (self.title.clone(), self.paused, self.play.clone());
        let begun = title.clone();
        let count = window.use_keyed_state((self.id.clone(), "count"), cx, |_, _| Count::new(begun, whole));
        let now = cx.background_executor().now();
        let out = count.update(cx, |count, cx| {
            if count.of != (title.clone(), whole) {
                *count = Count::new(title, whole);
            }
            count.hold(paused, now);
            count.tick = None;
            let left = count.left(now);
            if left.is_zero() {
                return !std::mem::replace(&mut count.done, true);
            }
            if !paused {
                let next = left - Duration::from_secs(said(left) as u64 - 1);
                count.tick = Some(cx.spawn(async move |count, cx| {
                    cx.background_executor().timer(next).await;
                    // it may be gone by then
                    count.update(cx, |_, cx| cx.notify()).ok();
                }));
            }
            false
        });
        if let Some(play) = play.filter(|_| out) {
            window.defer(cx, move |window, cx| play(window, cx));
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_countdown_waits_while_it_is_held() {
        let start = Instant::now();
        let at = |seconds: f64| start + Duration::from_secs_f64(seconds);
        let mut count = Count::new("Low Tide".into(), Duration::from_secs(8));
        count.hold(false, start);
        assert_eq!(said(count.left(at(0.0))), 8);
        assert_eq!(said(count.left(at(2.5))), 6);
        count.hold(true, at(3.0));
        assert_eq!(said(count.left(at(60.0))), 5);
        count.hold(false, at(60.0));
        assert_eq!(said(count.left(at(61.0))), 4);
        assert!(count.left(at(65.0)).is_zero());
    }
}
