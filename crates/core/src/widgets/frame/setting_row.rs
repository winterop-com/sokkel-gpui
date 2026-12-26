//! One setting: its title, its effect, and the control that sets it. The settings dialog (sokkel-design
//! `parts/settings-dialog`) and an app's own settings page use it.

use gpui::{AnyElement, App, ElementId, Pixels, SharedString, Window, div, prelude::*, px};

use super::own_width;
use crate::{PaintExt, TextExt, TextRole, col, probe, prose, row, spoken, tokens};

/// How wide a row must be for its control to stand at its end.
const WIDE: Pixels = px(512.0);

/// The position of the control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingLayout {
    /// At the end of the row from a width of 512, and below the words in a narrower one.
    #[default]
    Auto,
    /// At the end at every width, as for a switch.
    Trailing,
    /// Below the words at every width, as for a wide control.
    Below,
}

#[derive(IntoElement)]
pub struct SettingRow {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    note: Option<AnyElement>,
    control: Option<AnyElement>,
    layout: SettingLayout,
    error: Option<SharedString>,
    dense: bool,
}

impl SettingRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            note: None,
            control: None,
            layout: SettingLayout::Auto,
            error: None,
            dense: false,
        }
    }

    pub fn description(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.description = words.into();
        self
    }

    /// A note at the bottom: what the setting needs, or what it changes in other places.
    pub fn note(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.note = words.into().map(|words| prose(words).into_any_element());
        self
    }

    /// A note that is a component of its own, such as a sentence with links.
    pub fn note_element(mut self, note: impl Into<Option<AnyElement>>) -> Self {
        self.note = note.into();
        self
    }

    /// Why the setting does not work now, below its words.
    pub fn error(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.error = words.into();
        self
    }

    /// As low as a row of the current density, with the description in small text and the control in the vertical
    /// center. Use it for a [`SettingCard`](crate::SettingCard), or for many rows in a small window.
    pub fn dense(mut self) -> Self {
        self.dense = true;
        self
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    pub fn layout(mut self, layout: SettingLayout) -> Self {
        self.layout = layout;
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |piece: &str| t.paint(&format!("settings-dialog.base.rest.{piece}"));
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let beside = match self.layout {
            SettingLayout::Auto => width.is_none_or(|width| width >= WIDE),
            SettingLayout::Trailing => true,
            SettingLayout::Below => false,
        };
        let dense = self.dense;
        // over and under a dense row's words, which make it as tall as any row
        let over = (t.density("row") - px(t.role(TextRole::Body).line_height)).max(px(0.0)) / 2.0;
        let words = col()
            .flex_1()
            .min_w_0()
            .child(div().text_role(&t, TextRole::Action).child(self.title))
            .children(self.description.map(|words| {
                div()
                    .mt(px(2.0))
                    .text_role(&t, if dense { TextRole::Help } else { TextRole::Body })
                    .paint(paint("rowDescription"))
                    .child(prose(words))
            }))
            .children(self.error.map(|error| {
                spoken("error", error.clone()).urgent(true).around(
                    div()
                        .relative()
                        .mt(px(2.0))
                        .text_role(&t, TextRole::Help)
                        .paint(t.paint("settings-page.base.rest.rowError"))
                        .child(probe(error.clone()))
                        .child(prose(error)),
                )
            }));
        let line = px(t.role(TextRole::Body).line_height);
        // a switch is lower than the title's line and stands in the middle of it
        let control = self.control.map(|control| row().min_w_0().min_h(line).child(control));
        let body = if beside && dense {
            row()
                .gap(px(16.0))
                .child(words.py(over))
                .children(control.map(|control| control.flex_none().max_w_3_5().py(px(6.0))))
        } else if beside {
            row()
                .items_start()
                .gap(px(32.0))
                .child(words)
                .children(control.map(|control| control.flex_none().max_w_3_5()))
        } else {
            col()
                .items_stretch()
                .gap(px(12.0))
                .child(words.flex_none())
                .children(control)
        };
        col()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .map(|r| match (dense, beside) {
                (true, true) => r,
                (true, false) => r.py(over),
                _ => r.py(px(16.0)),
            })
            .gap(px(8.0))
            .child(ruler)
            .child(body)
            .children(self.note.map(|note| {
                row().when(dense && beside, |note| note.pb(over)).child(
                    div()
                        .min_w_0()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(t.radius("control"))
                        .text_role(&t, TextRole::Help)
                        .paint(paint("rowNote"))
                        .child(note),
                )
            }))
    }
}
