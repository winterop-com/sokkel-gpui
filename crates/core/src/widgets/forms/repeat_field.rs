//! Repeat field (sokkel-design `parts/repeat-field`): how an event repeats, as a field in the form of the event.

use std::rc::Rc;

use gpui::{App, Div, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::repeat::{RepeatFrequency, RepeatRule, WORKING_DAYS, describe_repeat, first_weekday, weekday_of};
use crate::widgets::field::explain;
use crate::{
    DateField, Day, Fielded, NumberField, PaintExt, SelectField, SelectOption, TextExt, TextRole, Typed, WeekStart,
    Weight, col, focus, focus_outline, phrase, probe, ring, row, spoken, tokens, word,
};

type Tell = Rc<dyn Fn(Option<RepeatRule>, &mut Window, &mut App)>;

/// A weekday toggle, and the least a column of fields takes.
const TOGGLE: f32 = 32.0;
const COLUMN: f32 = 160.0;

/// A select with the common rules, whose names come from the first day of the event, and Custom. With Custom, the user
/// sets the number of days, weeks, months or years, and the weekdays. Then come the end of the rule, and the rule in
/// one line.
#[derive(IntoElement)]
pub struct RepeatField {
    id: ElementId,
    value: Option<RepeatRule>,
    first: Day,
    week_start: WeekStart,
    today: Option<Day>,
    disabled: bool,
    reason: Option<SharedString>,
    change: Option<Tell>,
}

impl RepeatField {
    /// `first` is the first day of the event. The names of the common rules come from it.
    pub fn new(id: impl Into<ElementId>, first: Day) -> Self {
        Self {
            id: id.into(),
            value: None,
            first,
            week_start: WeekStart::default(),
            today: None,
            disabled: false,
            reason: None,
            change: None,
        }
    }

    /// The rule, or `None` for an event that does not repeat.
    pub fn value(mut self, rule: impl Into<Option<RepeatRule>>) -> Self {
        self.value = rule.into();
        self
    }

    /// The first weekday of the toggles and of the calendar for the last day.
    pub fn week_start(mut self, week_start: WeekStart) -> Self {
        self.week_start = week_start;
        self
    }

    /// The day with the mark for today in the calendar for the last day.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot change the field now, in a tooltip. Tab still reaches the field.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&Option<RepeatRule>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(move |rule, window, cx| change(&rule, window, cx)));
        self
    }
}

/// The ready choice a rule is, or `custom` for any other.
fn choice_of(rule: Option<&RepeatRule>, first: Day) -> &'static str {
    match rule {
        None => "never",
        Some(rule) if rule.every() != 1 => "custom",
        Some(rule) if rule.is_working_days(first) => "weekdays",
        Some(rule)
            if rule.frequency == RepeatFrequency::Weekly
                && rule.falls_on(first, WeekStart::Monday) != [weekday_of(first)] =>
        {
            "custom"
        }
        Some(rule) => rule.frequency.id(),
    }
}

/// The rule after a choice, with the end the one before had.
fn chosen(choice: &str, before: Option<&RepeatRule>, first: Day) -> Option<RepeatRule> {
    let ready = |frequency: RepeatFrequency| RepeatRule {
        until: before.and_then(|rule| rule.until),
        count: before.and_then(|rule| rule.count),
        ..RepeatRule::new(frequency)
    };
    match choice {
        "never" => None,
        "custom" => {
            let fresh = || RepeatRule::new(RepeatFrequency::Weekly).weekdays([weekday_of(first)]);
            Some(before.cloned().unwrap_or_else(fresh))
        }
        "weekdays" => Some(ready(RepeatFrequency::Weekly).weekdays(WORKING_DAYS)),
        id => RepeatFrequency::ALL
            .into_iter()
            .find(|frequency| frequency.id() == id)
            .map(ready),
    }
}

/// Two fields beside each other, or under each other where they would be too narrow.
fn pair(first: impl IntoElement, second: Option<impl IntoElement>) -> Div {
    let cell = || div().flex_grow(1.0).flex_basis(px(COLUMN)).min_w_0();
    row()
        .w_full()
        .flex_wrap()
        .items_start()
        .gap(px(24.0))
        .child(cell().child(first))
        .child(cell().children(second))
}

impl RenderOnce for RepeatField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            value,
            first,
            week_start,
            disabled,
            reason,
            ..
        } = self;
        let disabled = disabled || reason.is_some();
        let t = tokens(window, cx);
        let custom_open = window.use_keyed_state((id.clone(), "custom"), cx, |_, _| false);
        let choice = match value.is_some() && *custom_open.read(cx) {
            true => "custom",
            false => choice_of(value.as_ref(), first),
        };
        let change: Tell = self.change.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let say = |name: &str| word(cx, &format!("repeatField.{name}"));
        let option = |name: &'static str, words: SharedString| SelectOption::new(name, words);

        let options = [
            option("never", say("never")),
            option("daily", say("daily")),
            option("weekdays", say("weekdays")),
            option("weekly", phrase(cx, "repeatField.weekly", &[("date", first.into())])),
            option(
                "monthly",
                phrase(cx, "repeatField.monthly", &[("day", (first.ymd().2 as usize).into())]),
            ),
            option("yearly", phrase(cx, "repeatField.yearly", &[("date", first.into())])),
            option("custom", say("custom")),
        ];
        let picks = {
            let (before, change, custom_open) = (value.clone(), change.clone(), custom_open.clone());
            SelectField::new((id.clone(), "choice"), say("label"), options)
                .value(SharedString::from(choice))
                .disabled(disabled)
                .on_change(move |next, window, cx| {
                    custom_open.update(cx, |open, cx| {
                        *open = next.as_ref() == "custom";
                        cx.notify();
                    });
                    change(chosen(next, before.as_ref(), first), window, cx);
                })
        };
        let own = id.clone();
        let whole = col().w_full().min_w_0().gap(px(12.0)).child(picks);
        let Some(rule) = value else {
            return explain((&own, &say("label")), reason, whole, window, cx);
        };

        // hears a changed copy of the rule
        let edit = |act: fn(&mut RepeatRule, u32)| {
            let (rule, change, custom_open) = (rule.clone(), change.clone(), custom_open.clone());
            let custom = choice == "custom";
            move |to: u32, window: &mut Window, cx: &mut App| {
                // a rule on its way through one that has a name, as 12 days through 1, stays custom
                custom_open.update(cx, |open, _| *open = custom);
                let mut next = rule.clone();
                act(&mut next, to);
                change(Some(next), window, cx);
            }
        };
        let number = |name: &'static str, label: &str, value: u32, max: f64, act: fn(&mut RepeatRule, u32)| {
            let edit = edit(act);
            NumberField::new((id.clone(), name), say(label))
                .integer()
                .stepper()
                .min(1.0)
                .max(max)
                .required(true)
                .disabled(disabled)
                .value(f64::from(value))
                .on_change(move |to: &Option<f64>, window, cx| {
                    // a number out of bounds stays typed, and the rule as it was
                    if let Some(to) = to.filter(|to| to.fract() == 0.0 && (1.0..=max).contains(to)) {
                        edit(to as u32, window, cx);
                    }
                })
        };

        let custom = (choice == "custom").then(|| {
            let every = rule.every();
            let periods = RepeatFrequency::ALL.map(|frequency| {
                let unit = match frequency {
                    RepeatFrequency::Daily => "days",
                    RepeatFrequency::Weekly => "weeks",
                    RepeatFrequency::Monthly => "months",
                    RepeatFrequency::Yearly => "years",
                };
                let words = phrase(
                    cx,
                    &format!("repeatField.{unit}"),
                    &[("count", (every as usize).into())],
                );
                option(frequency.id(), words)
            });
            let edit = edit(|rule, at| rule.frequency = RepeatFrequency::ALL[at as usize]);
            let period = SelectField::new((id.clone(), "period"), say("period"), periods)
                .value(SharedString::from(rule.frequency.id()))
                .disabled(disabled)
                .on_change(move |next, window, cx| {
                    let at = RepeatFrequency::ALL.iter().position(|one| one.id() == next.as_ref());
                    edit(at.unwrap_or(0) as u32, window, cx);
                });
            pair(
                number("every", "every", every, 99.0, |rule, to| rule.interval = to),
                Some(period),
            )
        });

        let ends = match (rule.until, rule.count) {
            (Some(_), _) => "on",
            (_, Some(_)) => "after",
            _ => "never",
        };
        let ending = {
            let (rule, change) = (rule.clone(), change.clone());
            let options = [
                option("never", say("endsNever")),
                option("on", say("endsOn")),
                option("after", say("endsAfter")),
            ];
            SelectField::new((id.clone(), "ends"), say("ends"), options)
                .value(SharedString::from(ends))
                .disabled(disabled)
                .on_change(move |next, window, cx| {
                    let next = RepeatRule {
                        until: (next.as_ref() == "on").then(|| first.plus_months(1)),
                        count: (next.as_ref() == "after").then_some(10),
                        ..rule.clone()
                    };
                    change(Some(next), window, cx);
                })
        };
        let last = rule.until.map(|until| {
            let (rule, change) = (rule.clone(), change.clone());
            DateField::new((id.clone(), "until"), say("until"))
                .min(first)
                .week_start(week_start)
                .when_some(self.today, |f, today| f.today(today))
                .required(true)
                .disabled(disabled)
                .value(until)
                .on_change(move |to: &Option<Day>, window, cx| {
                    if to.is_some() {
                        let next = RepeatRule {
                            until: *to,
                            ..rule.clone()
                        };
                        change(Some(next), window, cx);
                    }
                })
                .into_any_element()
        });
        let end = last.or_else(|| {
            let count = rule.count?;
            let field = number("count", "count", count, 999.0, |rule, to| rule.count = Some(to));
            Some(field.into_any_element())
        });

        let line = describe_repeat(&rule, first, week_start, cx);
        let toggles = (choice == "custom" && rule.frequency == RepeatFrequency::Weekly).then(|| Weekdays {
            id: id.clone(),
            chosen: rule.falls_on(first, week_start),
            week_start,
            disabled,
            change: Rc::new(move |weekdays, window, cx| {
                let next = RepeatRule {
                    weekdays,
                    ..rule.clone()
                };
                change(Some(next), window, cx);
            }),
        });
        let whole = whole.children(custom).children(toggles).child(pair(ending, end)).child(
            div()
                .text_role(&t, TextRole::Sm)
                .paint(t.paint("repeat-field.base.rest.summary"))
                .child(spoken((id, "line"), line.clone()).changes().around(line)),
        );
        explain((&own, &say("label")), reason, whole, window, cx)
    }
}

/// On, over a round toggle for each weekday from the week's first.
#[derive(IntoElement)]
struct Weekdays {
    id: ElementId,
    chosen: Vec<u32>,
    week_start: WeekStart,
    disabled: bool,
    change: Rc<dyn Fn(Vec<u32>, &mut Window, &mut App)>,
}

impl RenderOnce for Weekdays {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let label = word(cx, "repeatField.on");
        let radius = px(TOGGLE / 2.0);
        let days = (0..7).map(|at| {
            let day = (at + first_weekday(self.week_start)) % 7;
            let on = self.chosen.contains(&day);
            let said = |name: &str| phrase(cx, name, &[("day", day.to_string().into())]);
            let (short, name) = (said("repeatField.weekday"), said("repeatField.weekdayName"));
            // the last weekday pressed stays pressed
            let next: Vec<u32> = match on {
                true => self.chosen.iter().copied().filter(|one| *one != day).collect(),
                false => self.chosen.iter().copied().chain([day]).collect(),
            };
            let change = self.change.clone();
            let toggle = div()
                .id((self.id.clone(), format!("day {day}")))
                .role(Role::Button)
                .aria_label(name.clone())
                .aria_toggled(on.into())
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .square(px(TOGGLE))
                .rounded(radius)
                .border_1()
                .text_role(&t, TextRole::Xs)
                .weight(&t, Weight::Medium)
                .paint(t.paint(match on {
                    true => "repeat-field.base.pressed.weekdays",
                    false => "repeat-field.base.rest.weekdays",
                }))
                .child(short)
                .child(probe(name));
            (day, on, next, change, toggle)
        });
        let days: Vec<_> = days.collect();
        let days = days.into_iter().map(|(day, on, next, change, toggle)| {
            if self.disabled {
                return toggle.opacity(t.number("disabled-opacity"));
            }
            let focus = focus((self.id.clone(), format!("day {day}")), window, cx);
            toggle
                .cursor_pointer()
                .track_focus(&focus.handle.tab_stop(true))
                .when(!on, |b| b.hover(|b| b.bg(t.color("hover"))))
                .when(!next.is_empty(), |b| {
                    b.on_click(move |_, window, cx| change(next.clone(), window, cx))
                })
                .when(focus.visible, |b| b.child(ring(focus_outline(&t), radius, px(1.0))))
        });
        let days: Vec<_> = days.collect();
        col()
            .gap(px(8.0))
            .child(
                div()
                    .text_role(&t, TextRole::Sm)
                    .weight(&t, Weight::Medium)
                    .child(label.clone()),
            )
            .child(
                row()
                    .id((self.id, "weekdays"))
                    .role(Role::Group)
                    .aria_label(label)
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(days),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ready_rule_keeps_the_end_and_a_choice_is_read_back() {
        let first = Day::parse("2026-12-03").expect("a day");
        let monthly = RepeatRule::new(RepeatFrequency::Monthly).count(4);
        for id in ["never", "daily", "weekdays", "weekly", "monthly", "yearly"] {
            let rule = chosen(id, Some(&monthly), first);
            assert_eq!(choice_of(rule.as_ref(), first), id);
            assert_eq!(
                rule.and_then(|rule| rule.count),
                (id != "never").then_some(4),
                "{id} keeps its end"
            );
        }
        assert_eq!(choice_of(Some(&monthly.interval(2)), first), "custom");
        let fresh = chosen("custom", None, first).expect("a rule");
        assert_eq!(fresh.weekdays, [4], "the first day's weekday");
    }
}
