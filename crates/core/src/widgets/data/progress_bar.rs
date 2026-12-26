//! Progress bar (sokkel-ui's primitive `progress`): the progress of a task, with its name and its share above the bar.

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*};

use super::pieces::bar;
use crate::numbers::percent;
use crate::{Paint, TextExt, TextRole, Weight, col, row, tokens};

/// A thin bar for a task that has an end, such as a load or a download. For an amount that can be good or bad, such as
/// the use of a disk, use [`crate::Meter`].
#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    share: f64,
    label: Option<SharedString>,
    show_value: bool,
    quiet: bool,
    sm: bool,
}

impl ProgressBar {
    /// `share` is from 0 to 1.
    pub fn new(id: impl Into<ElementId>, share: f64) -> Self {
        Self {
            id: id.into(),
            share: if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 },
            label: None,
            show_value: true,
            quiet: false,
            sm: false,
        }
    }

    /// The name of the task in progress.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Shows the label in the muted color of a note, if a heading above the bar already names it.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// Shows the words above the bar in the small size, as in the cell of a table.
    pub fn sm(mut self) -> Self {
        self.sm = true;
        self
    }

    /// Shows the bar without its percent. A screen reader still reads the percent.
    pub fn no_value(mut self) -> Self {
        self.show_value = false;
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let quiet = t.color("muted-foreground");
        let size = if self.sm { TextRole::Xs } else { TextRole::Sm };
        let said = SharedString::from(percent(self.share, cx));
        let ground = |token: &str| Paint {
            ground: Some(t.color(token)),
            ..Default::default()
        };
        col()
            .id(self.id)
            .role(Role::ProgressIndicator)
            .aria_label(self.label.clone().unwrap_or_else(|| said.clone()))
            .aria_value(said.clone())
            .aria_numeric_value(self.share * 100.0)
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .w_full()
            .gap(t.px(12.0))
            .when(self.label.is_some() || self.show_value, |all| {
                all.child(
                    row()
                        .gap(t.px(12.0))
                        .children(self.label.map(|label| {
                            let label = div().min_w_0().text_role(&t, size).tabular().child(label);
                            match self.quiet {
                                true => label.text_color(quiet),
                                false => label.weight(&t, Weight::Medium),
                            }
                        }))
                        .when(self.show_value, |line| {
                            line.child(
                                div()
                                    .ml_auto()
                                    .flex_none()
                                    .text_role(&t, size)
                                    .tabular()
                                    .text_color(quiet)
                                    .child(said),
                            )
                        }),
                )
            })
            .child(bar(self.share as f32, t.px(4.0), ground("muted"), ground("primary")))
    }
}
