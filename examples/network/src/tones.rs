//! How the map colors the links and the hosts: by the state of a host's connections, or by the
//! process that moves the most with it. The track affiliations are the slots both layers paint by,
//! each painted here in a status or chart color in place of an affiliation's, so a host and its link
//! always share one.

use gpui::SharedString;
use sokkel_gpui::TrackAffiliation;
use sokkel_gpui_tracking::ConnectionFlow;
use tidevann_shared::order::locale_compare;

use crate::model::ColorBy;

/// What a connection's state says of it, in the order a host with several is colored by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Established,
    Opening,
    Datagram,
    Closing,
}

impl Phase {
    const ALL: [Self; 4] = [Self::Established, Self::Opening, Self::Datagram, Self::Closing];

    pub fn of(state: Option<&str>) -> Self {
        match state {
            None | Some("") => Self::Datagram,
            Some("ESTABLISHED") => Self::Established,
            Some(state) if state.starts_with("SYN") => Self::Opening,
            Some(_) => Self::Closing,
        }
    }

    /// The run state its chip takes its color from.
    pub fn status(self) -> &'static str {
        match self {
            Self::Established => "succeeded",
            Self::Opening => "queued",
            Self::Datagram => "running",
            Self::Closing => "cancelled",
        }
    }

    fn slot(self) -> Slot {
        let (label, tone, color) = match self {
            Self::Established => ("Established", TrackAffiliation::Friend, "status-succeeded"),
            Self::Opening => ("Opening", TrackAffiliation::Pending, "status-queued"),
            Self::Datagram => ("Datagram (UDP)", TrackAffiliation::Unknown, "status-running"),
            Self::Closing => ("Closing", TrackAffiliation::Neutral, "status-cancelled"),
        };
        Slot {
            label: label.into(),
            tone,
            color,
        }
    }
}

/// A line of the legend: the affiliation that stands for it on the map, and the color it has.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub label: SharedString,
    pub tone: TrackAffiliation,
    pub color: &'static str,
}

/// The slots the busiest processes take in turn.
const PROCESSES: [(TrackAffiliation, &str); 4] = [
    (TrackAffiliation::Friend, "chart-1"),
    (TrackAffiliation::Neutral, "chart-2"),
    (TrackAffiliation::Unknown, "chart-3"),
    (TrackAffiliation::Pending, "chart-4"),
];
/// The one every other process shares.
const OTHER: TrackAffiliation = TrackAffiliation::Hostile;

pub struct Coloring {
    by: ColorBy,
    pub slots: Vec<Slot>,
}

/// The processes of these connections, the busiest first: by bytes, and by how many they are.
fn busiest<'a>(flows: impl IntoIterator<Item = &'a ConnectionFlow>) -> Vec<(SharedString, f64)> {
    let mut totals: Vec<(SharedString, f64)> = Vec::new();
    for flow in flows {
        let name = flow.process.clone().unwrap_or_default();
        let weight = flow.bytes.sum() + 1.0;
        match totals.iter_mut().find(|(one, _)| *one == name) {
            Some((_, total)) => *total += weight,
            None => totals.push((name, weight)),
        }
    }
    totals.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| locale_compare(&a.0, &b.0, false)));
    totals
}

impl Coloring {
    /// How the map colors by `by`, over the connections shown now.
    pub fn new(by: ColorBy, flows: &[ConnectionFlow]) -> Self {
        let slots = match by {
            ColorBy::State => Phase::ALL.map(Phase::slot).to_vec(),
            ColorBy::Process => {
                let named = busiest(flows).into_iter().filter(|(name, _)| !name.is_empty());
                let slot = |((label, _), (tone, color)): (_, (TrackAffiliation, _))| Slot { label, tone, color };
                let other = Slot {
                    label: "Other".into(),
                    tone: OTHER,
                    color: "muted-foreground",
                };
                named.zip(PROCESSES).map(slot).chain([other]).collect()
            }
        };
        Self { by, slots }
    }

    /// The tone of a remote host, from its connections.
    pub fn tone<'a>(&self, flows: impl IntoIterator<Item = &'a ConnectionFlow>) -> TrackAffiliation {
        match self.by {
            ColorBy::State => {
                let phases = flows.into_iter().map(|flow| Phase::of(flow.state.as_deref()));
                phases.min().unwrap_or(Phase::Closing).slot().tone
            }
            ColorBy::Process => {
                let top = busiest(flows).into_iter().next();
                let named = |(name, _): (SharedString, f64)| {
                    let slot = self.slots.iter().find(|slot| slot.label == name && slot.tone != OTHER);
                    slot.map(|slot| slot.tone)
                };
                top.and_then(named).unwrap_or(OTHER)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::Watch;
    use crate::watch::tests::NOW;

    /// The first letters of each remote host's tone, and the legend.
    fn read(watch: &Watch, by: ColorBy) -> (String, Vec<String>) {
        let shown = watch.latest();
        let coloring = Coloring::new(by, &shown.connections);
        let tone = |tone| match tone {
            TrackAffiliation::Friend => 'f',
            TrackAffiliation::Hostile => 'h',
            TrackAffiliation::Neutral => 'n',
            TrackAffiliation::Unknown => 'u',
            TrackAffiliation::Pending => 'p',
        };
        let hosts = shown
            .remotes
            .iter()
            .map(|flow| tone(coloring.tone(shown.to(&flow.group.key))));
        (
            hosts.collect(),
            coloring.slots.iter().map(|slot| slot.label.to_string()).collect(),
        )
    }

    /// The tones the web's `tones.ts` gives the hosts of the same readings, the busiest host first.
    #[test]
    fn the_hosts_are_colored_as_the_webs_are() {
        let mut watch = Watch::begin(NOW, |_| {});
        let (state, legend) = read(&watch, ColorBy::State);
        assert_eq!(state, "fffuffffuufffnnfunfnffffu");
        assert_eq!(legend, ["Established", "Opening", "Datagram (UDP)", "Closing"]);
        let (process, legend) = read(&watch, ColorBy::Process);
        assert_eq!(process, "fffffffnffffffffffffnuppf");
        assert_eq!(legend, ["browser", "sync", "mail", "shell", "Other"]);
        watch.catch_up(NOW + 75_000, |_| {});
        assert_eq!(read(&watch, ColorBy::State).0, "ufffnfffffffffufffffffu");
        let (process, legend) = read(&watch, ColorBy::Process);
        assert_eq!(process, "ffnfffffuffffffffffuhpf");
        assert_eq!(legend, ["browser", "nightly-export", "sync", "mail", "Other"]);
    }
}
