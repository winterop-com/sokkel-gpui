//! Steps (sokkel-ui `StepIndicator` and `WizardDialog`). The indicator shows the current place of the user in a series
//! of steps. The dialog lets the user complete one step at a time.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::{
    Dialog, DialogClose, DialogConfirm, DialogWidth, TextExt, TextRole, Tokens, Weight, col, focus_outline, icons,
    noted, phrase, pressable, ring, row, tokens,
    widgets::{dialog::Close, values::Change},
    word,
};

/// One step of a form that the user completes one step at a time.
#[derive(Clone)]
pub struct Step {
    label: SharedString,
    description: Option<SharedString>,
}

impl Step {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            description: None,
        }
    }

    /// What the step asks for. It shows below the label where the steps are in a column.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stands {
    Done,
    Current,
    Upcoming,
}

/// The steps, each with its number and its name. A completed step has a check, and a press goes back to it. The current
/// step is filled. In a row on a phone, only the current step shows its name. In a column, every step shows its name
/// and its description.
#[derive(IntoElement)]
pub struct StepIndicator {
    id: ElementId,
    steps: Vec<Step>,
    current: usize,
    vertical: bool,
    step: Option<Change<usize>>,
}

impl StepIndicator {
    /// `current` counts from 0.
    pub fn new(id: impl Into<ElementId>, steps: impl IntoIterator<Item = Step>, current: usize) -> Self {
        Self {
            id: id.into(),
            steps: steps.into_iter().collect(),
            current,
            vertical: false,
            step: None,
        }
    }

    /// Shows the steps in a column. A line joins them, in the primary color up to the current step.
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// Goes back to a completed step. Without it, the user cannot press the steps.
    pub fn on_step(mut self, step: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.step = Some(Rc::new(step));
        self
    }
}

const MARK: f32 = 20.0;

fn mark(at: usize, stands: Stands, t: &Tokens) -> gpui::Div {
    let face = row()
        .flex_none()
        .justify_center()
        .size(px(MARK))
        .rounded_full()
        .code_role(t, TextRole::TwoXs)
        .tabular();
    let number = (at + 1).to_string();
    match stands {
        Stands::Done => face
            .bg(t.color_at("primary", 0.15))
            .child(icons::CHECK.size(px(12.0)).ink(t.color("foreground"))),
        Stands::Current => face
            .bg(t.color("primary"))
            .text_color(t.color("primary-foreground"))
            .child(number),
        Stands::Upcoming => face
            .border_1()
            .border_color(t.color("border-strong"))
            .text_color(t.color("muted-foreground"))
            .child(number),
    }
}

impl RenderOnce for StepIndicator {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        window.with_id(id, |window| self.draw(window, cx))
    }
}

impl StepIndicator {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let count = self.steps.len();
        let args = [
            ("number", (self.current + 1).min(count).into()),
            ("total", count.into()),
        ];
        let label = phrase(cx, "stepIndicator.step", &args);
        let line = |done: bool| match done {
            true => t.color_at("primary", 0.4),
            false => t.color("border"),
        };
        let mut drawn: Vec<AnyElement> = Vec::new();
        for (at, step) in self.steps.into_iter().enumerate() {
            let stands = match at.cmp(&self.current) {
                std::cmp::Ordering::Less => Stands::Done,
                std::cmp::Ordering::Equal => Stands::Current,
                std::cmp::Ordering::Greater => Stands::Upcoming,
            };
            let here = stands == Stands::Current;
            let words = div()
                .text_role(&t, if self.vertical { TextRole::Body } else { TextRole::Help })
                .text_color(t.color(if here { "foreground" } else { "muted-foreground" }))
                .when(here, |words| words.weight(&t, Weight::Medium))
                .child(step.label.clone());
            let named = self.vertical || here || !t.phone;
            let words = match self.vertical {
                true => col()
                    .min_w_0()
                    .child(words)
                    .children(step.description.clone().map(|words| {
                        div()
                            .text_role(&t, TextRole::Help)
                            .text_color(t.color("muted-foreground"))
                            .child(words)
                    })),
                false => words.min_w_0().truncate(),
            };
            let face = |face: gpui::Stateful<gpui::Div>| {
                face.flex()
                    .min_w_0()
                    .py(px(2.0))
                    .map(|face| match self.vertical {
                        true => face.w_full().items_start().gap(px(12.0)),
                        false => face.items_center().gap(px(8.0)),
                    })
                    .child(mark(at, stands, &t))
                    .when(named, |face| face.child(words))
            };
            let press = self.step.clone().filter(|_| stands == Stands::Done);
            let face = match press {
                Some(go) => {
                    let (pressed, focus) = pressable(("step", at), step.label, window, cx);
                    let (radius, hover) = (t.length("radius-md"), t.color("hover"));
                    face(pressed)
                        .mx(px(-4.0))
                        .px(px(4.0))
                        .rounded(radius)
                        .hover(|face| face.bg(hover))
                        .when(focus.visible, |face| {
                            face.child(ring(focus_outline(&t), radius, px(0.0)))
                        })
                        .on_click(move |_, window, cx| go(&at, window, cx))
                        .into_any_element()
                }
                None => {
                    let shown = div().id(("step", at)).role(Role::ListItem).aria_label(step.label);
                    noted(face(shown), move |node| {
                        if here {
                            node.set_aria_current(gpui::accesskit::AriaCurrent::Step);
                        }
                    })
                    .into_any_element()
                }
            };
            drawn.push(if self.vertical {
                div()
                    .relative()
                    .when(at + 1 < count, |step| {
                        let down = div().absolute().top(px(24.0)).bottom_0().left(px(MARK / 2.0));
                        let down = down.w(px(1.0)).bg(line(stands == Stands::Done));
                        step.pb(px(20.0)).child(down)
                    })
                    .child(face)
                    .into_any_element()
            } else {
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .when(here, |step| step.flex_none())
                    .when(at > 0, |step| {
                        let wide = px(if t.phone { 16.0 } else { 24.0 });
                        let across = div().flex_none().h(px(1.0)).w(wide);
                        step.child(across.bg(line(at <= self.current)))
                    })
                    .child(face)
                    .into_any_element()
            });
        }
        div()
            .id("steps")
            .role(Role::Navigation)
            .aria_label(label)
            .w_full()
            .min_w_0()
            .flex()
            .map(|steps| match self.vertical {
                true => steps.flex_col(),
                false => steps.items_center().gap(px(8.0)),
            })
            .children(drawn)
    }
}

/// The step past the finish of a [`WizardDialog`], such as the progress of what it started.
struct After {
    step: Step,
    actions: Vec<AnyElement>,
}

/// A dialog that the user completes one step at a time. The steps are below its title, and its children are the body of
/// the current step. Back and Next are in the footer, and the last step has the button that finishes. Draw it only
/// while it is open, as for a [`Dialog`].
#[derive(IntoElement)]
pub struct WizardDialog {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    steps: Vec<Step>,
    current: usize,
    change: Change<usize>,
    finish: DialogConfirm,
    after: Option<After>,
    why: Option<SharedString>,
    width: DialogWidth,
    note: Option<AnyElement>,
    count: Option<AnyElement>,
    close: Option<Close>,
    children: Vec<AnyElement>,
}

impl WizardDialog {
    /// `finish` is the button of the last step. While it is busy, the user cannot move between the steps.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        steps: impl IntoIterator<Item = Step>,
        finish: DialogConfirm,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            steps: steps.into_iter().collect(),
            current: 0,
            change: Rc::new(|_, _, _| {}),
            finish,
            after: None,
            why: None,
            width: DialogWidth::Lg,
            note: None,
            count: None,
            close: None,
            children: Vec::new(),
        }
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// The current step, counted from 0.
    pub fn current(mut self, step: usize) -> Self {
        self.current = step;
        self
    }

    /// Called with the step to show next: from Next, from Back, or from a press on a completed step.
    pub fn on_current_change(mut self, change: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.change = Rc::new(change);
        self
    }

    /// Why the user cannot continue from the current step yet. Next is disabled and shows the reason.
    pub fn reason(mut self, why: impl Into<Option<SharedString>>) -> Self {
        self.why = why.into();
        self
    }

    /// Adds a last step, for the time after the user cannot go back any more. Its name is last, and it shows when
    /// `current` is the number of the other steps. It has no way back, and `actions` are the buttons in the footer.
    pub fn after(mut self, step: Step, actions: impl IntoIterator<Item = AnyElement>) -> Self {
        self.after = Some(After {
            step,
            actions: actions.into_iter().collect(),
        });
        self
    }

    pub fn width(mut self, width: DialogWidth) -> Self {
        self.width = width;
        self
    }

    /// Content at the start of the footer, in small words.
    pub fn note(mut self, note: impl IntoElement) -> Self {
        self.note = Some(note.into_any_element());
        self
    }

    /// The issue count of the current step, before the buttons.
    pub fn count(mut self, count: impl IntoElement) -> Self {
        self.count = Some(count.into_any_element());
        self
    }

    /// Called when the dialog asks to close. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl ParentElement for WizardDialog {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for WizardDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let count = self.steps.len();
        let finished = self.after.is_some() && self.current >= count;
        let current = if finished {
            count
        } else {
            self.current.min(count.saturating_sub(1))
        };
        let busy = self.finish.busy;
        let (extra, actions) = match self.after {
            Some(after) => (Some(after.step), after.actions),
            None => (None, Vec::new()),
        };
        let mut steps = StepIndicator::new("steps", self.steps.into_iter().chain(extra), current);
        if !finished && !busy {
            let change = self.change.clone();
            steps = steps.on_step(move |step, window, cx| change(step, window, cx));
        }
        let edge = t.color("border");
        let header = div()
            .mx(px(-16.0))
            .px(px(16.0))
            .py(px(10.0))
            .border_y_1()
            .border_color(edge)
            .child(steps);
        let mut dialog = Dialog::new(self.id, self.title)
            .width(self.width)
            .cancel_label(word(cx, "wizard.cancel"))
            .header(header);
        if finished {
            for action in actions {
                dialog = dialog.action(action);
            }
        } else {
            let last = current + 1 >= count;
            let change = self.change.clone();
            let confirm = match last {
                true => self.finish,
                false => DialogConfirm::new(word(cx, "wizard.next"), move |_, window, cx| {
                    change(&(current + 1), window, cx)
                }),
            };
            dialog = dialog.confirm(match self.why {
                Some(why) => confirm.reason(why),
                None => confirm,
            });
            if current > 0 {
                let change = self.change;
                dialog = dialog.back(move |_, window, cx| {
                    if !busy {
                        change(&(current - 1), window, cx)
                    }
                });
            }
        }
        if let Some(words) = self.description {
            dialog = dialog.description(words);
        }
        if let Some(note) = self.note {
            dialog = dialog.note(note);
        }
        if let Some(count) = self.count {
            dialog = dialog.count(count);
        }
        if let Some(close) = self.close {
            dialog = dialog.on_close(move |why, window, cx| close(why, window, cx));
        }
        dialog.children(self.children)
    }
}
