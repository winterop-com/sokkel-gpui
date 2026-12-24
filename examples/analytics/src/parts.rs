//! What several pages draw with: the bar of the range and the segment, and the words for a change.

use gpui::{App, SharedString, Window, px};
use sokkel_gpui::{
    Cell, Chip, Column, Icon, RangePreset, SelectOption, StatusColor, StatusLook, TimeRange, TimeRangePicker, icons,
};
use sokkel_gpui_charts::{Variable, VariablesBar};

use crate::app::Hand;
use crate::days::{day_of, named};
use crate::model::{Change, ChangeKind, PLANS, Plan, REGIONS, Region, Team, keyed};
use crate::reads::Reads;
use crate::view::{PRESETS, Range};

/// The value of a choice of every plan, or of everywhere.
pub const ALL: &str = "all";

/// The plans to choose among, every one of them first.
pub fn plan_options() -> Vec<SelectOption> {
    let every = SelectOption::new(ALL, "All plans");
    let plans = PLANS.map(|plan| SelectOption::new(plan.id(), plan.name()));
    [every].into_iter().chain(plans).collect()
}

pub fn region_options() -> Vec<SelectOption> {
    let every = SelectOption::new(ALL, "Everywhere");
    let regions = REGIONS.map(|region| SelectOption::new(region.id(), region.name()));
    [every].into_iter().chain(regions).collect()
}

pub fn picker(id: &'static str, reads: &Reads, hand: &Hand) -> TimeRangePicker {
    let today = day_of(reads.world.now, &reads.world.zone);
    TimeRangePicker::new(id)
        .value(reads.view.range.picked())
        .today(named(today))
        .on_change(hand.hear(|app, range: &TimeRange, _, _| app.range = Some(Range::of_picked(range))))
}

pub fn presets() -> impl Iterator<Item = RangePreset> {
    PRESETS.iter().map(|preset| RangePreset::new(preset.id, preset.label))
}

/// The range, the comparison and the segment that every panel of a page reads.
pub fn view_bar(reads: &Reads, hand: &Hand) -> VariablesBar {
    let segment = reads.view.segment;
    let plan = segment.plan.map_or(ALL, Plan::id);
    let region = segment.region.map_or(ALL, Region::id);
    let today = named(day_of(reads.world.now, &reads.world.zone));
    let variables = [
        Variable::select(
            "plan",
            "Plan",
            plan_options(),
            plan,
            hand.hear(|app, id: &SharedString, _, _| app.segment.plan = keyed(&PLANS, Plan::id, id)),
        ),
        Variable::select(
            "region",
            "Region",
            region_options(),
            region,
            hand.hear(|app, id: &SharedString, _, _| app.segment.region = keyed(&REGIONS, Region::id, id)),
        ),
        Variable::toggle(
            "compare",
            "Compare",
            reads.view.compare,
            hand.hear(|app, on: &bool, _, _| app.compare = Some(*on)),
        ),
    ];
    let range = picker("range", reads, hand)
        .presets(presets())
        .default_month(today.plus_months(-1));
    VariablesBar::new("view", variables).end(range)
}

/// A column of the plans' chips.
pub fn plan_column<R>(plan: impl Fn(&R) -> Plan + 'static) -> Column<R> {
    let draw =
        move |row: &R, _: &mut Window, cx: &mut App| Cell::element(Chip::status("plan", plan(row).id(), cx).no_dot());
    Column::drawn("plan", "Plan", draw).width(px(104.0))
}

/// The change from one figure to another: `+4.2%`; none from nothing to something.
pub fn change(now: f64, before: f64) -> Option<String> {
    if before == 0.0 {
        return (now == 0.0).then(|| "0%".to_owned());
    }
    let percent = (now - before) / before.abs() * 100.0;
    Some(format!("{}{percent:.1}%", if percent >= 0.0 { "+" } else { "" }))
}

/// The change between two percentages, in points: `+1.2 pts`.
pub fn points(now: f64, before: f64) -> String {
    let moved = now - before;
    format!("{}{moved:.1} pts", if moved >= 0.0 { "+" } else { "" })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Info,
    Warning,
    Critical,
}

/// What a change says in the live feed, and what it did to MRR.
#[derive(Clone, Debug)]
pub struct Said {
    pub text: String,
    pub icon: Icon,
    pub tone: Tone,
    pub mrr: i64,
}

/// What `change` was, with its team's name before it.
pub fn describe(change: &Change, team: Option<&Team>) -> Said {
    let name = team.map_or(change.team.as_str(), |team| &team.name);
    let said = said(change, team);
    Said {
        text: format!("{name} {}", said.text),
        ..said
    }
}

/// What `change` was, told of the team: `bought 2 more seats, by ada`.
pub fn said(change: &Change, team: Option<&Team>) -> Said {
    let before = team.and_then(|team| {
        let at = team.changes.iter().position(|one| one.id == change.id)?;
        team.changes.get(at.checked_sub(1)?)
    });
    let paid = |change: &Change| match change.kind {
        ChangeKind::Churn => 0,
        _ => change.plan.price() * change.seats,
    };
    let was = before.map_or(0, paid);
    let mrr = paid(change) - was;
    let by = change.by.map(|by| format!(", by {}", by.name())).unwrap_or_default();
    let plan = change.plan.name();
    let (text, icon, tone) = match change.kind {
        ChangeKind::Signup => {
            let from = team.map_or("somewhere", |team| &team.country);
            (format!("signed up from {from}"), icons::USER_PLUS, Tone::Info)
        }
        ChangeKind::Upgrade => (
            format!("moved to {plan} with {} seats{by}", change.seats),
            icons::ARROW_UP_RIGHT,
            Tone::Good,
        ),
        ChangeKind::Downgrade => (
            format!("moved down to {plan}{by}"),
            icons::ARROW_DOWN_RIGHT,
            Tone::Warning,
        ),
        ChangeKind::Seats => {
            let added = change.seats - before.map_or(0, |before| before.seats);
            let seats = if added.abs() == 1 { "seat" } else { "seats" };
            if added >= 0 {
                (format!("bought {added} more {seats}{by}"), icons::PLUS, Tone::Good)
            } else {
                (
                    format!("let {} {seats} go{by}", -added),
                    icons::ARROW_DOWN_RIGHT,
                    Tone::Warning,
                )
            }
        }
        ChangeKind::Churn => (format!("left {plan}{by}"), icons::LOG_OUT, Tone::Critical),
    };
    // a team that signs up starts on Free
    let mrr = if change.kind == ChangeKind::Signup { 0 } else { mrr };
    Said { text, icon, tone, mrr }
}

/// How long ago a moment was, short: `12s ago`, `4m ago`.
pub fn ago(at: i64, now: i64) -> String {
    let seconds = ((now - at + 500) / 1000).max(0);
    match seconds {
        0..5 => "just now".to_owned(),
        5..60 => format!("{seconds}s ago"),
        60..3600 => format!("{}m ago", seconds / 60),
        3600..86_400 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

/// The words and the colors of the plans and of where a team and an invoice stand, for `Chip::status`.
pub fn statuses() -> [(&'static str, StatusLook); 10] {
    [
        ("free", "Free", StatusColor::Neutral),
        ("team", "Team", StatusColor::Info),
        ("business", "Business", StatusColor::Good),
        ("active", "Active", StatusColor::Good),
        ("dormant", "Dormant", StatusColor::Neutral),
        ("churned", "Churned", StatusColor::Critical),
        ("paid", "Paid", StatusColor::Good),
        ("open", "Open", StatusColor::Info),
        ("failed", "Failed", StatusColor::Critical),
        ("refunded", "Refunded", StatusColor::Warning),
    ]
    .map(|(id, label, color)| (id, StatusLook::new(label, color)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_said_with_its_sign() {
        assert_eq!(change(104.2, 100.0).as_deref(), Some("+4.2%"));
        assert_eq!(change(90.0, 100.0).as_deref(), Some("-10.0%"));
        assert_eq!(change(0.0, 0.0).as_deref(), Some("0%"));
        assert_eq!(change(1.0, 0.0), None);
        assert_eq!(points(5.0, 6.2), "-1.2 pts");
    }

    #[test]
    fn how_long_ago_is_said_short() {
        let now = 10_000_000_000;
        let said = |ms: i64| ago(now - ms, now);
        assert_eq!((said(-3000), said(4400)), ("just now".into(), "just now".into()));
        assert_eq!((said(12_000), said(240_000)), ("12s ago".into(), "4m ago".into()));
        assert_eq!((said(7_200_000), said(200_000_000)), ("2h ago".into(), "2d ago".into()));
    }
}
