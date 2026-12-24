//! What the board does by itself with each reading: something going wrong at the weather's pace, an
//! incident opened for it, the on-call person's updates moving that incident along, a deploy
//! finished, and a notice for each change of state the settings ask to hear of.

use std::time::Duration;

use gpui::{Context, Window};
use sokkel_gpui::{Toast, ToastKind};
use tidevann_shared::Demo as _;

use crate::board::{Board, Hand};
use crate::data::{
    DeployState, Incident, SERVICES, SITES, Severity, State, Update, Window as Stands, city, next_code, service_at,
    site_at,
};
use crate::live::{Health, Known, ScenarioKind};
use crate::prefs::Notify;

/// How long the responder takes to find the cause, how long it watches a recovery, and how long a
/// deploy runs, in milliseconds.
const TO_IDENTIFY: i64 = 12_000;
const TO_RESOLVE: i64 = 20_000;
const DEPLOY_TIME: i64 = 8_000;

/// The title and the first update of the incident something going wrong opens.
fn opening(kind: ScenarioKind, name: &str) -> (String, String) {
    match kind {
        ScenarioKind::Spike => (
            format!("Elevated error rates on {name}"),
            format!("{name} is answering more requests with an error than usual. We are looking into it."),
        ),
        ScenarioKind::Drift => (
            format!("Slow responses from {name}"),
            format!("{name} is answering slowly. We are looking into it."),
        ),
        ScenarioKind::Region => (
            format!("Degraded performance in {name}"),
            format!("Requests through {name} are slow or failing. We are looking into it."),
        ),
    }
}

/// What the on-call person posts as an incident the board opened moves to `state`.
fn next_words(kind: ScenarioKind, state: State, name: &str) -> String {
    match (kind, state) {
        (_, State::Investigating) => String::new(),
        (ScenarioKind::Spike, State::Identified) => {
            format!("The errors follow the last deploy of {name}. We are rolling it back.")
        }
        (ScenarioKind::Spike, State::Monitoring) => {
            format!("The rollback is out and {name} answers normally again. We are watching it.")
        }
        (ScenarioKind::Drift, State::Identified) => format!("A slow query holds {name} up. We are adding capacity."),
        (ScenarioKind::Drift, State::Monitoring) => {
            format!("The capacity is in and {name} is fast again. We are watching it.")
        }
        (ScenarioKind::Drift, State::Resolved) => format!("{name} has stayed fast. This incident is resolved."),
        (ScenarioKind::Region, State::Identified) => {
            format!("A network path into {name} is dropping packets. Traffic is moving to a neighbor.")
        }
        (ScenarioKind::Region, State::Monitoring) => {
            format!("Traffic for {name} is flowing again. We are watching it.")
        }
        (_, State::Resolved) => {
            format!("{name} has answered normally for a while. This incident is resolved.")
        }
    }
}

/// How a state is said in a notice's title, and how the notice looks.
fn said(health: Health) -> (&'static str, ToastKind) {
    match health {
        Health::Operational => ("is operational again", ToastKind::Success),
        Health::Degraded => ("is degraded", ToastKind::Warning),
        Health::Outage => ("is down", ToastKind::Error),
        Health::Maintenance => ("is in maintenance", ToastKind::Info),
    }
}

fn notice(
    title: String,
    description: String,
    kind: ToastKind,
    seconds: u64,
    path: String,
    window: &mut Window,
    cx: &mut Context<Board>,
) {
    let open = Hand::new(cx).go(path);
    Toast::new(title)
        .description(description)
        .kind(kind)
        .timeout(Duration::from_secs(seconds))
        .action("Open", move |_, window, cx| open(window, cx))
        .show(window, cx);
}

impl Board {
    /// Takes one reading of everything, and moves what goes on along.
    pub fn read(&mut self, now: i64, window: &mut Window, cx: &mut Context<Self>) {
        let weather = self.prefs.weather;
        self.live
            .weather(weather.every(), weather.at_once(), self.prefs.interval, now);
        let mut known = Known {
            deploying: vec![false; SERVICES.len()],
            maintenance: vec![false; SERVICES.len()],
        };
        for deploy in self
            .deploys
            .rows()
            .iter()
            .filter(|one| one.state == DeployState::Running)
        {
            if let Some(at) = service_at(&deploy.service) {
                known.deploying[at] = true;
            }
        }
        for one in self.maintenance.rows() {
            if let Some(at) = service_at(&one.service).filter(|_| one.stands(now) == Stands::InProgress) {
                known.maintenance[at] = true;
            }
        }
        let before = (self.live.health.clone(), self.live.site_health.clone());
        self.live.tick(now, &known);
        for (service, (from, to)) in SERVICES.iter().zip(before.0.iter().zip(self.live.health.clone())) {
            self.tell_change(service.id, *from, to, format!("services/{}", service.id), window, cx);
        }
        for (site, (from, to)) in SITES.iter().zip(before.1.iter().zip(self.live.site_health.clone())) {
            self.tell_change(site.city, *from, to, "regions".into(), window, cx);
        }

        self.finish_deploys(now, window, cx);
        if self.prefs.auto_incidents {
            self.open_incidents(now, window, cx);
        }
        if self.prefs.responder {
            self.respond(now, window, cx);
        }
    }

    fn tell_change(
        &self,
        name: &str,
        from: Health,
        to: Health,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let told = match self.prefs.notify {
            Notify::All => from != to,
            Notify::Outages => from != to && (from == Health::Outage || to == Health::Outage),
            Notify::Off => false,
        };
        if told {
            let (words, kind) = said(to);
            let was = format!("It was {}.", from.word());
            notice(format!("{name} {words}"), was, kind, 6, path, window, cx);
        }
    }

    /// Tells the incidents opened and resolved since it last looked.
    pub fn tell_incidents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stand = self.incidents.rows().iter();
        let stand = stand.map(|row| (row.id.clone(), row.state)).collect();
        let last = std::mem::replace(&mut self.seen, stand);
        if self.prefs.notify == Notify::Off {
            return;
        }
        for row in self.incidents.rows() {
            let (words, kind, seconds) = match last.get(&row.id) {
                None if row.open() && row.severity == Severity::Minor => ("opened", ToastKind::Warning, 8),
                None if row.open() => ("opened", ToastKind::Error, 8),
                Some(was) if *was != State::Resolved && !row.open() => ("resolved", ToastKind::Success, 6),
                _ => continue,
            };
            let title = format!("{} {words}", row.code);
            let path = format!("incidents/{}", row.id);
            notice(title, row.title.clone(), kind, seconds, path, window, cx);
        }
    }

    fn finish_deploys(&mut self, now: i64, window: &mut Window, cx: &mut Context<Self>) {
        let done = |state, at| state == DeployState::Running && now - at >= DEPLOY_TIME;
        let rows = self.deploys.rows().iter().filter(|one| done(one.state, one.at));
        for id in rows.map(|one| one.id.clone()).collect::<Vec<_>>() {
            let answer = self.deploys.update(&id, |one| one.state = DeployState::Succeeded);
            self.saved(answer, window, cx);
        }
    }

    /// An incident for each thing going wrong that has made its service or site degraded or down
    /// and that no open incident covers, given to whoever is on call.
    fn open_incidents(&mut self, now: i64, window: &mut Window, cx: &mut Context<Self>) {
        for scenario in self.live.scenarios.clone() {
            let service = scenario.service.map(|at| (SERVICES[at].id, self.live.health[at]));
            let site = scenario.site.map(|at| (SITES[at].id, self.live.site_health[at]));
            let Some((id, health)) = service.or(site) else { continue };
            let covers = |row: &Incident| {
                let held = if service.is_some() { &row.services } else { &row.sites };
                row.open() && held.iter().any(|one| one == id)
            };
            if !health.wrong() || self.opened_for.contains(&scenario.id) || self.incidents.rows().iter().any(covers) {
                continue;
            }
            self.opened_for.push(scenario.id.clone());
            let (title, message) = opening(scenario.kind, if service.is_some() { id } else { city(id) });
            let on_call = self.on_call_now().to_owned();
            let update = Update {
                at: now,
                state: State::Investigating,
                message,
                by: on_call.clone(),
            };
            let held = |one: Option<(&str, Health)>| one.map(|(id, _)| id.to_owned()).into_iter().collect();
            let code = next_code(self.incidents.rows());
            let answer = self.incidents.create(|id| Incident {
                id,
                code,
                title,
                severity: if health == Health::Outage {
                    Severity::Major
                } else {
                    Severity::Minor
                },
                state: State::Investigating,
                services: held(service),
                sites: held(site),
                assignee: on_call,
                opened: now,
                resolved: None,
                updates: vec![update],
                public: true,
                cause: Some(scenario.kind),
            });
            self.saved(answer, window, cx);
        }
    }

    /// The next update on each incident the board opened: identified after a while, monitoring
    /// once what it covers is well again, and resolved once it has stayed so.
    fn respond(&mut self, now: i64, window: &mut Window, cx: &mut Context<Self>) {
        let mut posts = Vec::new();
        for row in self.incidents.rows().iter().filter(|row| row.open()) {
            let Some(cause) = row.cause else { continue };
            let since = now - row.updates.first().map_or(row.opened, |update| update.at);
            let service = |id: &String| service_at(id).is_none_or(|at| !self.live.health[at].wrong());
            let site = |id: &String| site_at(id).is_none_or(|at| self.live.site_health[at] == Health::Operational);
            let well = row.services.iter().all(service) && row.sites.iter().all(site);
            let next = match row.state {
                State::Investigating if since >= TO_IDENTIFY => State::Identified,
                State::Identified if well => State::Monitoring,
                State::Monitoring if well && since >= TO_RESOLVE => State::Resolved,
                _ => continue,
            };
            let name = match (row.services.first(), row.sites.first()) {
                (Some(service), _) => service,
                (None, Some(site)) => city(site),
                (None, None) => "the service",
            };
            posts.push((
                row.id.clone(),
                next,
                next_words(cause, next, name),
                row.assignee.clone(),
            ));
        }
        for (id, state, message, by) in posts {
            let answer = self.incidents.update(&id, |row| row.post(state, &message, &by, now));
            self.saved(answer, window, cx);
        }
    }

    /// Follows a change of the rows, and tells and works out anew what hangs on them.
    pub fn saved<T>(
        &mut self,
        answer: tidevann_shared::backend::Answer<T>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        self.reckon(cx);
        self.tell_incidents(window, cx);
        self.frame_mut().follow(answer, cx)
    }
}
