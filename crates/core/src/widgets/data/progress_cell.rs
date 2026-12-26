//! Progress cell (sokkel-design `parts/progress-cell`): the progress of a thing with counted steps, small enough for
//! the cell of a table.

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::pieces::bar;
use crate::{PaintExt, TextExt, TextRole, phrase, row, text_width, tokens, word};

/// The completed share, for the sort value of a column. It is 0 for a thing without steps.
pub fn progress_share(done: usize, all: usize) -> f64 {
    if all == 0 {
        0.0
    } else {
        done.min(all) as f64 / all as f64
    }
}

#[derive(IntoElement)]
pub struct ProgressCell {
    id: ElementId,
    done: usize,
    all: usize,
    good: bool,
    failed: bool,
    quiet: bool,
    room: Option<usize>,
}

impl ProgressCell {
    pub fn new(id: impl Into<ElementId>, done: usize, all: usize) -> Self {
        Self {
            id: id.into(),
            done: done.min(all),
            all,
            good: false,
            failed: false,
            quiet: false,
            room: None,
        }
    }

    /// Shows the bar in the good color from the first step.
    pub fn good(mut self, good: bool) -> Self {
        self.good = good;
        self
    }

    pub fn failed(mut self, failed: bool) -> Self {
        self.failed = failed;
        self
    }

    /// Makes the cell faint, for a row that is not in progress any more.
    pub fn quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    /// The width of the count in digits, so that the bars of a column align: 5 for `12/12`.
    pub fn room(mut self, figures: usize) -> Self {
        self.room = Some(figures);
        self
    }
}

impl RenderOnce for ProgressCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = match (self.failed, self.done) {
            (true, _) => "failed",
            (_, 0) => "zero",
            (_, done) if done == self.all => "done",
            _ if self.good => "good",
            _ => "rest",
        };
        let paint = |piece: &str| {
            t.try_paint(&format!("progress-cell.base.{state}.{piece}"))
                .unwrap_or_else(|| t.paint(&format!("progress-cell.base.rest.{piece}")))
        };
        let figures = self.room.unwrap_or_else(|| format!("{0}/{0}", self.all).len());
        let widest = SharedString::from("0".repeat(figures));
        let room = text_width(&widest, TextRole::Xs, &t, window) * 1.02;
        let said = phrase(
            cx,
            "downloadButton.progress",
            &[
                ("count", self.done.to_string().into()),
                ("total", self.all.to_string().into()),
            ],
        );
        row()
            .id(self.id)
            .role(Role::ProgressIndicator)
            .aria_label(word(cx, "progressRing.label"))
            .aria_value(said)
            .aria_numeric_value(self.done as f64)
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(self.all as f64)
            .w_full()
            .gap(px(8.0))
            .when(self.quiet, |el| el.opacity(t.number("disabled-opacity")))
            .child(div().flex_1().min_w(px(48.0)).child(bar(
                progress_share(self.done, self.all) as f32,
                px(4.0),
                paint("track"),
                paint("indicator"),
            )))
            .child(
                div()
                    .flex_none()
                    .min_w(room)
                    .text_right()
                    .code_role(&t, TextRole::Xs)
                    .paint(paint("count"))
                    .child(format!("{}/{}", self.done, self.all)),
            )
    }
}
