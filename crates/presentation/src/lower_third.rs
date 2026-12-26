//! Lower third (sokkel-design `parts/lower-third`): the name of the person or the thing on the
//! screen, at the lower start corner of a picture.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, container_query, div, prelude::*, px, relative};
use sokkel_gpui::{PaintExt, TextRole, VideoOverlayTone, Weight, col, in_the_dark, tokens};

use crate::lines::Lines;
use crate::overlay::{LG, MD, Steps, Under, VideoOverlaySize, XL, XL3, XL4, XL6, XL7, stepped, toned};
use sokkel_gpui::eased;

/// How far it slides in from its start edge.
const SLIDE: f32 = 16.0;

/// Whether `seconds` is in the span from `from` up to but not including `to`. A span without one of
/// them has no limit at that end.
pub fn in_span(seconds: f64, from: Option<f64>, to: Option<f64>) -> bool {
    seconds >= from.unwrap_or(0.0) && to.is_none_or(|to| seconds < to)
}

struct Look {
    kicker: TextRole,
    headline: TextRole,
    pad: (f32, f32),
    gap: f32,
}

fn look(size: VideoOverlaySize, width: f32) -> Look {
    use TextRole::*;
    let text = |first, steps: Steps| stepped(width, first, steps);
    match size {
        VideoOverlaySize::Sm => Look {
            kicker: text(TwoXs, &[(XL3, Xs), (XL6, Sm)]),
            headline: text(Xs, &[(LG, Sm), (XL3, Base), (XL6, Page)]),
            pad: stepped(width, (8.0, 4.0), &[(LG, (10.0, 6.0)), (XL3, (12.0, 8.0))]),
            gap: 0.0,
        },
        VideoOverlaySize::Md => Look {
            kicker: text(TwoXs, &[(LG, Xs), (XL4, Sm)]),
            headline: text(Sm, &[(MD, Base), (XL, Page), (XL4, Stat), (XL7, Display)]),
            pad: stepped(width, (10.0, 4.0), &[(LG, (16.0, 8.0)), (XL4, (20.0, 12.0))]),
            gap: 2.0,
        },
        VideoOverlaySize::Lg => Look {
            kicker: text(Xs, &[(LG, Sm), (XL4, Base)]),
            headline: text(Base, &[(LG, Stat), (XL4, Display)]),
            pad: stepped(width, (12.0, 6.0), &[(LG, (20.0, 12.0)), (XL4, (24.0, 16.0))]),
            gap: 4.0,
        },
    }
}

type Change = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A title that names the person or the thing on the screen. Put it on top of the `relative()` box
/// of the picture, or on a slide. On a slide, it uses the size of the stage.
#[derive(IntoElement)]
pub struct LowerThird {
    id: ElementId,
    headline: SharedString,
    kicker: Option<SharedString>,
    tone: VideoOverlayTone,
    size: VideoOverlaySize,
    open: Option<bool>,
    span: Option<(Option<f64>, Option<f64>, f64)>,
    held: Option<f32>,
    change: Option<Change>,
}

impl LowerThird {
    pub fn new(id: impl Into<ElementId>, headline: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            headline: headline.into(),
            kicker: None,
            tone: VideoOverlayTone::default(),
            size: VideoOverlaySize::default(),
            open: None,
            span: None,
            held: None,
            change: None,
        }
    }

    pub fn kicker(mut self, kicker: impl Into<Option<SharedString>>) -> Self {
        self.kicker = kicker.into();
        self
    }

    pub fn tone(mut self, tone: VideoOverlayTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn size(mut self, size: VideoOverlaySize) -> Self {
        self.size = size;
        self
    }

    /// Whether the title shows, when the app controls it.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// Shows the title while `position` is in the span from `from` up to but not including `to`, in
    /// seconds of the video.
    pub fn span(mut self, from: impl Into<Option<f64>>, to: impl Into<Option<f64>>, position: f64) -> Self {
        self.span = Some((from.into(), to.into(), position));
        self
    }

    /// Sets the height of the items at the bottom of the picture, such as controls or captions. The
    /// title stays above them.
    pub fn held(mut self, held: f32) -> Self {
        self.held = Some(held);
        self
    }

    /// Called when the span shows the title and when it hides it.
    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for LowerThird {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let in_time = |(from, to, position)| in_span(position, from, to);
        let shown = self.open.unwrap_or_else(|| self.span.is_none_or(in_time));
        let told = window.use_keyed_state((self.id.clone(), "told"), cx, |_, _| shown);
        if *told.read(cx) != shown {
            told.update(cx, |told, _| *told = shown);
            if let Some(change) = self.change.filter(|_| self.open.is_none()) {
                window.defer(cx, move |window, cx| change(&shown, window, cx));
            }
        }
        let amount = eased((self.id.clone(), "shown"), f32::from(u8::from(shown)), window, cx);
        let (id, headline, kicker) = (self.id, self.headline, self.kicker);
        let (tone, size, held) = (self.tone, self.size, self.held);
        let card = container_query(move |room, window, cx| {
            if amount <= 0.0 {
                return div().into_any_element();
            }
            let t = tokens(window, cx);
            let under = Under::of(room.width, cx);
            let look = look(size, under.width);
            let (paint, ink, mark) = toned(&t, "lower-third", tone);
            let bar = stepped(under.width, 4.0, &[(XL4, 6.0)]);
            let inset = under.inset();
            let words = under.most(0.75) - bar - 2.0 * look.pad.0;
            let small = Lines::new(&t, look.kicker, Weight::Semibold, ink).capitals(&t);
            let large = t.paint("lower-third.base.rest.headline").ink;
            let large = Lines::new(&t, look.headline, Weight::Bold, large).balance();
            let radius = t.radius("surface") * under.scale;
            let read = match &kicker {
                Some(kicker) => format!("{kicker}. {headline}").into(),
                None => headline.clone(),
            };
            // the card's own shape in the tone, all but its start edge cut away
            let edge = div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(under.px(bar))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(under.px(bar).max(radius * 2.0))
                        .rounded_l(radius)
                        .when_some(mark, |bar, mark| bar.bg(mark)),
                );
            let card = col()
                .absolute()
                .left(under.px(inset - SLIDE * (1.0 - amount)))
                .bottom(under.px(held.unwrap_or(under.held) + inset))
                .opacity(amount)
                .rounded(radius)
                .paint(paint)
                .elevation(&t, "pop")
                .pl(under.px(bar + look.pad.0))
                .pr(under.px(look.pad.0))
                .py(under.px(look.pad.1))
                .gap(under.px(look.gap))
                .child(edge)
                .children(kicker.map(|kicker| small.draw(&kicker, words, under.scale, &t, cx)))
                .child(large.draw(&headline, words, under.scale, &t, cx))
                .id("card");
            let card = if shown {
                card.role(Role::Label).aria_label(read)
            } else {
                card
            };
            div().relative().size_full().child(card).into_any_element()
        });
        div()
            .id(id)
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size(relative(1.0))
            .child(in_the_dark(card, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::in_span;

    #[test]
    fn a_span_runs_up_to_not_into_its_end() {
        assert!(in_span(20.0, Some(20.0), Some(30.0)));
        assert!(!in_span(30.0, Some(20.0), Some(30.0)));
        assert!(in_span(99.0, Some(20.0), None));
        assert!(!in_span(19.9, Some(20.0), None));
    }
}
