//! Alert rules on thresholds, each read every second from the source, and the list of what fired.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Chip, Column, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, PageHeader, RelativeTime,
    RowAction, Segment, Segmented, StackPlace, Switch, Table, TextExt, Toolbar, Zone, icons, row, tokens,
};

use crate::alerting::{AlertEvent, AlertRule, RuleReading, RuleState, condition_of, written};
use crate::app::{Hand, Metrics, say};
use crate::choice::Choice;
use crate::dialogs::Over;
use crate::query::clock_of;

/// Which of the fired are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    #[default]
    All,
    Firing,
    Resolved,
}

impl Choice for Which {
    const ALL: &'static [Self] = &[Self::All, Self::Firing, Self::Resolved];

    fn word(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Firing => "Firing",
            Self::Resolved => "Resolved",
        }
    }
}

/// The list shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub fired: bool,
    pub which: Which,
}

/// How long an alert has fired, or did: `59s`, `4m 05s`.
fn lasted(event: &AlertEvent, now: f64) -> String {
    let seconds = (event.resolved_at.unwrap_or(now) - event.fired_at) as i64;
    if seconds < 60 {
        format!("{seconds}s")
    } else {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    }
}

fn status(status: &'static str, cx: &App) -> Cell {
    // in a row, so it keeps its own width as a stacked row's title
    Cell::element(row().child(Chip::status("status", status, cx)))
}

fn rule_columns(readings: HashMap<String, RuleReading>, hand: &Hand) -> [Column<AlertRule>; 6] {
    let readings = Rc::new(readings);
    let state = {
        let readings = readings.clone();
        Rc::new(move |rule: &AlertRule| match readings.get(&rule.id) {
            Some(reading) => reading.state,
            None if rule.enabled => RuleState::Normal,
            None => RuleState::Paused,
        })
    };
    let value = Rc::new(move |rule: &AlertRule| readings.get(&rule.id).and_then(|reading| reading.value));
    let (ranks, values, turns) = (state.clone(), value.clone(), hand.clone());
    [
        Column::drawn("state", "State", move |rule: &AlertRule, _, cx| {
            status(state(rule).status(), cx)
        })
        .width(px(112.0))
        .sort(move |rule| f64::from(ranks(rule) as u8))
        .stack(StackPlace::Secondary),
        Column::new("name", "Name", |rule: &AlertRule| {
            Cell::text(rule.name.clone()).strong()
        })
        .share(px(160.0), 1.0)
        .sort(|rule| rule.name.clone())
        .stack(StackPlace::Primary),
        Column::new("condition", "Condition", |rule: &AlertRule| {
            Cell::text(condition_of(rule)).muted()
        })
        .share(px(256.0), 2.0)
        .stack(StackPlace::Line),
        Column::new("now", "Now", move |rule: &AlertRule| {
            Cell::text(written(rule.metric, value(rule)))
        })
        .width(px(112.0))
        .end()
        .sort(move |rule| values(rule).unwrap_or(0.0))
        .stack(StackPlace::Secondary),
        Column::drawn("severity", "Severity", |rule: &AlertRule, _, cx| {
            status(rule.severity.status(), cx)
        })
        .width(px(112.0))
        .sort(|rule| rule.severity.word())
        .stack(StackPlace::Secondary),
        Column::drawn("enabled", "On", move |rule: &AlertRule, _, _| {
            let way = if rule.enabled { "off" } else { "on" };
            let id = rule.id.clone();
            let turn = turns.hear(move |app, on: &bool, window, cx| app.turn_rule(&id, *on, window, cx));
            Cell::element(
                Switch::new("on", format!("Turn {} {way}", rule.name))
                    .checked(rule.enabled)
                    .on_change(turn),
            )
        })
        .width(px(64.0))
        .fixed()
        .stack(StackPlace::Secondary),
    ]
}

fn fired_columns(zone: Zone, now: f64) -> [Column<AlertEvent>; 6] {
    [
        Column::drawn("state", "State", |event: &AlertEvent, _, cx| {
            let state = if event.resolved_at.is_none() {
                "firing"
            } else {
                "resolved"
            };
            status(state, cx)
        })
        .width(px(112.0))
        .sort(|event| event.resolved_at.is_some())
        .stack(StackPlace::Secondary),
        Column::new("name", "Rule", |event: &AlertEvent| {
            Cell::text(event.name.clone()).strong()
        })
        .share(px(160.0), 1.0)
        .sort(|event| event.name.clone())
        .stack(StackPlace::Primary),
        Column::drawn("severity", "Severity", |event: &AlertEvent, _, cx| {
            status(event.severity.status(), cx)
        })
        .width(px(112.0))
        .sort(|event| event.severity.word())
        .stack(StackPlace::Secondary),
        Column::new("value", "Fired at", |event: &AlertEvent| {
            Cell::text(written(event.metric, Some(event.value)))
        })
        .width(px(112.0))
        .end()
        .sort(|event| event.value)
        .stack(StackPlace::Secondary),
        Column::drawn("fired", "When", move |event: &AlertEvent, window, cx| {
            let t = tokens(window, cx);
            let ago = RelativeTime::new("ago", (event.fired_at * 1000.0) as i64)
                .short()
                .zone(zone.clone());
            Cell::element(
                row()
                    .gap(px(8.0))
                    .child(
                        div()
                            .font_family(t.mono(400.0))
                            .tabular()
                            .child(clock_of(event.fired_at, &zone)),
                    )
                    .child(div().text_color(t.color("muted-foreground")).child(ago)),
            )
        })
        .width(px(192.0))
        .sort(|event| event.fired_at)
        .stack(StackPlace::Line),
        Column::new("lasted", "Lasted", move |event: &AlertEvent| {
            let still = if event.resolved_at.is_none() { ", still" } else { "" };
            Cell::text(format!("{}{still}", lasted(event, now)))
        })
        .width(px(112.0))
        .end()
        .sort(move |event| event.resolved_at.unwrap_or(now) - event.fired_at)
        .stack(StackPlace::Secondary),
    ]
}

fn rule_actions(rule: &AlertRule, hand: &Hand) -> Vec<RowAction> {
    let of = |act: fn(&mut Metrics, &str, &mut Window, &mut Context<Metrics>)| {
        let id = rule.id.clone();
        hand.act(move |app, window, cx| act(app, &id, window, cx))
    };
    let edit = of(|app, id, window, cx| app.ask_rule(Some(id), window, cx));
    let turn = if rule.enabled {
        RowAction::new(
            "Turn off",
            of(|app, id, window, cx| app.turn_rule(id, false, window, cx)),
        )
        .icon(icons::BELL_OFF)
    } else {
        RowAction::new("Turn on", of(|app, id, window, cx| app.turn_rule(id, true, window, cx))).icon(icons::BELL_RING)
    };
    vec![
        RowAction::new("Edit", edit).icon(icons::PENCIL_LINE),
        turn,
        RowAction::new("Duplicate", of(Metrics::duplicate_rule)).icon(icons::COPY),
        RowAction::new(
            "Delete",
            of(|app, id, _, _| app.over = Some(Over::DeleteRule(id.to_owned()))),
        )
        .icon(icons::TRASH_2)
        .destructive()
        .apart(),
    ]
}

pub fn draw(app: &Metrics, hand: &Hand, window: &mut Window, cx: &mut App) -> [AnyElement; 3] {
    let (alerting, listing) = (&app.alerting, app.listing);
    let mut fired = alerting.events.clone();
    fired.sort_by(|a, b| b.fired_at.total_cmp(&a.fired_at));
    let firing = fired.iter().filter(|event| event.resolved_at.is_none()).count();
    let resolved = fired.len() - firing;
    let count = if firing == 0 {
        "nothing firing".to_owned()
    } else {
        format!("{firing} firing")
    };
    let header = PageHeader::new("header", "Alerts")
        .count(count)
        .description(
            "Each rule is read every second from the newest scrape. One that holds past its threshold for long enough \
             fires, and resolves once it is back.",
        )
        .action(
            Button::new("new", "New rule")
                .size(ControlSize::Sm)
                .icon(icons::PLUS)
                .on_click(hand.press(|app, window, cx| app.ask_rule(None, window, cx))),
        );

    let tabs = [
        Segment::new("rules", "Rules").count(alerting.rules.len()),
        Segment::new("fired", "Fired").count(fired.len()),
    ];
    let tabs = Segmented::new("show", "Show", tabs)
        .value(SharedString::from(if listing.fired { "fired" } else { "rules" }))
        .on_change(hand.hear(|app, tab: &SharedString, _, _| app.listing.fired = tab == "fired"));
    let mut tools = Toolbar::new("tools", []).child(tabs);
    if listing.fired {
        let critical = tokens(window, cx).color("critical");
        let offered = Which::ALL.iter().map(|one| {
            let segment = Segment::new(one.word(), one.word());
            match one {
                Which::All => segment,
                Which::Firing => segment.count(firing).dot(critical),
                Which::Resolved => segment.count(resolved),
            }
        });
        let which = Segmented::new("which", "Which", offered)
            .value(SharedString::from(listing.which.word()))
            .on_change(hand.hear(|app, which: &SharedString, _, _| {
                app.listing.which = Which::named(which).unwrap_or_default();
            }));
        let why = (resolved == 0).then(|| SharedString::from("Nothing has resolved yet."));
        let clear = Button::new("clear", "Clear resolved")
            .outline()
            .size(ControlSize::Sm)
            .icon(icons::ERASER)
            .reason(why)
            .on_click(hand.press(|app, _, _| app.over = Some(Over::ClearResolved)));
        tools = tools.child(which).end(clear);
    }

    let list = if listing.fired {
        fired.retain(|event| match listing.which {
            Which::All => true,
            Which::Firing => event.resolved_at.is_none(),
            Which::Resolved => event.resolved_at.is_some(),
        });
        Table::new(
            "fired",
            "Fired",
            fired,
            |event: &AlertEvent| event.id.clone().into(),
            fired_columns(app.zone(), app.scraped),
        )
        .named(|event| event.name.clone())
        .list()
        .fill()
        .into_any_element()
    } else {
        let (opens, acts) = (hand.clone(), hand.clone());
        Table::new(
            "rules",
            "Rules",
            alerting.rules.clone(),
            |rule: &AlertRule| rule.id.clone().into(),
            rule_columns(alerting.readings.clone(), hand),
        )
        .named(|rule| rule.name.clone())
        .list()
        .fill()
        .on_open(move |rule, window, cx| {
            let id = rule.id.clone();
            opens.act(move |app, window, cx| app.ask_rule(Some(&id), window, cx))(window, cx);
        })
        .actions(move |rule| rule_actions(rule, &acts))
        .into_any_element()
    };
    [header.into_any_element(), tools.into_any_element(), list]
}

/// The question before a rule is deleted.
pub fn deleting(rule: &AlertRule, hand: &Hand) -> ConfirmDialog {
    let id = rule.id.clone();
    let delete = hand.press(move |app, window, cx| {
        app.over = None;
        app.delete_rule(&id, window, cx);
    });
    ConfirmDialog::new(
        "delete-rule",
        format!("Delete {}?", rule.name),
        DialogConfirm::new("Delete", delete).destructive(),
    )
    .detail("What it fired stays in the list until it is cleared.")
    .on_close(hand.hear(|app, _: &DialogClose, _, _| app.over = None))
}

/// The question before the resolved alerts leave the list.
pub fn clearing(app: &Metrics, hand: &Hand) -> ConfirmDialog {
    let events = app.alerting.events.iter();
    let resolved = events.filter(|event| event.resolved_at.is_some()).count();
    let leave = if resolved == 1 { "alert leaves" } else { "alerts leave" };
    let clear = hand.press(|app, window, cx| {
        app.over = None;
        app.alerting.events.retain(|event| event.resolved_at.is_none());
        say("Resolved alerts cleared", window, cx);
    });
    ConfirmDialog::new(
        "clear-resolved",
        "Clear the resolved alerts?",
        DialogConfirm::new("Clear", clear).destructive(),
    )
    .detail(format!(
        "{resolved} resolved {leave} the list. Those still firing stay."
    ))
    .on_close(hand.hear(|app, _: &DialogClose, _, _| app.over = None))
}

impl Metrics {
    fn turn_rule(&mut self, id: &str, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(rule) = self.alerting.rules.iter_mut().find(|rule| rule.id == id) {
            rule.enabled = on;
        }
        self.evaluate(window, cx);
    }

    fn duplicate_rule(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rule) = self.alerting.rules.iter().find(|rule| rule.id == id).cloned() else {
            return;
        };
        let said = format!("{} duplicated", rule.name);
        let copy = AlertRule {
            id: self.alerting.next_id("rule"),
            name: format!("{} copy", rule.name),
            ..rule
        };
        self.alerting.rules.push(copy);
        self.evaluate(window, cx);
        say(said, window, cx);
    }

    fn delete_rule(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.alerting.rules.iter().position(|rule| rule.id == id) else {
            return;
        };
        let gone = self.alerting.rules.remove(at);
        self.evaluate(window, cx);
        say(format!("{} deleted", gone.name), window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerting::seed_rules;

    #[test]
    fn how_long_an_alert_lasted() {
        let rule = &seed_rules()[0];
        let event = |resolved_at| AlertEvent {
            id: "event-1".into(),
            rule: rule.id.clone(),
            name: rule.name.clone(),
            severity: rule.severity,
            metric: rule.metric,
            value: 240.0,
            fired_at: 1000.0,
            resolved_at,
        };
        assert_eq!(lasted(&event(Some(1059.0)), 9000.0), "59s");
        assert_eq!(lasted(&event(None), 1245.0), "4m 05s");
    }
}
