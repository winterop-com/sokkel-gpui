//! The figure in the head of a panel, beside the title, and the change that a stat tile also uses.

use gpui::{App, Div, Hsla, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{ChangeWay, PaintExt, TextExt, TextRole, Weight, change_way, icons, row, tokens};

/// The main figure in the head of a panel: its value and unit, the change with its arrow, and the
/// comparison of the change. The comparison is cut when it is too long.
#[derive(Clone, IntoElement)]
pub struct PanelFigure {
    value: SharedString,
    unit: Option<SharedString>,
    change: Option<SharedString>,
    way: Option<ChangeWay>,
    good: Option<bool>,
    compared: Option<SharedString>,
}

impl PanelFigure {
    pub fn new(value: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            unit: None,
            change: None,
            way: None,
            good: None,
            compared: None,
        }
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// The change as text for a reader: `+40%`.
    pub fn change(mut self, change: impl Into<SharedString>) -> Self {
        self.change = Some(change.into());
        self
    }

    /// The direction of the change, when its sign does not show it.
    pub fn way(mut self, way: ChangeWay) -> Self {
        self.way = Some(way);
        self
    }

    /// Whether the change is good. Without it, the change is muted.
    pub fn good(mut self, good: bool) -> Self {
        self.good = Some(good);
        self
    }

    /// The comparison of the change: `vs. yesterday`.
    pub fn compared(mut self, words: impl Into<SharedString>) -> Self {
        self.compared = Some(words.into());
        self
    }
}

/// An arrow the way the change goes, and the change.
pub(crate) fn change_mark(change: SharedString, way: Option<ChangeWay>, ink: Hsla) -> Div {
    let icon = match way.unwrap_or_else(|| change_way(&change)) {
        ChangeWay::Up => icons::ARROW_UP_RIGHT,
        ChangeWay::Down => icons::ARROW_DOWN_RIGHT,
        ChangeWay::Flat => icons::ARROW_RIGHT,
    };
    row()
        .flex_none()
        .gap(px(2.0))
        .text_color(ink)
        .tabular()
        .child(icon.size(px(14.0)))
        .child(change)
}

impl RenderOnce for PanelFigure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |piece: &str| t.paint(&format!("dashboard-panel.base.rest.{piece}"));
        let ink = t.color(match self.good {
            None => "muted-foreground",
            Some(true) => "good-ink",
            Some(false) => "critical-ink",
        });
        row()
            .min_w_0()
            .gap(px(6.0))
            .text_role(&t, TextRole::Help)
            .child(
                row()
                    .flex_none()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_role(&t, TextRole::Body)
                            .weight(&t, Weight::Semibold)
                            .tabular()
                            .child(self.value),
                    )
                    .children(self.unit.map(|unit| div().paint(paint("figureUnit")).child(unit))),
            )
            .children(
                self.change
                    .map(|change| change_mark(change, self.way, ink).weight(&t, Weight::Medium)),
            )
            .children(
                self.compared
                    .map(|words| div().min_w_0().truncate().paint(paint("figureCompared")).child(words)),
            )
    }
}
