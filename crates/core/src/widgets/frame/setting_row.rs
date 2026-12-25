//! One setting: its title, what it does, and the control that sets it, as the settings dialog
//! (sokkel-design `parts/settings-dialog`) and an app's own settings page draw it.

use gpui::{AnyElement, App, ElementId, Pixels, SharedString, Window, div, prelude::*, px};

use super::own_width;
use crate::{PaintExt, TextExt, TextRole, col, prose, row, tokens};

/// How wide a row must be for its control to stand at its end.
const WIDE: Pixels = px(512.0);

/// Where the control stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingLayout {
    /// At the end of a row 512 wide, under its words in a narrower one.
    #[default]
    Auto,
    /// At the end at every width, as a switch.
    Trailing,
    /// Under its words at every width, as a wide control.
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
        }
    }

    pub fn description(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.description = words.into();
        self
    }

    /// Under it all: what the setting needs, or what it changes elsewhere.
    pub fn note(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.note = words.into().map(|words| prose(words).into_any_element());
        self
    }

    /// A note that is a part of its own, such as a sentence with links.
    pub fn note_element(mut self, note: impl Into<Option<AnyElement>>) -> Self {
        self.note = note.into();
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
        let words = col()
            .flex_1()
            .min_w_0()
            .child(div().text_role(&t, TextRole::Action).child(self.title))
            .children(self.description.map(|words| {
                div()
                    .mt(px(2.0))
                    .text_role(&t, TextRole::Body)
                    .paint(paint("rowDescription"))
                    .child(prose(words))
            }));
        let line = px(t.role(TextRole::Body).line_height);
        // a switch is lower than the title's line and stands in the middle of it
        let control = self.control.map(|control| row().min_w_0().min_h(line).child(control));
        let body = if beside {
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
            .py(px(16.0))
            .gap(px(8.0))
            .child(ruler)
            .child(body)
            .children(self.note.map(|note| {
                row().child(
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
