//! Period picker (sokkel-design `parts/period-picker`): the period of a report. The user chooses one of the recent
//! periods, or types the id of another one.

use std::rc::Rc;

use gpui::{App, Context, ElementId, Entity, FocusHandle, SharedString, Subscription, Window, prelude::*, px};

use crate::periods::{PeriodType, PeriodWords, parse_period, recent_periods};
use crate::widgets::values::{Change, Follow};
use crate::{Day, Field, Fielded, InputEvent, InputState, Issue, Select, SelectOption, TextField, col, focus, word};

/// The typed id, kept while a listed period stands in its place.
struct Typing {
    /// Whether Other period is chosen, whatever the app's value is meanwhile.
    on: bool,
    input: Entity<InputState>,
    kind: PeriodType,
    value: Follow<Option<SharedString>>,
    told: Option<SharedString>,
    change: Option<Change<Option<SharedString>>>,
    _heard: Subscription,
}

impl Typing {
    fn new(kind: PeriodType, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let heard = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.read(window, cx);
            }
        });
        Self {
            on: false,
            input,
            kind,
            value: Follow::new(None),
            told: None,
            change: None,
            _heard: heard,
        }
    }

    fn set(&mut self, value: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if value != *self.value.now() {
            self.value.say(value.clone());
            if let Some(change) = self.change.clone() {
                change(&value, window, cx);
            }
        }
    }

    fn named(&self, cx: &App) -> Option<SharedString> {
        let text = self.input.read(cx).value();
        parse_period(&text, Some(self.kind)).map(|period| period.id.into())
    }

    /// The period the text names becomes the value, and none while it names none.
    fn read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set(self.named(cx), window, cx);
    }
}

/// Stands for the typed id among the listed ones.
const OTHER: &str = "other";

#[derive(IntoElement)]
pub struct PeriodPicker {
    field: Field,
    kind: PeriodType,
    value: Option<SharedString>,
    today: Option<Day>,
    count: Option<usize>,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
    change: Option<Change<Option<SharedString>>>,
    issue: Option<Change<Option<Issue>>>,
    focus: Option<FocusHandle>,
}

impl Fielded for PeriodPicker {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl PeriodPicker {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: PeriodType) -> Self {
        Self {
            field: Field::new(id, label),
            kind,
            value: None,
            today: None,
            count: None,
            open: None,
            default_open: false,
            open_change: None,
            change: None,
            issue: None,
            focus: None,
        }
    }

    /// The id of the period, such as `2026W45`.
    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.value = value.into();
        self
    }

    /// A day in the newest period. The default is the day of the clock.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    /// The number of recent periods in the list. The default depends on the type.
    pub fn count(mut self, count: impl Into<Option<usize>>) -> Self {
        self.count = count.into();
        self
    }

    /// Whether the list is open, when the app controls it. Use it together with [`PeriodPicker::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }

    pub fn on_change(mut self, change: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Called with the issue of a typed id, and with `None` when the id is correct. A form can use it to prevent its
    /// submit.
    pub fn on_issue(mut self, told: impl Fn(&Option<Issue>, &mut Window, &mut App) + 'static) -> Self {
        self.issue = Some(Rc::new(told));
        self
    }

    /// The focus handle, for a part that moves the focus here, as the issue count of a form does.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }
}

impl RenderOnce for PeriodPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let kind = self.kind;
        let count = self.count.unwrap_or_else(|| kind.recent());
        let periods = recent_periods(kind, self.today.unwrap_or_else(|| crate::today(cx)), count);
        let words = PeriodWords::from_catalog(cx);
        let field = self.field;
        let typing = window.use_keyed_state((field.id.clone(), "typing"), cx, |window, cx| {
            Typing::new(kind, window, cx)
        });
        typing.update(cx, |typing, cx| {
            typing.kind = kind;
            typing.change = self.change;
            if typing.value.changed(&self.value) {
                // one the list does not hold is typed
                typing.on = self
                    .value
                    .as_ref()
                    .is_some_and(|value| periods.iter().all(|period| period.id != value.as_ref()));
                if let Some(value) = self.value.clone().filter(|_| typing.on) {
                    typing.input.update(cx, |input, cx| input.set_value(value, window, cx));
                }
            }
        });
        let (on, input) = {
            let typing = typing.read(cx);
            (typing.on, typing.input.clone())
        };

        let options = periods
            .iter()
            .map(|period| SelectOption::new(period.id.clone(), words.label(period)).detail(period.id.clone()))
            .chain([SelectOption::new(OTHER, word(cx, "periodPicker.other")).apart()]);
        let handle = self
            .focus
            .unwrap_or_else(|| focus((field.id.clone(), "control"), window, cx).handle);
        let picks = typing.clone();
        let select = Select::new((field.id.clone(), "select"), field.label.clone(), options)
            .full()
            .under()
            .codes()
            .placeholder(word(cx, "periodPicker.placeholder"))
            .value(if on { Some(OTHER.into()) } else { self.value })
            .default_open(self.default_open)
            .when_some(self.open, Select::open)
            .when_some(self.open_change, |select, change| {
                select.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .held_by(&field, handle.clone())
            .on_change(move |value, window, cx| {
                picks.update(cx, |typing, cx| {
                    typing.on = value.as_ref() == OTHER;
                    // the period chosen stands until the text names another
                    let next = if typing.on {
                        typing.named(cx)
                    } else {
                        Some(value.clone())
                    };
                    match next {
                        Some(next) => typing.set(Some(next), window, cx),
                        None => cx.notify(),
                    }
                });
            });

        let text = input.read(cx).value();
        let issue = (on && !text.trim().is_empty())
            .then(|| words.issue(&text, kind))
            .flatten()
            .map(SharedString::from);
        if let Some(tell) = self.issue
            && typing.read(cx).told != issue
        {
            typing.update(cx, |typing, _| typing.told = issue.clone());
            let issue = issue.clone().map(Issue::critical);
            window.defer(cx, move |window, cx| tell(&issue, window, cx));
        }
        let typed = on.then(|| {
            if input.read(cx).presentation().placeholder() != kind.example() {
                input.update(cx, |input, cx| input.set_placeholder(kind.example(), window, cx));
            }
            TextField::new(&input, word(cx, "periodPicker.typed"))
                .hide_label()
                .mono()
                .disabled(field.shut())
                .error(issue)
        });
        let mut framed = field.clone();
        framed.mark_first |= on;
        let control = col().relative().w_full().gap(px(6.0)).child(select).children(typed);
        let framed = framed.frame(control, Some(handle), window, cx).gap(px(6.0));
        field.explain(framed, window, cx)
    }
}
