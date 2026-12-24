//! The goals people set, each read live: how far along it is, whether it is on pace, and its line
//! toward the target.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, Focusable as _, SharedString, Window, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Button, ControlSize, DateField, Day, Dialog, DialogClose, DialogConfirm, Empty, Fielded, IconButton, InputState,
    NumberField, PageHeader, SelectField, SelectOption, TextField, Toast, ToastKind, Typed, col, icons, today,
};
use sokkel_gpui_charts::{ChartStep, DashboardGrid, Fill, PanelSeries, PanelSpan, StatPanel, TimeSeriesPanel};
use tidevann_shared::Frame;

use crate::app::{Analytics, Hand, ME};
use crate::days::{long_day, named, short_day, start_of};
use crate::dialogs::Asked;
use crate::model::{Goal, METRICS, Metric, Money, PLANS, Plan, REGIONS, Region, keyed};
use crate::panels::save;
use crate::parts::{ALL, plan_options, region_options};
use crate::progress::{Progress, figures, progress};
use crate::reads::Reads;

fn counts_money(metric: Metric) -> bool {
    matches!(metric, Metric::Mrr | Metric::Revenue)
}

fn write(metric: Metric, money: Money) -> impl Fn(f64) -> String + Copy + 'static {
    move |value| match counts_money(metric) {
        true => money.short(value),
        false => locale_number(value.round()),
    }
}

pub fn draw(app: &Analytics, reads: &Rc<Reads>, hand: &Hand) -> [AnyElement; 2] {
    let new = |id: &'static str, label: &'static str| {
        Button::new(id, label).on_click(hand.press(|app, window, cx| app.ask_goal(None, window, cx)))
    };
    let header = PageHeader::new("header", "Goals")
        .description("Targets read live as the figures move.")
        .action(new("new", "New").icon(icons::PLUS));
    let goals = app.goals.rows();
    let page = if goals.is_empty() {
        Empty::new("none", "No goals yet")
            .description("Set a target for MRR, revenue, teams or sign-ups, and see it fill as the figures move.")
            .action(new("first", "New goal").outline().size(ControlSize::Sm))
            .into_any_element()
    } else {
        let stand = reads.goals.read(goals.to_vec(), |goals| {
            Rc::new(goals.iter().map(|goal| progress(&reads.world, goal)).collect())
        });
        let grid = goals.iter().zip(stand.iter());
        let grid = grid.fold(DashboardGrid::new("goals"), |grid, (goal, at)| {
            grid.panel(PanelSpan::Third, tile(goal, at, reads.money))
                .panel(PanelSpan::TwoThirds, line(goal, at, reads.money, hand))
        });
        grid.into_any_element()
    };
    [header.into_any_element(), page]
}

fn tile(goal: &Goal, at: &Progress, money: Money) -> StatPanel {
    let well = at.done || at.on_track;
    let state = match (at.done, at.over, at.on_track) {
        (true, ..) => "reached",
        (_, true, _) => "missed",
        (_, _, true) => "on pace",
        _ => "behind pace",
    };
    StatPanel::new(format!("{}-tile", goal.id), goal.name.clone(), at.current)
        .format(write(goal.metric, money))
        .color(if well { "good" } else { "warning" })
        .target(goal.target)
        .target_range(at.began.min(goal.target), goal.target.max(at.current))
        .change(format!("{:.0}% of the way", at.share.max(0.0) * 100.0))
        .good(well)
        .note(format!("Due {}, {state}", short_day(goal.due)))
}

fn line(goal: &Goal, at: &Progress, money: Money, hand: &Hand) -> TimeSeriesPanel {
    let write = write(goal.metric, money);
    let segment = [goal.plan.map(Plan::name), goal.region.map(Region::name)];
    let segment = segment.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let of = if segment.is_empty() {
        String::new()
    } else {
        format!(" of {segment}")
    };
    let well = at.done || at.on_track;
    let actual =
        PanelSeries::new(goal.metric.name(), at.actual.iter().copied()).color(if well { "chart-2" } else { "warning" });
    let pace = PanelSeries::new("Pace to the target", at.pace.iter().copied())
        .color("muted-foreground")
        .dashed();
    let tool = |id: &'static str, icon, label: String| IconButton::new(id, icon, label).size(ControlSize::Xs);
    let (changed, deleted) = (goal.id.clone(), goal.id.clone());
    let change = tool("change", icons::PENCIL, format!("Change {}", goal.name))
        .on_click(hand.press(move |app, window, cx| app.ask_goal(Some(&changed), window, cx)));
    let delete = tool("delete", icons::TRASH_2, format!("Delete {}", goal.name))
        .on_click(hand.press(move |app, _, _| app.asked = Some(Asked::DeleteGoal(deleted.clone()))));
    TimeSeriesPanel::new(
        format!("{}-line", goal.id),
        goal.name.clone(),
        at.labels.iter().cloned(),
        [actual, pace],
    )
    .subtitle(format!("heading for {}", write(at.projected)))
    .info(format!(
        "{}{of}, {} to {}. The dashed line is the pace that reaches the target on the day it is due.",
        goal.metric.name(),
        long_day(goal.start),
        long_day(goal.due)
    ))
    .thresholds([
        ChartStep::new(None).color("good"),
        ChartStep::new(Some(goal.target)).color("good"),
    ])
    .format(write)
    .fill(Fill::Gradient)
    .height(px(160.0))
    .action(change)
    .action(delete)
    .on_export(save(goal.id.clone()))
}

/// A goal as it is set up or changed. A target in money is typed in the person's currency and kept
/// in dollars.
pub struct GoalForm {
    /// The goal that is changed; none for a new one.
    of: Option<Goal>,
    name: Entity<InputState>,
    metric: Metric,
    target: Option<f64>,
    plan: Option<Plan>,
    region: Option<Region>,
    start: Option<Day>,
    due: Option<Day>,
    /// It was refused once, so its fields say what is missing.
    tried: bool,
}

/// Why each part of a goal cannot stand: its name, its target, its days.
struct Refusals([Option<&'static str>; 3]);

impl GoalForm {
    fn refusals(&self, cx: &App) -> Refusals {
        let named = !self.name.read(cx).value().trim().is_empty();
        let aims = self.target.is_some_and(|target| target > 0.0);
        let days = match (self.start, self.due) {
            (Some(start), Some(due)) => (due <= start).then_some("It is due after it starts."),
            _ => Some("A goal needs its days."),
        };
        Refusals([
            (!named).then_some("A goal needs a name."),
            (!aims).then_some("A goal needs a target above zero."),
            days,
        ])
    }

    /// The goal it sets, its target in dollars.
    fn goal(&self, id: String, money: Money, cx: &App) -> Option<Goal> {
        let rate = if counts_money(self.metric) { money.0.rate() } else { 1.0 };
        Some(Goal {
            id,
            name: self.name.read(cx).value().trim().to_owned(),
            metric: self.metric,
            target: self.target? / rate,
            start: self.start?.0.into(),
            due: self.due?.0.into(),
            plan: self.plan,
            region: self.region,
            by: ME,
        })
    }

    /// What the goal would count now, in dollars.
    fn now(&self, reads: &Reads, cx: &App) -> f64 {
        let world = &reads.world;
        let first = self.start.map_or(reads.span.last, |start| start.0.into());
        let goal = Goal {
            id: String::new(),
            name: self.name.read(cx).value().to_string(),
            metric: self.metric,
            target: 0.0,
            start: first,
            due: first,
            plan: self.plan,
            region: self.region,
            by: ME,
        };
        let at = start_of(first, &world.zone).max(world.now);
        figures(world, &goal, &[at])[0]
    }
}

fn edit<V: ToOwned + ?Sized>(
    hand: &Hand,
    put: impl Fn(&mut GoalForm, &V) + 'static,
) -> impl Fn(&V, &mut Window, &mut App) + 'static
where
    V::Owned: 'static,
{
    hand.hear(move |app, value: &V, _, _| {
        if let Some(Asked::Goal(form)) = &mut app.asked {
            put(form, value);
        }
    })
}

/// Sets a goal up, or changes one: what it counts, for which segment, the target and its days.
pub fn setting(form: &GoalForm, reads: &Reads, hand: &Hand, cx: &App) -> Dialog {
    let of = form.of.as_ref();
    let refusals = form.refusals(cx).0.map(|why| why.filter(|_| form.tried));
    let [no_name, no_target, no_days] = refusals.map(|why| why.map(SharedString::from));
    let day = today(cx);
    let metrics = METRICS.map(|metric| SelectOption::new(metric.name(), Metric::name(metric)));
    let counts = SelectField::new("metric", "Counts", metrics)
        .description(if form.metric.sums() {
            "Added up from the day it starts."
        } else {
            "The level on the day it is read."
        })
        .value(SharedString::from(form.metric.name()))
        .on_change(edit(hand, |form, name: &SharedString| {
            if let Some(metric) = keyed(&METRICS, Metric::name, name) {
                form.metric = metric;
            }
        }));
    let (money, paid) = (reads.money, counts_money(form.metric));
    let now = form.now(reads, cx) * if paid { money.0.rate() } else { 1.0 };
    let target = NumberField::new("target", "Target")
        .hint(format!("now {}", locale_number(now.round())))
        .integer()
        .min(1.0)
        .value(form.target)
        .error(no_target)
        .on_change(edit(hand, |form, target: &Option<f64>| form.target = *target));
    let target = if paid { target.prefix(money.sign()) } else { target };
    let plan = SelectField::new("plan", "Plan", plan_options())
        .value(SharedString::from(form.plan.map_or(ALL, Plan::id)))
        .on_change(edit(hand, |form, id: &SharedString| {
            form.plan = keyed(&PLANS, Plan::id, id)
        }));
    let region = SelectField::new("region", "Region", region_options())
        .value(SharedString::from(form.region.map_or(ALL, Region::id)))
        .on_change(edit(hand, |form, id: &SharedString| {
            form.region = keyed(&REGIONS, Region::id, id);
        }));
    let start = DateField::new("start", "Starts")
        .value(form.start)
        .today(day)
        .on_change(edit(hand, |form, day: &Option<Day>| form.start = *day));
    let due = DateField::new("due", "Due")
        .value(form.due)
        .today(day)
        .error(no_days)
        .on_change(edit(hand, |form, day: &Option<Day>| form.due = *day));
    let name = TextField::new(&form.name, "Name")
        .placeholder("MRR this quarter")
        .error(no_name);
    let fields = col()
        .gap(px(16.0))
        .child(name)
        .child(counts)
        .child(target)
        .child(plan)
        .child(region)
        .child(start)
        .child(due);
    let title = of.map_or_else(|| "New goal".to_owned(), |goal| format!("Change {}", goal.name));
    let confirm = if of.is_some() { "Save" } else { "Set goal" };
    Dialog::new("goal", title)
        .description("Progress is read live, from the day it starts to the day it is due.")
        .confirm(DialogConfirm::new(confirm, hand.press(Analytics::set_goal)))
        .initial_focus(form.name.focus_handle(cx))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None))
        .child(fields)
}

impl Analytics {
    /// Opens the form of a goal: the one with this id, or a new one.
    pub fn ask_goal(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let goal = id.and_then(|id| self.goals.get(id)).cloned();
        let rate = Money(self.prefs.currency).0.rate();
        let day = today(cx);
        let name = Frame::input(window, cx);
        if let Some(goal) = &goal {
            name.update(cx, |input, cx| input.set_value(goal.name.clone(), window, cx));
        }
        let of = goal.as_ref();
        self.asked = Some(Asked::Goal(GoalForm {
            name,
            metric: of.map_or(Metric::Mrr, |goal| goal.metric),
            target: of.map(|goal| match counts_money(goal.metric) {
                true => (goal.target * rate).round(),
                false => goal.target,
            }),
            plan: of.and_then(|goal| goal.plan),
            region: of.and_then(|goal| goal.region),
            start: Some(of.map_or(day, |goal| named(goal.start))),
            due: Some(of.map_or(day.plus(90), |goal| named(goal.due))),
            tried: false,
            of: goal,
        }));
    }

    fn set_goal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let money = Money(self.prefs.currency);
        let Some(Asked::Goal(form)) = &mut self.asked else {
            return;
        };
        form.tried = true;
        if form.refusals(cx).0.iter().any(Option::is_some) {
            return;
        }
        let of = form.of.as_ref().map(|goal| goal.id.clone());
        let Some(goal) = form.goal(of.clone().unwrap_or_default(), money, cx) else {
            return;
        };
        let kept = match &of {
            Some(_) => self.goals.upsert(goal),
            None => self.goals.create(|id| Goal { id, ..goal }),
        };
        let Ok(kept) = kept else { return };
        self.asked = None;
        let done = if of.is_some() { "changed" } else { "set" };
        Toast::new(format!("{} {done}", kept.name))
            .kind(ToastKind::Success)
            .description(format!("Due {}", long_day(kept.due)))
            .show(window, cx);
    }
}
