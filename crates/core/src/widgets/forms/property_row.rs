//! Property row (sokkel-design `parts/property-row`): the name of a property in a label column, and its control in the
//! other space. Thus all the controls of a group align.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, FocusHandle, SharedString, Window, div, prelude::*, px};

use super::Scrub;
use crate::within::{innermost, within};
use crate::{ControlSize, PaintExt, TextExt, TextRole, Tooltip, col, row, text::rule, tokens};

/// The label column's width of the rows inside a group, in px.
#[derive(Clone, Copy)]
struct LabelWidth(f32);

/// Property rows with little space between them, and label columns of the same width.
#[derive(IntoElement)]
pub struct PropertyGroup {
    width: f32,
    children: Vec<AnyElement>,
}

impl Default for PropertyGroup {
    fn default() -> Self {
        Self::new()
    }
}

impl PropertyGroup {
    pub fn new() -> Self {
        Self {
            width: 24.0,
            children: Vec::new(),
        }
    }

    /// The width of the label column in steps of 4. The default is 24 steps.
    pub fn label_width(mut self, steps: f32) -> Self {
        self.width = steps;
        self
    }
}

impl ParentElement for PropertyGroup {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for PropertyGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        within(
            LabelWidth(self.width * 4.0),
            col().w_full().min_w_0().gap(px(4.0)).children(self.children),
        )
    }
}

/// What the control in a row hands its label.
#[derive(Clone, Default)]
struct Label {
    scrub: Rc<RefCell<Option<Scrub>>>,
    focus: Rc<RefCell<Option<FocusHandle>>>,
}

/// Makes the label of the property row around the field being drawn its scrub handle. Nothing
/// outside a row.
pub(crate) fn row_scrub(cx: &App, scrub: Scrub) {
    if let Some(label) = innermost::<Label>(cx) {
        label.scrub.replace(Some(scrub));
    }
}

/// Sends a press on the label of the property row around the field being drawn to `focus`; the
/// first control in the row gets it. Nothing outside a row.
pub(crate) fn row_focus(cx: &App, focus: &FocusHandle) {
    if let Some(label) = innermost::<Label>(cx) {
        label.focus.borrow_mut().get_or_insert_with(|| focus.clone());
    }
}

#[derive(IntoElement)]
pub struct PropertyRow {
    id: ElementId,
    label: SharedString,
    mono: bool,
    required: bool,
    explain: Option<SharedString>,
    dense: bool,
    scrub: Option<Scrub>,
    children: Vec<AnyElement>,
}

impl PropertyRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            mono: false,
            required: false,
            explain: None,
            dense: false,
            scrub: None,
            children: Vec::new(),
        }
    }

    /// Shows the name in the code face, for the key of a setting.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// Marks the property with a star.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// What the property is, in a tooltip on its name.
    pub fn explain(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.explain = words.into();
        self
    }

    /// As high as an extra small control, for an inspector with less space.
    pub fn dense(mut self) -> Self {
        self.dense = true;
        self
    }

    /// Makes the label a handle that the user drags, for a control of the app's own. A bare number field that scrubs
    /// has its own handle.
    pub fn scrub(mut self, scrub: Scrub) -> Self {
        self.scrub = Some(scrub);
        self
    }
}

impl ParentElement for PropertyRow {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for PropertyRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let width = innermost::<LabelWidth>(cx).map_or(96.0, |width| width.0);
        let finger = t.length("spacing-finger");
        let tall = t.phone && !self.dense;
        let least = if self.dense { ControlSize::Xs } else { ControlSize::Sm };
        let slot = Label {
            scrub: Rc::new(RefCell::new(self.scrub)),
            focus: Rc::default(),
        };
        let control = row()
            .flex_1()
            .min_w_0()
            .when(tall, |c| c.min_h(finger))
            .children(self.children);
        // the control is laid out first and tells the label what it takes
        row()
            .flex_row_reverse()
            .w_full()
            .min_w_0()
            .min_h(least.height(&t))
            .gap(px(8.0))
            .when(tall, |r| r.items_start())
            .text_role(&t, TextRole::Xs)
            .child(within(slot.clone(), control))
            .child(
                div()
                    .flex_none()
                    .w(px(width))
                    .overflow_hidden()
                    .when(tall, |l| l.flex().items_center().h(finger))
                    .child(RowLabel {
                        id: self.id,
                        words: self.label,
                        mono: self.mono,
                        required: self.required,
                        explain: self.explain,
                        slot,
                    }),
            )
    }
}

#[derive(IntoElement)]
struct RowLabel {
    id: ElementId,
    words: SharedString,
    mono: bool,
    required: bool,
    explain: Option<SharedString>,
    slot: Label,
}

impl RenderOnce for RowLabel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let label = row()
            .id(self.id.clone())
            .relative()
            .max_w_full()
            .gap(px(2.0))
            .when(self.mono, |l| l.code_role(&t, TextRole::Xs))
            .paint(t.paint("property-row.base.rest.label"))
            .child(crate::probe(self.words.clone()))
            .child(div().min_w_0().truncate().child(self.words.clone()))
            .when(self.required, |l| {
                l.child(
                    div()
                        .flex_none()
                        .paint(t.paint("text-field.base.rest.requiredStar"))
                        .child("*"),
                )
            });
        let (scrub, focus) = (self.slot.scrub.take(), self.slot.focus.take());
        let label = match scrub {
            Some(scrub) => {
                let over = t.paint("property-row.base.scrub+hover.label");
                let label = label
                    .child(rule(self.words, px(3.0), t.color_at("faint", 0.6), true))
                    .hover(|l| l.paint(over));
                scrub.on(self.id.clone(), label, focus, window, cx)
            }
            None => label.when_some(focus, |l, focus| {
                l.on_click(move |_, window, cx| window.focus(&focus, cx))
            }),
        };
        match self.explain {
            Some(words) => Tooltip::new(words)
                .on((self.id, "explain"), false, label, window, cx)
                .into_any_element(),
            None => label.into_any_element(),
        }
    }
}
