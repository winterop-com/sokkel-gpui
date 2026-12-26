//! Cron field (sokkel-ui `CronField`): a schedule that the user types as a cron expression. Below it are the words for
//! the schedule and its next runs.

use std::rc::Rc;

use gpui::{App, Div, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::code_field::line;
use crate::cron::Cron;
use crate::dates::{day_words, on_clock};
use crate::{
    Field, Fielded, Issue, TextExt, TextField, TextRole, Tokens, Weight, Zone, col, focus_outline, live, locale, now,
    phrase, pressable, ring, row, spoken, tokens, widgets::values::Change, word, zone,
};

/// The words a schedule is read back in: the app's own, or [`Cron::describe`]'s.
type Describe = Rc<dyn Fn(&str, &App) -> Option<SharedString>>;

/// The field for a cron expression. A press on a preset fills in the expression. An expression that is not correct, or
/// that the app's server refuses, gets the issue mark. The list of runs keeps its rows, so the field never changes its
/// height.
#[derive(IntoElement)]
pub struct CronField {
    field: Field,
    value: SharedString,
    placeholder: Option<SharedString>,
    from: Option<i64>,
    count: usize,
    zone: Option<Zone>,
    zone_label: Option<SharedString>,
    runs: Option<Vec<i64>>,
    pending: bool,
    invalid: Option<SharedString>,
    read_only: bool,
    paused: bool,
    presets: Vec<(SharedString, SharedString)>,
    describe: Option<Describe>,
    change: Option<Change<SharedString>>,
}

impl CronField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label),
            value: SharedString::default(),
            placeholder: None,
            from: None,
            count: 5,
            zone: None,
            zone_label: None,
            runs: None,
            pending: false,
            invalid: None,
            read_only: false,
            paused: false,
            presets: Vec::new(),
            describe: None,
            change: None,
        }
    }

    pub fn value(mut self, expression: impl Into<SharedString>) -> Self {
        self.value = expression.into();
        self
    }

    /// Called with the expression when the user types it or chooses a preset.
    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// An example in the empty field, such as `0 2 * * *`.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The time to count the runs from, in milliseconds since the epoch. The default is the current time.
    pub fn from(mut self, at: i64) -> Self {
        self.from = Some(at);
        self
    }

    /// The number of runs in the list. The default is 5, and 0 shows no list.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// The time zone for the expression. The default is the app's zone. Its name shows beside the label.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// Other words for the time zone. An empty text shows nothing.
    pub fn zone_label(mut self, words: impl Into<SharedString>) -> Self {
        self.zone_label = Some(words.into());
        self
    }

    /// The next runs from the app's server, in place of those that the field finds itself. The field then uses the
    /// result of the server. If the server accepts an expression, it is correct, also if the field cannot read it.
    pub fn runs(mut self, runs: impl Into<Option<Vec<i64>>>) -> Self {
        self.runs = runs.into();
        self
    }

    /// The app waits for its server. The field's own runs show muted, and the field shows no issue of its own.
    pub fn runs_pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Why the app's server refused the expression.
    pub fn invalid(mut self, why: impl Into<Option<SharedString>>) -> Self {
        self.invalid = why.into();
        self
    }

    /// Shows a saved schedule: its expression, words and runs. The user cannot type in it.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// The schedule does not run. Words in the place of the runs tell this.
    pub fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }

    /// An expression that one press fills in, with its name: "Nightly".
    pub fn preset(mut self, label: impl Into<SharedString>, expression: impl Into<SharedString>) -> Self {
        self.presets.push((label.into(), expression.into()));
        self
    }

    /// The app's own words for an expression, or `None` for one that the app cannot read.
    pub fn describe(mut self, words: impl Fn(&str, &App) -> Option<SharedString> + 'static) -> Self {
        self.describe = Some(Rc::new(words));
        self
    }
}

impl Fielded for CronField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

/// `Fri 2026-11-06 02:00`, with the offset from UTC where there is one, so a change of clocks shows.
fn write_run(at: i64, zone: &Zone, cx: &App) -> String {
    let (day, minutes) = on_clock(at, zone);
    let name = day_words(day, "EEE", locale(cx));
    let time = format!("{name} {day} {:02}:{:02}", minutes / 60, minutes % 60);
    let offset = zone.offset_at(at) / 60_000;
    if offset == 0 && zone.name() == "UTC" {
        return time;
    }
    let sign = if offset < 0 { '-' } else { '+' };
    let size = offset.abs();
    format!("{time} {sign}{:02}:{:02}", size / 60, size % 60)
}

/// What the field says of an expression.
struct Reading {
    words: SharedString,
    runs: Vec<i64>,
    issue: Option<Issue>,
}

impl CronField {
    fn read(&self, left: bool, zone: &Zone, cx: &App) -> Reading {
        let nothing = |issue| Reading {
            words: SharedString::default(),
            runs: Vec::new(),
            issue,
        };
        if self.value.trim().is_empty() {
            let missing = self.field.required && left && !self.read_only;
            return nothing(missing.then(|| Issue::critical(word(cx, "cronField.missing"))));
        }
        if let Some(why) = self.invalid.clone().filter(|_| !self.pending) {
            return nothing(Some(Issue::critical(why)));
        }
        let cron = Cron::parse(&self.value);
        let own = |cron: &Cron| cron.describe(cx);
        let words = match &self.describe {
            Some(describe) => describe(&self.value, cx),
            None => cron.as_ref().map(own),
        };
        let words = words.unwrap_or_default();
        let told = self.runs.clone().filter(|_| !self.pending);
        if cron.is_none() && told.is_none() && !self.pending {
            let issue = Issue::critical(word(cx, "cronField.invalid")).detail(word(cx, "cronField.invalidDetail"));
            return Reading {
                words,
                ..nothing(Some(issue))
            };
        }
        let runs = told.unwrap_or_else(|| {
            let from = self.from.unwrap_or_else(|| now(cx));
            // one is counted where none is listed, to tell a schedule that never runs
            let count = self.count.max(1);
            cron.map(|cron| cron.next_runs(from, count, zone)).unwrap_or_default()
        });
        let never = runs.is_empty() && !self.paused && !self.pending;
        Reading {
            words: if never { word(cx, "cronField.never") } else { words },
            runs,
            issue: None,
        }
    }
}

fn list(runs: &[i64], count: usize, pending: bool, zone: &Zone, t: &Tokens, cx: &App) -> Div {
    let faint = t.color("faint");
    let title = phrase(cx, "cronField.next", &[("count", count.into())]);
    let rows = (0..count).map(|at| {
        let run = runs.get(at).map(|run| write_run(*run, zone, cx));
        let told = run.clone().unwrap_or_else(|| "\u{2014}".to_owned());
        row()
            .id(("run", at))
            .role(Role::ListItem)
            .aria_label(told.clone())
            .h(px(32.0))
            .gap(px(12.0))
            .px(px(12.0))
            .code_role(t, TextRole::Help)
            .tabular()
            .when(at > 0, |line| line.border_t_1().border_color(t.color("border")))
            .child(
                row()
                    .w(px(16.0))
                    .justify_end()
                    .text_color(faint)
                    .child((at + 1).to_string()),
            )
            .child(div().when(run.is_none(), |line| line.text_color(faint)).child(told))
    });
    let quiet = t.color("muted-foreground");
    col()
        .gap(px(6.0))
        .child(
            row()
                .gap(px(8.0))
                .text_role(t, TextRole::Help)
                .child(div().weight(t, Weight::Medium).text_color(quiet).child(title.clone()))
                .when(pending, |line| {
                    let words = div().text_color(faint).child(word(cx, "cronField.checking"));
                    line.child(live("checking", words))
                }),
        )
        .child(
            col()
                .id("runs")
                .role(Role::List)
                .aria_label(title)
                .rounded(t.radius("control"))
                .border_1()
                .border_color(t.color("border"))
                .when(pending, |list| list.text_color(quiet))
                .children(rows),
        )
}

impl RenderOnce for CronField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.field.id.clone();
        window.with_id(id, |window| self.draw(window, cx))
    }
}

impl CronField {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let line = line(
            "text",
            self.value.clone(),
            str::to_owned,
            self.change.clone(),
            window,
            cx,
        );
        let zone = self.zone.clone().unwrap_or_else(|| zone(cx));
        let reading = self.read(line.read(cx).left, &zone, cx);
        let named = self
            .zone_label
            .clone()
            .unwrap_or_else(|| SharedString::from(zone.name().to_owned()));
        let mut field = self.field.clone().issues(reading.issue);
        if field.hint.is_none() && !named.is_empty() {
            field = field.key_hint(named);
        }
        let shut = field.shut() || field.busy;
        let label = field.label.clone();
        let shown = if self.read_only {
            let empty = self.value.is_empty();
            let value = if empty { "\u{2014}".into() } else { self.value.clone() };
            let value = div()
                .id("value")
                .role(Role::Label)
                .aria_label(value.clone())
                .min_h(px(t.role(TextRole::Body).line_height))
                .code_role(&t, TextRole::Body)
                .when(empty, |line| line.text_color(t.color("faint")))
                .child(value);
            field
                .frame(div().relative().child(value), None, window, cx)
                .into_any_element()
        } else {
            let input = line.read(cx).input.clone();
            let mut text = TextField::new(&input, label.clone()).mono();
            if let Some(words) = &self.placeholder {
                text = text.placeholder(words.clone());
            }
            *text.field_mut() = field;
            text.into_any_element()
        };
        let presets = (!self.read_only && !self.presets.is_empty()).then(|| {
            let faces = self.presets.iter().enumerate().map(|(at, (label, expression))| {
                let on = *expression == self.value;
                let (face, focus) = pressable(("preset", at), label.clone(), window, cx);
                let radius = t.radius("chip");
                let ink = t.color(if on { "foreground" } else { "muted-foreground" });
                let (hover, over) = (t.color("hover"), t.color("foreground"));
                let (change, expression) = (self.change.clone(), expression.clone());
                face.aria_toggled(on.into())
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(radius)
                    .border_1()
                    .border_color(if on {
                        t.color_at("primary", 0.5)
                    } else {
                        t.color("border")
                    })
                    .text_role(&t, TextRole::Help)
                    .text_color(ink)
                    .map(|face| match on {
                        true => face.bg(t.color_at("primary", 0.1)),
                        false => face.hover(|face| face.bg(hover).text_color(over)),
                    })
                    .when(shut, |face| {
                        face.opacity(t.number("disabled-opacity")).cursor_not_allowed()
                    })
                    .when(focus.visible, |face| {
                        face.child(ring(focus_outline(&t), radius, px(1.0)))
                    })
                    .child(label.clone())
                    .on_click(move |_, window, cx| {
                        if let Some(change) = change.as_ref().filter(|_| !shut) {
                            change(&expression, window, cx);
                        }
                    })
            });
            let faces: Vec<_> = faces.collect();
            row().flex_wrap().gap(px(6.0)).children(faces)
        });
        let words = div()
            .min_h(px(t.role(TextRole::Body).line_height))
            .text_role(&t, TextRole::Body)
            .child(reading.words.clone());
        let below = if self.paused {
            let words = word(cx, "cronField.paused");
            (!words.is_empty()).then(|| {
                div()
                    .text_role(&t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child(words)
            })
        } else {
            (self.count > 0).then(|| list(&reading.runs, self.count, self.pending, &zone, &t, cx))
        };
        col()
            .id("cron")
            .role(Role::Group)
            .aria_label(label)
            .w_full()
            .min_w_0()
            .gap(px(12.0))
            .child(col().gap(px(6.0)).child(shown).children(presets))
            .child(spoken("words", reading.words).changes().around(words))
            .children(below)
    }
}
