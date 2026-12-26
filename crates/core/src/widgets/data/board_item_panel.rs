//! Board item panel (sokkel-design `parts/board-item-panel`): one work item as the tab of a side panel, and its
//! checklist as a section of its own.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::board::label_chip;
use super::pieces::progress_bar;
use super::{Badge, BadgeVariant, DescriptionList, Fact, KindColor, TermWidth, kind_of};
use crate::{
    CheckboxField, Icon, PaintExt, PanelSection, QuietWhen, TextExt, TextRole, col, phrase, row, tokens, word,
};

/// A step of a checklist that the user checked or cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepTick {
    pub step: usize,
    pub done: bool,
}

type StepChange = Rc<dyn Fn(&StepTick, &mut Window, &mut App)>;

/// The steps of an item. The user checks each step in its place.
#[derive(IntoElement)]
pub struct BoardChecklist {
    id: ElementId,
    steps: Vec<(SharedString, bool)>,
    change: Option<StepChange>,
    last: bool,
}

impl BoardChecklist {
    /// The words of each step, and whether it is done.
    pub fn new(id: impl Into<ElementId>, steps: impl IntoIterator<Item = (impl Into<SharedString>, bool)>) -> Self {
        Self {
            id: id.into(),
            steps: steps.into_iter().map(|(text, done)| (text.into(), done)).collect(),
            change: None,
            last: false,
        }
    }

    /// Called when the user checks or clears a step. Without it, the steps are read only.
    pub fn on_step_change(mut self, change: impl Fn(&StepTick, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// The last section of its panel, which has no line below it.
    pub fn last(mut self, last: bool) -> Self {
        self.last = last;
        self
    }
}

impl RenderOnce for BoardChecklist {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let done = self.steps.iter().filter(|(_, done)| *done).count();
        let total = self.steps.len();
        let title = phrase(
            cx,
            "boardChecklist.title",
            &[("done", done.into()), ("total", total.into())],
        );
        let paint = |piece: &str| t.paint(&format!("board-item-panel.base.rest.{piece}"));
        let share = if total == 0 { 0.0 } else { done as f32 / total as f32 };
        let bar = progress_bar(
            (self.id.clone(), "progress"),
            share,
            t.px(4.0),
            word(cx, "boardChecklist.progress"),
            format!("{}%", (share * 100.0).round()).into(),
            paint("progress"),
            paint("fill"),
        );
        let steps = self.steps.into_iter().enumerate().map(|(nth, (text, done))| {
            let field = CheckboxField::new((self.id.clone(), nth.to_string()), text)
                .checked(done)
                .quiet(QuietWhen::Checked);
            match self.change.clone() {
                Some(change) => field.on_change(move |done, window, cx| {
                    let tick = StepTick { step: nth, done: *done };
                    change(&tick, window, cx);
                }),
                None => field.disabled(true),
            }
        });
        PanelSection::new(title)
            .last(self.last)
            .child(bar)
            .child(col().mx(px(-4.0)).children(steps))
    }
}

#[derive(IntoElement)]
pub struct BoardItemPanel {
    id: ElementId,
    title: SharedString,
    code: Option<SharedString>,
    state: Option<(SharedString, Option<Icon>)>,
    labels: Vec<(SharedString, KindColor)>,
    description: Option<SharedString>,
    fields: Vec<Fact>,
    checklist: Vec<(SharedString, bool)>,
    change: Option<StepChange>,
    activity: Option<AnyElement>,
}

impl BoardItemPanel {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            code: None,
            state: None,
            labels: Vec::new(),
            description: None,
            fields: Vec::new(),
            checklist: Vec::new(),
            change: None,
            activity: None,
        }
    }

    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// The column of the item.
    pub fn state(mut self, label: impl Into<SharedString>, icon: impl Into<Option<Icon>>) -> Self {
        self.state = Some((label.into(), icon.into()));
        self
    }

    /// Adds a label after the others. Its color comes from its name.
    pub fn label(self, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        let color = kind_of(&name);
        self.colored_label(name, color)
    }

    pub fn colored_label(mut self, name: impl Into<SharedString>, color: KindColor) -> Self {
        self.labels.push((name.into(), color));
        self
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    pub fn fields(mut self, fields: impl IntoIterator<Item = Fact>) -> Self {
        self.fields = fields.into_iter().collect();
        self
    }

    /// The words of each step, and whether it is done.
    pub fn checklist(mut self, steps: impl IntoIterator<Item = (impl Into<SharedString>, bool)>) -> Self {
        self.checklist = steps.into_iter().map(|(text, done)| (text.into(), done)).collect();
        self
    }

    /// Called when the user checks or clears a step. Without it, the checklist is read only.
    pub fn on_checklist_change(mut self, change: impl Fn(&StepTick, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// The history of the item, such as a timeline.
    pub fn activity(mut self, activity: impl IntoElement) -> Self {
        self.activity = Some(activity.into_any_element());
        self
    }
}

impl RenderOnce for BoardItemPanel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |piece: &str| t.paint(&format!("board-item-panel.base.rest.{piece}"));
        let chips = (self.state.is_some() || !self.labels.is_empty()).then(|| {
            row()
                .flex_wrap()
                .gap(px(6.0))
                .children(self.state.map(|(label, icon)| {
                    Badge::new((self.id.clone(), "state"), label)
                        .variant(BadgeVariant::Secondary)
                        .icon(icon)
                }))
                .children(self.labels.into_iter().map(|(name, color)| label_chip(name, color, &t)))
        });
        let head = col()
            .flex_none()
            .justify_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .min_h(t.density("panel-head"))
            .border_b_1()
            .when_some(paint("head").rule, |el, rule| el.border_color(rule))
            .children(self.code.map(|code| {
                div()
                    .truncate()
                    .code_role(&t, TextRole::Xs)
                    .paint(paint("code"))
                    .child(code)
            }))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(2)
                    .text_role(&t, TextRole::DetailTitle)
                    .paint(paint("title"))
                    .child(self.title),
            )
            .children(chips);

        let after_fields = !self.checklist.is_empty() || self.activity.is_some();
        let description = self.description.map(|words| {
            let mut role = t.role(TextRole::Sm);
            role.line_height = 24.0;
            PanelSection::new(word(cx, "boardItemPanel.description"))
                .last(self.fields.is_empty() && !after_fields)
                .child(div().w_full().text_spec(&t, role).child(words))
        });
        let fields = (!self.fields.is_empty()).then(|| {
            PanelSection::new(word(cx, "boardItemPanel.fields"))
                .last(!after_fields)
                .child(DescriptionList::new(self.fields).term_width(TermWidth::Auto))
        });
        let checklist = (!self.checklist.is_empty()).then(|| {
            let mut list = BoardChecklist::new((self.id.clone(), "checklist"), self.checklist);
            list.change = self.change;
            list.last(self.activity.is_none())
        });
        let activity = self.activity.map(|activity| {
            PanelSection::new(word(cx, "boardItemPanel.activity"))
                .last(true)
                .child(activity)
        });
        col()
            .id(self.id)
            .w_full()
            .min_w_0()
            .text_role(&t, TextRole::Sm)
            .child(head)
            .children(description)
            .children(fields)
            .children(checklist)
            .children(activity)
    }
}
