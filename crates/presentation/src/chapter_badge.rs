//! Chapter badge (sokkel-design `parts/chapter-badge`): the current chapter of a long video.

use std::cmp::Ordering;

use gpui::{App, Role, SharedString, Window, container_query, div, prelude::*, px};
use sokkel_gpui::{Arg, PaintExt, TextRole, VideoOverlayTone, Weight, col, in_the_dark, phrase, row, tokens};

use crate::lines::Lines;
use crate::overlay::{LG, Steps, Under, VideoOverlaySize, XL3, XL4, XL6, stepped, toned};

/// The chapter at `position`: the last chapter that has started, or `None` before the first. The
/// starts must be in order.
pub fn chapter_at(starts: impl IntoIterator<Item = f64>, position: f64) -> Option<usize> {
    let started = starts.into_iter().take_while(|start| *start <= position).count();
    started.checked_sub(1)
}

struct Look {
    count: TextRole,
    title: TextRole,
    segment: (f32, f32),
    pad: (f32, f32),
    gap: f32,
}

fn look(size: VideoOverlaySize, width: f32) -> Look {
    use TextRole::*;
    let text = |first, steps: Steps| stepped(width, first, steps);
    match size {
        VideoOverlaySize::Sm => Look {
            count: text(Xs, &[(LG, Sm), (XL4, Base)]),
            title: text(TwoXs, &[(XL3, Xs), (XL6, Sm)]),
            segment: stepped(width, (6.0, 4.0), &[(LG, (8.0, 4.0)), (XL4, (12.0, 4.0))]),
            pad: stepped(width, (8.0, 6.0), &[(XL3, (10.0, 6.0))]),
            gap: 4.0,
        },
        VideoOverlaySize::Md => Look {
            count: text(Sm, &[(LG, Base), (XL4, Page)]),
            title: text(TwoXs, &[(LG, Xs), (XL4, Sm)]),
            segment: stepped(width, (8.0, 4.0), &[(LG, (16.0, 4.0)), (XL4, (24.0, 6.0))]),
            pad: stepped(width, (10.0, 6.0), &[(LG, (12.0, 8.0)), (XL4, (16.0, 12.0))]),
            gap: stepped(width, 6.0, &[(XL4, 8.0)]),
        },
        VideoOverlaySize::Lg => Look {
            count: text(Base, &[(LG, Page), (XL4, Stat)]),
            title: text(Xs, &[(LG, Sm), (XL4, Base)]),
            segment: stepped(width, (12.0, 4.0), &[(LG, (24.0, 6.0)), (XL4, (32.0, 6.0))]),
            pad: stepped(width, (12.0, 8.0), &[(LG, (16.0, 12.0)), (XL4, (20.0, 16.0))]),
            gap: 8.0,
        },
    }
}

/// The badge of the current chapter. Put it on top of the `relative()` box of the picture, or on a
/// slide. On a slide, it uses the size of the stage.
#[derive(IntoElement)]
pub struct ChapterBadge {
    index: Option<usize>,
    count: usize,
    title: Option<SharedString>,
    tone: VideoOverlayTone,
    size: VideoOverlaySize,
}

impl ChapterBadge {
    /// The chapter at `index`, counted from 0, of `count` chapters.
    pub fn new(index: usize, count: usize) -> Self {
        Self {
            index: Some(index),
            count,
            title: None,
            tone: VideoOverlayTone::default(),
            size: VideoOverlaySize::default(),
        }
    }

    /// The chapter at `position`, from `chapters`. Each has its title and the second at which it
    /// starts. Before the first chapter starts, the badge draws nothing.
    pub fn at(chapters: impl IntoIterator<Item = (impl Into<SharedString>, f64)>, position: f64) -> Self {
        let (titles, starts): (Vec<SharedString>, Vec<f64>) =
            chapters.into_iter().map(|(title, start)| (title.into(), start)).unzip();
        let index = chapter_at(starts, position);
        Self {
            index,
            title: index.map(|at| titles[at].clone()),
            ..Self::new(0, titles.len())
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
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
}

/// What a screen reader hears for the badge.
fn said(number: usize, count: usize, title: Option<&SharedString>, cx: &App) -> SharedString {
    // ICU's `undefined` stands for no title
    let title = title.cloned().unwrap_or_else(|| "undefined".into());
    let args: [(&str, Arg); 3] = [
        ("number", number.into()),
        ("count", count.into()),
        ("title", title.into()),
    ];
    phrase(cx, "chapterBadge.chapterOf", &args)
}

impl RenderOnce for ChapterBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            index,
            count,
            title,
            tone,
            size,
        } = self;
        let title = title.filter(|title| !title.is_empty());
        let card = container_query(move |room, window, cx| {
            let Some(at) = index.filter(|at| *at < count) else {
                return div().into_any_element();
            };
            let t = tokens(window, cx);
            let under = Under::of(room.width, cx);
            let look = look(size, under.width);
            let (paint, ink, mark) = toned(&t, "chapter-badge", tone);
            let strong = Lines::new(
                &t,
                look.count,
                Weight::Bold,
                t.paint("chapter-badge.base.rest.count").ink,
            )
            .tabular();
            let muted = Lines::new(&t, look.count, Weight::Regular, Some(t.color("terminal-muted"))).tabular();
            let named = Lines::new(&t, look.title, Weight::Semibold, ink).capitals(&t);
            let dropped = f32::from(strong.spec().baseline() - named.spec().baseline());
            let most = under.most(0.5);
            let words = most - 2.0 * look.pad.0;
            let draw = |lines: &Lines, words: SharedString, width: f32| lines.draw(&words, width, under.scale, &t, cx);
            let read = said(at + 1, count, title.as_ref(), cx);
            let line = div()
                .flex()
                .items_start()
                .min_w_0()
                .child(draw(&strong, (at + 1).to_string().into(), words))
                .child(draw(&muted, format!("/ {count}").into(), words).ml(under.px(muted.spec().size * 0.28)))
                .children(title.clone().filter(|_| under.width >= LG).map(|title| {
                    draw(&named, title, words)
                        .flex_shrink_1()
                        .min_w_0()
                        .ml(under.px(stepped(under.width, 8.0, &[(XL4, 12.0)])))
                        .mt(under.px(dropped))
                }));
            let radius = t.radius("mini") * under.scale;
            let later = t.paint("chapter-badge.base.rest.segments").ground;
            let segments = (0..count).map(|nth| {
                let color = match nth.cmp(&at) {
                    Ordering::Less => Some(t.color("terminal-foreground")),
                    Ordering::Equal => mark,
                    Ordering::Greater => later,
                };
                div()
                    .w(under.px(look.segment.0))
                    .min_w(under.px(2.0))
                    .h(under.px(look.segment.1))
                    .rounded(radius.min(under.px(look.segment.1 / 2.0)))
                    .when_some(color, |el, color| el.bg(color))
            });
            let card = col()
                .absolute()
                .top(under.px(under.inset()))
                .right(under.px(under.inset()))
                .max_w(under.px(most))
                .px(under.px(look.pad.0))
                .py(under.px(look.pad.1))
                .gap(under.px(look.gap))
                .rounded(t.radius("surface") * under.scale)
                .paint(paint)
                .elevation(&t, "pop")
                .child(line)
                .child(
                    row()
                        .min_w_0()
                        .gap(under.px(stepped(under.width, 2.0, &[(LG, 4.0)])))
                        .children(segments),
                )
                .id("card")
                .role(Role::Label)
                .aria_label(read);
            div().relative().size_full().child(card).into_any_element()
        });
        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .child(in_the_dark(card, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::chapter_at;

    #[test]
    fn the_chapter_playing_is_the_last_started() {
        let starts = [0.0, 8.0, 17.0, 27.0];
        assert_eq!(chapter_at(starts, 24.0), Some(2));
        assert_eq!(chapter_at(starts, 8.0), Some(1));
        assert_eq!(chapter_at([10.0], 4.0), None);
    }
}
