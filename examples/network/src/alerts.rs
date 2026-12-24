//! What the watch raises: a process seen talking out for the first time, a country reached for the
//! first time, and a process moving bytes faster than its limit. What the machine did before the app
//! opened is learned without raising, and what is known is kept, so the next start raises nothing
//! again.

use std::collections::{BTreeSet, HashMap};

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui_tracking::simulate::NetworkPlace;
use sokkel_gpui_tracking::{AddressScope, ConnectionFlow};

use crate::format;
use crate::model::{Alert, AlertKind, Prefs};
use crate::watch::{Snapshot, place_of};

/// How long a process's spike one way stays quiet after it is raised, in milliseconds.
const QUIET: i64 = 2 * 60_000;
const MEGA: f64 = 1e6;

/// What was already seen, so seeing it again raises nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub processes: BTreeSet<SharedString>,
    pub countries: BTreeSet<SharedString>,
}

impl Known {
    /// Learns what a snapshot shows without raising anything.
    pub fn learn(&mut self, snapshot: &Snapshot) {
        for (flow, place) in outward(snapshot) {
            self.sees_process(flow);
            self.sees_country(place.as_ref());
        }
    }

    /// The process of a connection, where it is new.
    fn sees_process(&mut self, flow: &ConnectionFlow) -> Option<SharedString> {
        let process = flow.process.clone()?;
        self.processes.insert(process.clone()).then_some(process)
    }

    /// The country a connection reaches, where it is new.
    fn sees_country(&mut self, place: Option<&NetworkPlace>) -> Option<&'static str> {
        let country = place?.country;
        self.countries.insert(country.into()).then_some(country)
    }

    /// Forgets it all, so the next process and country seen raise again.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

/// The connections that reach another machine, on the internet or the local network, each with where
/// that is.
fn outward(snapshot: &Snapshot) -> impl Iterator<Item = (&ConnectionFlow, Option<NetworkPlace>)> {
    let out = |flow: &&ConnectionFlow| matches!(flow.scope, AddressScope::Public | AddressScope::Private);
    let connections = snapshot.connections.iter().filter(out);
    connections.map(|flow| (flow, place_of(&flow.remote.0)))
}

/// When each process last raised a spike each way.
#[derive(Default)]
pub struct Spikes(HashMap<(SharedString, bool), i64>);

/// What a live snapshot shows that is new or too fast, in the order it is seen. The alerts have no
/// ids yet.
pub fn raise(known: &mut Known, spikes: &mut Spikes, prefs: &Prefs, snapshot: &Snapshot) -> Vec<Alert> {
    let alert = |kind, title: String, detail: String, address: Option<SharedString>| Alert {
        id: String::new(),
        kind,
        title: title.into(),
        detail: detail.into(),
        at: snapshot.at,
        acknowledged: None,
        address,
    };
    let mut raised = Vec::new();
    for (flow, place) in outward(snapshot) {
        let (address, port) = &flow.remote;
        let to = match &place {
            Some(place) => format!("{address} in {}", place.location.label),
            None => address.to_string(),
        };
        if let Some(process) = known.sees_process(flow)
            && prefs.alert_process
        {
            let pid = flow.pid.map(|pid| format!("{pid} ")).unwrap_or_default();
            let protocol = flow.protocol.to_uppercase();
            raised.push(alert(
                AlertKind::Process,
                format!("{process} talked out for the first time"),
                format!("Process {pid}opened {protocol} to {to}, port {port}."),
                Some(address.clone()),
            ));
        }
        if let Some(country) = known.sees_country(place.as_ref())
            && prefs.alert_country
        {
            let process = flow.process.as_deref().unwrap_or("A process");
            raised.push(alert(
                AlertKind::Country,
                format!("First connection to {country}"),
                format!("{process} reached {to}."),
                Some(address.clone()),
            ));
        }
    }
    if !prefs.alert_spike {
        return raised;
    }
    for group in snapshot.processes.iter().filter(|group| !group.key.is_empty()) {
        let hosts = &group.remote_addresses;
        let sole = (hosts.len() == 1).then(|| hosts[0].clone());
        for (inward, rate, limit) in [
            (true, group.rate.received, prefs.spike_in),
            (false, group.rate.sent, prefs.spike_out),
        ] {
            if rate <= limit * MEGA {
                continue;
            }
            let last = spikes.0.entry((group.key.clone(), inward)).or_insert(i64::MIN / 2);
            if snapshot.at - *last < QUIET {
                continue;
            }
            *last = snapshot.at;
            let hosts = match sole.as_deref().map(place_of) {
                None => format!("{} hosts", hosts.len()),
                Some(None) => "one host".to_owned(),
                Some(Some(place)) => format!("one host in {}", place.location.label),
            };
            let (moved, way) = match inward {
                true => ("received", "receiving, from"),
                false => ("sent", "sending, to"),
            };
            raised.push(alert(
                AlertKind::Spike,
                format!("{} {moved} {}", group.key, format::rate(rate)),
                format!("Over the {limit} MB/s limit for {way} {hosts}."),
                sole.clone(),
            ));
        }
    }
    raised
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::tests::NOW;
    use crate::watch::{KEEP, Watch};

    /// The alerts of the quarter of an hour after the app opens, with the seconds they came after.
    fn quarter(prefs: &Prefs, forget: bool) -> Vec<(i64, String, String, Option<SharedString>)> {
        let (mut known, mut spikes) = (Known::default(), Spikes::default());
        let mut watch = Watch::begin(NOW, |one| known.learn(one));
        assert_eq!((known.processes.len(), known.countries.len()), (6, 21));
        if forget {
            known.forget();
        }
        let mut raised = Vec::new();
        watch.catch_up(NOW + KEEP, |one| {
            raised.extend(raise(&mut known, &mut spikes, prefs, one))
        });
        let told = |one: Alert| {
            (
                (one.at - NOW) / 1000,
                one.title.to_string(),
                one.detail.to_string(),
                one.address,
            )
        };
        raised.into_iter().map(told).collect()
    }

    /// What the web's own watch raises over the same quarter of an hour.
    #[test]
    fn the_alerts_are_the_webs() {
        let raised = quarter(&Prefs::default(), false);
        let export = "nightly-export";
        let receiving = |at, rate, city, address: &'static str| {
            (
                at,
                format!("updater received {rate} MB/s"),
                format!("Over the 5 MB/s limit for receiving, from one host in {city}."),
                Some(address.into()),
            )
        };
        let sending = |at| {
            (
                at,
                "backup sent 2.5 MB/s".to_owned(),
                "Over the 2.5 MB/s limit for sending, to one host in Sydney, Australia.".to_owned(),
                Some("203.0.113.22".into()),
            )
        };
        assert_eq!(
            raised,
            [
                (
                    60,
                    format!("{export} talked out for the first time"),
                    "Process 7408 opened TCP to 192.0.2.200 in Reykjavik, Iceland, port 443.".to_owned(),
                    Some("192.0.2.200".into())
                ),
                (
                    60,
                    "First connection to Iceland".to_owned(),
                    format!("{export} reached 192.0.2.200 in Reykjavik, Iceland."),
                    Some("192.0.2.200".into())
                ),
                receiving(104, "5.2", "Helsinki, Finland", "203.0.113.41"),
                sending(149),
                receiving(399, "5.2", "Zurich, Switzerland", "203.0.113.19"),
                sending(568),
                (
                    660,
                    "First connection to Kenya".to_owned(),
                    format!("{export} reached 192.0.2.201 in Nairobi, Kenya."),
                    Some("192.0.2.201".into())
                ),
                receiving(698, "5.3", "Helsinki, Finland", "203.0.113.41"),
            ]
        );
    }

    #[test]
    fn an_alert_that_is_off_is_not_raised() {
        let quiet = Prefs {
            alert_process: false,
            alert_spike: false,
            ..Prefs::default()
        };
        let titles = quarter(&quiet, false).into_iter().map(|one| one.1);
        assert_eq!(
            titles.collect::<Vec<_>>(),
            ["First connection to Iceland", "First connection to Kenya"]
        );
    }

    #[test]
    fn what_is_forgotten_raises_again() {
        let raised = quarter(&Prefs::default(), true);
        let first = raised.iter().filter(|one| one.0 == 1).map(|one| one.1.as_str());
        let first = first.collect::<Vec<_>>();
        assert!(first.contains(&"browser talked out for the first time"), "{first:?}");
        assert!(first.contains(&"First connection to Germany"), "{first:?}");
    }
}
