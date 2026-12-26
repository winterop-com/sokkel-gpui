//! Task card (sokkel-design `parts/task-card`): one task on a board. It shows the state of the task, who does it, the
//! thing that it is for, and its actions.

use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, App, Div, ElementId, Role, SharedString, Window, div, prelude::*, px, relative};
use serde::{Deserialize, Serialize};

use super::{Chip, DescriptionList, Fact, FactLayout};
use crate::parts::home_focus;
use crate::seconds::format_length;
use crate::widgets::field::halo;
use crate::{
    Button, ConfirmDialog, ControlSize, DialogConfirm, Icon, PaintExt, StatusColor, StatusLook, TextExt, TextRole,
    Tokens, Weight, clock, col, icons, row, tokens, word,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Pending,
    Executing,
    Paused,
    Done,
    Failed,
}

impl TaskState {
    fn look(self, cx: &App) -> StatusLook {
        let (key, color) = match self {
            Self::Pending => ("pending", StatusColor::Pending),
            Self::Executing => ("executing", StatusColor::Running),
            Self::Paused => ("paused", StatusColor::Warning),
            Self::Done => ("done", StatusColor::Good),
            Self::Failed => ("failed", StatusColor::Critical),
        };
        StatusLook::new(word(cx, &format!("taskCard.{key}")), color)
    }
}

/// The person or thing that does a task, or the thing that the task is for: a name and a small symbol.
pub struct TaskEnd {
    name: SharedString,
    glyph: Option<AnyElement>,
}

impl TaskEnd {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            glyph: None,
        }
    }

    pub fn icon(self, icon: Icon) -> Self {
        self.glyph(icon.size(px(16.0)))
    }

    /// The app's own symbol, such as the symbol of a track.
    pub fn glyph(mut self, glyph: impl IntoElement) -> Self {
        self.glyph = Some(glyph.into_any_element());
        self
    }

    fn draw(self) -> Div {
        row()
            .min_w_0()
            .gap(px(6.0))
            .children(self.glyph)
            .child(div().min_w_0().truncate().child(self.name))
    }
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// One of the buttons of a task.
pub struct TaskAction {
    label: SharedString,
    icon: Option<Icon>,
    primary: bool,
    destructive: bool,
    confirm: Option<SharedString>,
    confirm_detail: Option<SharedString>,
    confirm_label: Option<SharedString>,
    reason: Option<SharedString>,
    busy: bool,
    act: Act,
}

impl TaskAction {
    pub fn new(label: impl Into<SharedString>, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self {
            label: label.into(),
            icon: None,
            primary: false,
            destructive: false,
            confirm: None,
            confirm_detail: None,
            confirm_label: None,
            reason: None,
            busy: false,
            act: Rc::new(act),
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The most probable action, with a filled button.
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Asks this question before the action.
    pub fn confirm(mut self, question: impl Into<SharedString>) -> Self {
        self.confirm = Some(question.into());
        self
    }

    /// The effect of the action, below the question.
    pub fn confirm_detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.confirm_detail = Some(detail.into());
        self
    }

    /// The words of the answer, if they are not the words of the action.
    pub fn confirm_label(mut self, label: impl Into<SharedString>) -> Self {
        self.confirm_label = Some(label.into());
        self
    }

    /// Why the action is not available now.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
}

#[derive(IntoElement)]
pub struct TaskCard {
    id: ElementId,
    title: SharedString,
    code: Option<SharedString>,
    state: TaskState,
    started: Option<i64>,
    ended: Option<i64>,
    now: Option<i64>,
    elapsed: Option<i64>,
    from: Option<TaskEnd>,
    to: Option<TaskEnd>,
    facts: Vec<Fact>,
    actions: Vec<TaskAction>,
    selected: bool,
}

impl TaskCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, state: TaskState) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            code: None,
            state,
            started: None,
            ended: None,
            now: None,
            elapsed: None,
            from: None,
            to: None,
            facts: Vec::new(),
            actions: Vec::new(),
            selected: false,
        }
    }

    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// The start of the task, in milliseconds since the epoch. The elapsed time counts from here.
    pub fn started_at(mut self, at: impl Into<Option<i64>>) -> Self {
        self.started = at.into();
        self
    }

    /// The end of the task. The elapsed time stops here.
    pub fn ended_at(mut self, at: impl Into<Option<i64>>) -> Self {
        self.ended = at.into();
        self
    }

    /// The current time for a task in progress. The default is the time of the clock.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    /// The elapsed time, in place of the start of the task.
    pub fn elapsed(mut self, time: Duration) -> Self {
        self.elapsed = Some(time.as_millis() as i64);
        self
    }

    /// The person or thing that does the task.
    pub fn from(mut self, end: TaskEnd) -> Self {
        self.from = Some(end);
        self
    }

    /// The thing that the task is for.
    pub fn to(mut self, end: TaskEnd) -> Self {
        self.to = Some(end);
        self
    }

    pub fn facts(mut self, facts: impl IntoIterator<Item = Fact>) -> Self {
        self.facts = facts.into_iter().collect();
        self
    }

    pub fn action(mut self, action: TaskAction) -> Self {
        self.actions.push(action);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn time(&self, window: &mut Window, cx: &mut App) -> Option<i64> {
        if self.elapsed.is_some() {
            return self.elapsed;
        }
        let start = self.started?;
        let until = match self.ended.or(self.now) {
            Some(until) => until,
            None if self.state == TaskState::Executing => {
                clock((self.id.clone(), "clock"), Duration::from_secs(1), window, cx)
            }
            None => crate::now(cx),
        };
        Some(until - start)
    }
}

impl RenderOnce for TaskCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let elapsed = self.time(window, cx);
        let id = self.id;
        let quiet = t.color("muted-foreground");
        let code = |t: &Tokens| div().code_role(t, TextRole::Xs).text_color(quiet);
        let look = self.state.look(cx);
        let paint = t.paint(if self.selected {
            "task-card.base.selected.container"
        } else {
            "task-card.base.rest.container"
        });
        let radius = t.radius("surface");
        let named = self.title.clone();
        let time = elapsed.map(|elapsed| {
            let words = format_length(elapsed as f64 / 1000.0);
            code(&t)
                .id("elapsed")
                .role(Role::Label)
                .aria_label(format!("{} {words}", word(cx, "taskCard.elapsed")))
                .flex_none()
                .ml_auto()
                .child(words)
        });
        let head = row()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(3)
                    .min_w_0()
                    .truncate()
                    .weight(&t, Weight::Medium)
                    .child(self.title),
            )
            .children(
                self.code
                    .map(|words| code(&t).flex_none().max_w(relative(0.5)).truncate().child(words)),
            )
            .child(div().flex_none().child(Chip::look((id.clone(), "state"), look)))
            .children(time);
        let both = self.from.is_some() && self.to.is_some();
        let line = (self.from.is_some() || self.to.is_some()).then(|| {
            row()
                .min_w_0()
                .gap(px(8.0))
                .children(self.from.map(TaskEnd::draw))
                .when(both, |el| {
                    let arrow = div().id("to").role(Role::Label).aria_label(word(cx, "taskCard.to"));
                    el.child(arrow.flex_none().child(icons::ARROW_RIGHT.size(px(14.0)).ink(quiet)))
                })
                .children(self.to.map(TaskEnd::draw))
        });

        let asked = window.use_keyed_state((id.clone(), "asked"), cx, |_, _| None::<SharedString>);
        // a question goes with its action, and is not asked anew when one of that name returns
        let asks = asked.update(cx, |asked, _| {
            let still = |label: &SharedString| self.actions.iter().any(|action| action.label == *label);
            asked.take_if(|label| !still(label));
            asked.clone()
        });
        let home = home_focus(id.clone(), window, cx);
        let mut dialog = None;
        let buttons: Vec<Button> = self
            .actions
            .into_iter()
            .map(|action| {
                let act = action.act;
                if let Some(question) = action.confirm.clone().filter(|_| asks.as_ref() == Some(&action.label)) {
                    let (act, asked, done) = (act.clone(), asked.clone(), asked.clone());
                    let answer = action.confirm_label.unwrap_or_else(|| action.label.clone());
                    let confirm = DialogConfirm::new(answer, move |_, window, cx| {
                        done.update(cx, |asked, cx| {
                            *asked = None;
                            cx.notify();
                        });
                        act(window, cx);
                    });
                    let confirm = if action.destructive {
                        confirm.destructive()
                    } else {
                        confirm
                    };
                    let ask = ConfirmDialog::new((id.clone(), "confirm"), question, confirm)
                        .cancel_label(word(cx, "taskCard.keep"))
                        .on_close(move |_, _, cx| {
                            asked.update(cx, |asked, cx| {
                                *asked = None;
                                cx.notify();
                            })
                        });
                    dialog = Some(match action.confirm_detail {
                        Some(detail) => ask.detail(detail),
                        None => ask,
                    });
                }
                let (asked, label, asks) = (asked.clone(), action.label.clone(), action.confirm.is_some());
                Button::new((id.clone(), action.label.clone()), action.label)
                    .size(ControlSize::Sm)
                    .when(!action.primary && !action.destructive, |button| button.outline())
                    .when(action.destructive, |button| button.destructive())
                    .icon(action.icon)
                    .reason(action.reason)
                    .busy(action.busy)
                    .on_click(move |_, window, cx| {
                        if asks {
                            asked.update(cx, |asked, cx| {
                                *asked = Some(label.clone());
                                cx.notify();
                            });
                        } else {
                            act(window, cx);
                        }
                    })
            })
            .collect();
        col()
            .id(id)
            .track_focus(&home)
            .role(Role::Article)
            .aria_label(named)
            .relative()
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .p(px(12.0))
            .border_1()
            .rounded(radius)
            .text_role(&t, TextRole::Sm)
            .paint(paint)
            .child(head)
            .children(line)
            .when(!self.facts.is_empty(), |el| {
                el.child(DescriptionList::new(self.facts).layout(FactLayout::Row).small())
            })
            .when(!buttons.is_empty(), |el| {
                el.child(row().flex_wrap().pt(px(4.0)).gap(px(8.0)).children(buttons))
            })
            .children(dialog)
            .when_some(paint.ring, |el, (color, width)| el.child(halo(color, width, radius)))
    }
}
