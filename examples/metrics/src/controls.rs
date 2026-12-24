//! What moves a dashboard and the editor's preview alike: the time range, the refresh, and the
//! dashboard's variables.

use std::time::Duration;

use gpui::{AnyElement, SharedString, prelude::*};
use sokkel_gpui::{RangePreset, RefreshBy, RefreshControl, SelectOption, TimeRange, TimeRangePicker};
use sokkel_gpui_charts::Variable;

use crate::app::{Hand, Metrics};
use crate::choice::Choice;
use crate::query::{INTERVALS, Preset, Range, clock_of};
use crate::source::{ALL, HOSTS, PROJECTS, SERVICES};

/// The range picker, and the refresh with when the panels were last read.
pub fn time_controls(app: &Metrics, hand: &Hand) -> [AnyElement; 2] {
    let every = app.every();
    let updated = if every > 0 && app.paused {
        "paused".to_owned()
    } else {
        format!("updated {}", clock_of(app.at, &app.zone()))
    };
    let presets = Preset::ALL.iter().map(|one| RangePreset::new(one.id(), one.word()));
    let range = TimeRangePicker::new("range")
        .value(app.range().shown(&app.local))
        .presets(presets)
        .times()
        .on_change(hand.hear(|app, range: &TimeRange, _, _| {
            let range = Range::picked(range, &app.local);
            app.look(|view| view.range = Some(range));
        }));
    let seconds = |every: u32| Duration::from_secs(every.into());
    let refresh = RefreshControl::new("refresh")
        .on_refresh(hand.hear(|app, by: &RefreshBy, _, cx| app.read_again(*by, cx)))
        .interval(seconds(every))
        .intervals(INTERVALS.map(seconds))
        .on_interval(hand.hear(|app, every: &Duration, _, _| app.view.refresh = Some(every.as_secs() as u32)))
        .refreshing(app.refreshing)
        .paused(app.paused)
        .on_paused(hand.hear(|app, paused: &bool, _, _| app.paused = *paused))
        .updated(updated);
    [range.into_any_element(), refresh.into_any_element()]
}

/// "All" of a variable's values, or one.
fn choices(values: impl IntoIterator<Item = &'static str>) -> Vec<SelectOption> {
    let all = SelectOption::new(ALL, "All");
    let values = values.into_iter().map(|value| SelectOption::new(value, value));
    std::iter::once(all).chain(values).collect()
}

/// A service, a host of that service, and a project.
pub fn variables(app: &Metrics, hand: &Hand) -> [Variable; 3] {
    let vars = &app.view.vars;
    let runs = |host: &crate::source::Host, service: &str| service == ALL || host.service == service;
    let hosts = HOSTS
        .iter()
        .filter(|host| runs(host, &vars.service))
        .map(|host| host.id);
    let service = hand.hear(move |app, service: &SharedString, _, _| {
        app.look(|view| {
            let vars = &mut view.vars;
            vars.service = service.to_string();
            if !HOSTS.iter().any(|host| host.id == vars.host && runs(host, service)) {
                vars.host = ALL.into();
            }
        });
    });
    let host = hand.hear(|app, host: &SharedString, _, _| app.look(|view| view.vars.host = host.to_string()));
    let project = hand.hear(|app, project: &SharedString, _, _| {
        app.look(|view| view.vars.project = project.to_string());
    });
    [
        Variable::select("service", "service", choices(SERVICES), vars.service.clone(), service),
        Variable::select("host", "host", choices(hosts), vars.host.clone(), host),
        Variable::select("project", "project", choices(PROJECTS), vars.project.clone(), project),
    ]
}
