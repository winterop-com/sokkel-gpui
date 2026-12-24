//! One team's page: its plan and what it pays, its members at work, its plan history, and its
//! invoices with what can be done about them.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Chip, Column, ConfirmDialog, ControlField, ControlSize, DescriptionList, Dialog, DialogClose,
    DialogConfirm, Empty, Fact, InlineEdit, NumberField, PageHeader, Segment, Segmented, Table, TermWidth, Timeline,
    TimelineEvent, Toast, ToastKind, Typed, col, icons, now,
};
use sokkel_gpui_charts::{DashboardGrid, DashboardPanel, PanelSeries, PanelSpan, StatPanel, TimeSeriesPanel};

use super::customers::state;
use super::invoices::{actions, state_column};
use crate::app::{Analytics, Hand, ME};
use crate::days::{DAY, counted, day_of, long_day, short_day};
use crate::dialogs::Asked;
use crate::metrics::usage;
use crate::model::{
    ChangeKind, Invoice, InvoiceStatus, Money, PEOPLE, PLANS, Person, Plan, Team, TeamEdit, TeamStatus, keyed,
};
use crate::panels::{save, signed};
use crate::parts::{Tone, picker, plan_column, presets, said};
use crate::reads::Reads;

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// What a team pays a month for a number of seats.
fn monthly(plan: Plan, seats: i64) -> f64 {
    (plan.price() * seats) as f64
}

fn header(team: &Team, reads: &Reads, hand: &Hand, cx: &App) -> PageHeader {
    let now = reads.standing(team);
    let churned = now.status == TeamStatus::Churned;
    let back = hand.go("customers");
    let form = PlanForm::of(team, reads);
    let change = Button::new("change", if churned { "Restart" } else { "Change plan" })
        .icon(icons::ARROW_UP_DOWN)
        .on_click(hand.press(move |app, _, _| app.asked = Some(Asked::Plan(form.clone()))));
    let id = team.id.clone();
    let cancel = Button::new("cancel", "Cancel plan")
        .outline()
        .icon(icons::X)
        .on_click(hand.press(move |app, _, _| app.asked = Some(Asked::CancelPlan(id.clone()))));
    let header = PageHeader::new("header", team.name.clone())
        .on_back(move |_, window, cx| back(window, cx))
        .meta(Chip::status("plan", now.plan.id(), cx).no_dot())
        .meta(Chip::status("state", state(now.status), cx).no_dot());
    let header = if churned || now.plan == Plan::Free {
        header
    } else {
        header.action(cancel)
    };
    header.action(change)
}

fn history(team: &Team, reads: &Reads) -> Timeline {
    let money = reads.money;
    let events = team.changes.iter().rev().map(|change| {
        let said = said(change, Some(team));
        let detail = if change.kind == ChangeKind::Churn {
            "Left".to_owned()
        } else {
            let paid = money.whole(monthly(change.plan, change.seats));
            let seats = counted(change.seats as usize, "seat");
            format!("{}, {seats}, {paid} a month", change.plan.name())
        };
        let tone = match said.tone {
            Tone::Critical => "failed",
            Tone::Good => "succeeded",
            Tone::Warning => "waiting",
            Tone::Info => "info",
        };
        TimelineEvent::new(change.id.clone(), capitalized(&said.text))
            .detail(detail)
            .at(long_day(day_of(change.at, &reads.world.zone)))
            .tone(tone)
    });
    Timeline::new("history", events.collect::<Vec<_>>())
}

fn about(team: &Team, reads: &Reads, hand: &Hand) -> DescriptionList {
    let day = |day: Option<i64>, term: &'static str| match day {
        Some(day) => Fact::new(term, long_day(day)),
        None => Fact::missing(term),
    };
    let id = team.id.clone();
    let owner = InlineEdit::choice(
        "owner",
        "Looked after by",
        team.owner.name(),
        PEOPLE.map(|person| (person.name(), person.name())),
    )
    .on_save(hand.hear(move |app, to: &SharedString, window, cx| {
        if let Some(owner) = keyed(&PEOPLE, Person::name, to) {
            app.hand_over(&id, owner, window, cx);
        }
    }));
    DescriptionList::new([
        Fact::new("Country", format!("{}, {}", team.country, team.region.name())),
        day(Some(day_of(team.created, &reads.world.zone)), "Signed up"),
        day(team.project, "First project"),
        day(team.invited, "Invited a teammate"),
        Fact::edit("Looked after by", owner),
        Fact::new("Team code", team.id.clone()).code(),
    ])
    .term_width(TermWidth::Fixed(px(128.0)))
}

fn at_work(team: &Team, reads: &Reads, hand: &Hand) -> TimeSeriesPanel {
    let work = usage(team, &reads.span, reads.world.now, &reads.world.zone);
    let values = |of: &[Option<i64>]| {
        of.iter()
            .map(|value| value.map(|value| value as f64))
            .collect::<Vec<_>>()
    };
    let members = PanelSeries::new("Members at work", values(&work.members)).color("chart-2");
    let seats = PanelSeries::new("Seats", values(&work.seats))
        .color("muted-foreground")
        .dashed();
    let range = picker("range", reads, hand).presets(presets().skip(1));
    TimeSeriesPanel::new("work", "Members at work", work.labels.clone(), [members, seats])
        .subtitle("each day, against its seats")
        .height(px(224.0))
        .action(range)
        .on_export(save(format!("{}-usage", team.id)))
}

fn invoices(rows: Rc<Vec<Invoice>>, reads: &Reads, hand: &Hand) -> DashboardPanel {
    let panel = DashboardPanel::new("invoices", "Invoices")
        .subtitle(format!("{} in all", rows.len()))
        .flush();
    if rows.is_empty() {
        return panel.empty("It has never been billed: it is on Free.");
    }
    let (money, hand) = (reads.money, hand.clone());
    let columns = [
        Column::new("id", "Invoice", |one: &Invoice| Cell::code(one.id.clone())).width(px(160.0)),
        Column::new("date", "Date", |one: &Invoice| short_day(one.day)).width(px(104.0)),
        plan_column(|one: &Invoice| one.plan),
        state_column(),
        Column::new("amount", "Amount", move |one: &Invoice| money.whole(one.amount as f64))
            .share(px(96.0), 1.0)
            .end(),
    ];
    let table = Table::new(
        "billed",
        "Invoices",
        rows,
        |one: &Invoice| one.id.clone().into(),
        columns,
    )
    .list()
    .unframed()
    .actions(move |one| actions(one, None, &hand))
    .paging([10, 25, 50]);
    panel.child(table)
}

pub fn draw(reads: &Rc<Reads>, id: &str, hand: &Hand, cx: &App) -> Vec<AnyElement> {
    let world = &reads.world;
    let Some(at) = world.by_id.get(id).copied() else {
        let all = hand.go("customers");
        let all = Button::new("all", "All customers")
            .size(ControlSize::Sm)
            .outline()
            .on_click(move |_, window, cx| all(window, cx));
        let missing = Empty::new("missing", "No such team")
            .description(format!(
                "No team has the id {id}. It may have been made before the demo data were reset."
            ))
            .action(all);
        return vec![missing.into_any_element()];
    };
    let team = &world.teams[at];
    let (now, money) = (reads.standing(team), reads.money);
    let rows = reads.invoices_of(at);
    let paid = rows.iter().filter(|one| one.status == InvoiceStatus::Paid);
    let paid: i64 = paid.map(|one| one.amount).sum();
    let months = team.firsts.paid.map(|since| (world.now - since) / (30 * DAY));
    let changes = counted(team.changes.len(), "change");
    let quarter = PanelSpan::Quarter;
    let grid = DashboardGrid::new("figures")
        .panel(
            quarter,
            StatPanel::new("mrr", "MRR", now.mrr as f64)
                .format(move |value| money.whole(value))
                .color("chart-1"),
        )
        .panel(
            quarter,
            StatPanel::new("seats", "Seats", now.seats as f64).color("chart-2"),
        )
        .panel(
            quarter,
            StatPanel::new("paid", "Paid in all", paid as f64)
                .format(move |value| money.short(value))
                .color("chart-3"),
        )
        .panel(
            quarter,
            StatPanel::new("months", "Paying for", months.map(|months| months as f64))
                .unit(if months == Some(1) { " month" } else { " months" })
                .none("Never paid")
                .color("chart-4"),
        )
        .panel(PanelSpan::TwoThirds, at_work(team, reads, hand))
        .panel(
            PanelSpan::Third,
            DashboardPanel::new("about", "About").child(about(team, reads, hand)),
        )
        .panel(PanelSpan::TwoThirds, invoices(rows, reads, hand))
        .panel(
            PanelSpan::Third,
            DashboardPanel::new("plans", "Plan history")
                .subtitle(changes)
                .child(history(team, reads)),
        );
    vec![
        header(team, reads, hand, cx).into_any_element(),
        grid.into_any_element(),
    ]
}

/// A team's plan as it is chosen: the plan, and the seats, none while the field is empty.
#[derive(Clone)]
pub struct PlanForm {
    team: String,
    plan: Plan,
    seats: Option<f64>,
}

impl PlanForm {
    fn of(team: &Team, reads: &Reads) -> Self {
        let now = reads.standing(team);
        let pays = now.status != TeamStatus::Churned && now.plan != Plan::Free;
        Self {
            team: team.id.clone(),
            plan: if pays { now.plan } else { Plan::Team },
            seats: Some(if now.seats == 0 { 3.0 } else { now.seats as f64 }),
        }
    }
}

fn edit<V: ToOwned + ?Sized>(
    hand: &Hand,
    put: impl Fn(&mut PlanForm, &V) + 'static,
) -> impl Fn(&V, &mut Window, &mut App) + 'static
where
    V::Owned: 'static,
{
    hand.hear(move |app, value: &V, _, _| {
        if let Some(Asked::Plan(form)) = &mut app.asked {
            put(form, value);
        }
    })
}

/// Moves a team to another plan or number of seats, saying what it will pay.
pub fn changing(form: &PlanForm, reads: &Reads, hand: &Hand) -> Option<Dialog> {
    let (team, money) = (reads.world.team(&form.team)?, reads.money);
    let now = reads.standing(team);
    let churned = now.status == TeamStatus::Churned;
    let seats = form.seats.map_or(0, |seats| seats as i64);
    let (next, was) = (monthly(form.plan, seats), if churned { 0 } else { now.mrr });
    let same = !churned && form.plan == now.plan && seats == now.seats;
    let why = if seats < 1 {
        Some("A plan needs at least one seat.")
    } else {
        same.then_some("This is the plan it is on.")
    };
    let title = if churned {
        format!("Restart {}", team.name)
    } else {
        format!("Change {}'s plan", team.name)
    };
    let (id, plan) = (team.id.clone(), form.plan);
    let confirm = hand.press(move |app, window, cx| {
        app.asked = None;
        app.change_plan(&id, plan, seats, window, cx);
    });
    let confirm = DialogConfirm::new(if churned { "Restart" } else { "Change plan" }, confirm);
    let plans = PLANS.map(|plan| {
        let label = match plan.price() {
            0 => plan.name().to_owned(),
            price => format!("{}, {} a seat", plan.name(), money.whole(price as f64)),
        };
        Segment::new(plan.id(), label)
    });
    let plans = Segmented::new("plan", "Plan", plans)
        .value(SharedString::from(form.plan.id()))
        .fill()
        .on_change(edit(hand, |form, id: &SharedString| {
            if let Some(plan) = keyed(&PLANS, Plan::id, id) {
                form.plan = plan;
            }
        }));
    let seats = NumberField::new("seats", "Seats")
        .integer()
        .stepper()
        .min(1.0)
        .max(500.0)
        .value(form.seats)
        .on_change(edit(hand, |form, seats: &Option<f64>| form.seats = *seats));
    let sums = DescriptionList::new([
        Fact::new("Each month", money.whole(next)).numeric(),
        Fact::new("Change", signed(next as i64 - was, |sum| money.whole(sum))).numeric(),
    ]);
    let form = col()
        .gap(px(16.0))
        .child(ControlField::new("plan-field", "Plan", plans))
        .child(seats)
        .child(sums);
    let dialog = Dialog::new("change-plan", title)
        .description(format!("It pays {} a month now.", money.whole(was as f64)))
        .confirm(confirm.reason(why.map(SharedString::from)))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None))
        .child(form);
    Some(dialog)
}

/// The question before a team's plan ends.
pub fn cancelling(id: &str, reads: &Reads, hand: &Hand) -> Option<ConfirmDialog> {
    let team = reads.world.team(id)?;
    let mrr = reads.money.whole(reads.standing(team).mrr as f64);
    let id = id.to_owned();
    let cancel = hand.press(move |app, window, cx| {
        app.asked = None;
        app.cancel_plan(&id, window, cx);
    });
    let cancel = DialogConfirm::new("Cancel plan", cancel).destructive();
    let question = format!("Cancel {}'s plan?", team.name);
    let dialog = ConfirmDialog::new("cancel-plan", question, cancel)
        .detail(format!(
            "It stops paying {mrr} a month, and counts as a team that left."
        ))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None));
    Some(dialog)
}

impl Analytics {
    fn change_plan(&mut self, id: &str, plan: Plan, seats: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(world) = self.world().cloned() else { return };
        let Some(team) = world.team(id) else { return };
        let change = self
            .stream
            .change_plan(team, plan, seats, Some(ME), now(cx), false, &world.zone);
        self.changes.changes.push(change);
        self.rebuild(cx);
        let paid = Money(self.prefs.currency).whole(monthly(plan, seats));
        Toast::new(format!("{} is on {}", team.name, plan.name()))
            .kind(ToastKind::Success)
            .description(format!("{}, {paid} a month", counted(seats as usize, "seat")))
            .show(window, cx);
    }

    fn cancel_plan(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(world) = self.world().cloned() else { return };
        let Some(team) = world.team(id) else { return };
        let paid = crate::world::standing(team, world.now, &world.zone).mrr;
        let paid = Money(self.prefs.currency).whole(paid as f64);
        let change = self.stream.cancel_plan(team, Some(ME), now(cx), false, &world.zone);
        self.changes.changes.push(change);
        self.rebuild(cx);
        Toast::new(format!("{} has left", team.name))
            .description(format!("{paid} a month less"))
            .show(window, cx);
    }

    /// Hands a team to another person to look after.
    fn hand_over(&mut self, id: &str, owner: Person, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.team(id).map_or(id, |team| &team.name).to_owned();
        self.changes.team_edits.retain(|edit| edit.id != id);
        self.changes.team_edits.push(TeamEdit {
            id: id.to_owned(),
            owner,
        });
        self.rebuild(cx);
        Toast::new(format!("{} looks after {name}", owner.name())).show(window, cx);
    }
}
