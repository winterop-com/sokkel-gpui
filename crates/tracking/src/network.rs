//! Network connections as flows and tracks. An app reads the records from its host. The module puts
//! them in groups by remote host or by process, or lists each connection, with byte rates in a
//! moving window. The flows with a location become tracks, and links from home to each remote host,
//! for a map.
//!
//! The location of an address comes from the app. This crate contains no location database and
//! calls no service. It never looks up an address that has no place on the internet, such as a
//! loopback, private or link-local address.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::rc::Rc;
use std::time::Duration;

use gpui::SharedString;
use sokkel_gpui::{TrackKind, millis};

use crate::{Position, Track};

/// The bytes, or the bytes per second, in each direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traffic {
    pub received: f64,
    pub sent: f64,
}

impl Traffic {
    pub fn new(received: f64, sent: f64) -> Self {
        Self { received, sent }
    }

    /// The sum of both directions.
    pub fn sum(self) -> f64 {
        self.received + self.sent
    }

    fn map2(self, other: Self, by: impl Fn(f64, f64) -> f64) -> Self {
        Self::new(by(self.received, other.received), by(self.sent, other.sent))
    }

    fn add(&mut self, more: Self) {
        *self = self.map2(more, |a, b| a + b);
    }

    fn over(self, span: Duration) -> Self {
        let seconds = span.as_secs_f64();
        Self::new(self.received / seconds, self.sent / seconds)
    }
}

/// One connection at one moment, as the app reads it from its host.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionRecord {
    /// The name of the process.
    pub process: Option<SharedString>,
    pub pid: Option<u32>,
    /// The protocol: `tcp`, `udp`, `tcp6` and others.
    pub protocol: SharedString,
    pub local: (SharedString, u16),
    pub remote: (SharedString, u16),
    /// The state of the socket, such as `ESTABLISHED`.
    pub state: Option<SharedString>,
    /// The bytes of the connection. They are the total of the connection, or the number since its
    /// last record for a tracker with [`FlowTracker::deltas`]. It is `None` when the host does not
    /// count them.
    pub bytes: Option<Traffic>,
    /// The time when the app read the record.
    pub at: i64,
}

/// The scope of an address. Only `Public` addresses get a location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AddressScope {
    Public,
    Private,
    Loopback,
    LinkLocal,
    Multicast,
    Unspecified,
}

/// The location of an address, from the lookup of the app.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub position: Position,
    /// The text for the place on a map: a city, a country, the name of a network.
    pub label: SharedString,
}

/// An address without the brackets and the port after it, and without its zone (`%en0`).
fn address_of(written: &str) -> Option<IpAddr> {
    let plain = written.trim();
    let plain = match plain.strip_prefix('[') {
        Some(rest) => rest.split_once(']')?.0,
        None => plain,
    };
    let plain = plain.split('%').next()?;
    Some(plain.parse::<IpAddr>().ok()?.to_canonical())
}

/// Gives one form of an address for all ways to write it. The function removes brackets, a zone,
/// and a port after an address in brackets. It writes an IPv4 address that is mapped into IPv6 as
/// IPv4.
pub fn normalize_address(address: &str) -> SharedString {
    match address_of(address) {
        Some(address) => address.to_string().into(),
        None => address.trim().to_lowercase().into(),
    }
}

/// The scope of an address. Text that is not an address gives `Unspecified`.
pub fn address_scope(address: &str) -> AddressScope {
    match address_of(address) {
        Some(IpAddr::V4(four)) => match four.octets() {
            [0, ..] => AddressScope::Unspecified,
            [127, ..] => AddressScope::Loopback,
            [169, 254, ..] => AddressScope::LinkLocal,
            // the last of these is what a carrier shares between its customers
            [10, ..] | [172, 16..=31, ..] | [192, 168, ..] | [100, 64..=127, ..] => AddressScope::Private,
            [224..=255, ..] => AddressScope::Multicast,
            _ => AddressScope::Public,
        },
        Some(IpAddr::V6(six)) if six.is_unspecified() => AddressScope::Unspecified,
        Some(IpAddr::V6(six)) if six.is_loopback() => AddressScope::Loopback,
        Some(IpAddr::V6(six)) if six.is_unicast_link_local() => AddressScope::LinkLocal,
        Some(IpAddr::V6(six)) if six.is_unique_local() => AddressScope::Private,
        Some(IpAddr::V6(six)) if six.is_multicast() => AddressScope::Multicast,
        Some(IpAddr::V6(_)) => AddressScope::Public,
        None => AddressScope::Unspecified,
    }
}

/// The connections to one remote host, or of one process, in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowGroup {
    /// The key of the group: the remote address, or the name of the process.
    pub key: SharedString,
    /// The number of connections in the group. Each counts one time in the window.
    pub connections: usize,
    /// The remote addresses of the group. The addresses, processes, protocols and ports of a group
    /// are each sorted.
    pub remote_addresses: Vec<SharedString>,
    pub processes: Vec<SharedString>,
    pub protocols: Vec<SharedString>,
    pub remote_ports: Vec<u16>,
    /// The bytes in the window.
    pub bytes: Traffic,
    /// The bytes per second, in the window.
    pub rate: Traffic,
    /// The time of the last record of the group.
    pub last_seen: i64,
}

/// The connections to one remote host, with its location. The key of the group is the address.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteFlow {
    pub group: FlowGroup,
    pub scope: AddressScope,
    /// The location of the address, when the address is public and the app's lookup knows it.
    pub location: Option<Location>,
}

/// One connection in the window, from its latest record.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionFlow {
    /// The key of the connection, from its process, its protocol and both ends.
    pub key: SharedString,
    pub process: Option<SharedString>,
    pub pid: Option<u32>,
    /// The protocol, in lower case.
    pub protocol: SharedString,
    pub local: (SharedString, u16),
    pub remote: (SharedString, u16),
    pub state: Option<SharedString>,
    pub scope: AddressScope,
    pub location: Option<Location>,
    /// The bytes in the window.
    pub bytes: Traffic,
    /// The bytes per second, in the window.
    pub rate: Traffic,
    /// The bytes since the first record: the last totals of the connection, or the sum of every
    /// delta.
    pub total: Traffic,
    /// Whether the records count bytes. If they do not, the traffic of the connection is 0 and has
    /// no meaning.
    pub metered: bool,
    pub first_seen: i64,
    pub last_seen: i64,
}

/// A connection as its records so far have it.
struct Connection {
    flow: ConnectionFlow,
    /// The running totals of its last record.
    counted: Option<Traffic>,
    samples: Vec<(i64, Traffic)>,
}

/// Reads connection records while the app polls its host, and puts them in groups. Each group has
/// its bytes and their rates in a moving window.
pub struct FlowTracker {
    window: Duration,
    deltas: bool,
    locate: Option<Rc<dyn Fn(&str) -> Option<Location>>>,
    connections: BTreeMap<SharedString, Connection>,
    located: BTreeMap<SharedString, Option<Location>>,
    latest: i64,
}

impl Default for FlowTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl FlowTracker {
    pub fn new() -> Self {
        Self {
            window: Duration::from_secs(10),
            deltas: false,
            locate: None,
            connections: BTreeMap::new(),
            located: BTreeMap::new(),
            latest: 0,
        }
    }

    /// Sets the length of the window for rates and bytes. The default is 10 seconds.
    pub fn window(mut self, window: Duration) -> Self {
        self.window = window;
        self
    }

    /// Makes the tracker read the bytes of a record as the number since the last record, and not as
    /// the total of the connection.
    pub fn deltas(mut self) -> Self {
        self.deltas = true;
        self
    }

    /// Sets the app's lookup for the location of an address. The tracker looks up each address one
    /// time, and stores the answer.
    pub fn locate(mut self, locate: impl Fn(&str) -> Option<Location> + 'static) -> Self {
        self.locate = Some(Rc::new(locate));
        self
    }

    /// Reads records. When the counts are totals, the bytes of a connection count from its second
    /// record.
    pub fn add(&mut self, records: impl IntoIterator<Item = ConnectionRecord>) {
        for record in records {
            self.add_one(record);
        }
    }

    fn add_one(&mut self, record: ConnectionRecord) {
        let protocol: SharedString = record.protocol.to_lowercase().into();
        let local = (normalize_address(&record.local.0), record.local.1);
        let remote = (normalize_address(&record.remote.0), record.remote.1);
        let owner = match (record.pid, &record.process) {
            (Some(pid), _) => pid.to_string(),
            (None, Some(process)) => process.to_string(),
            (None, None) => String::new(),
        };
        let key = format!("{owner} {protocol} {} {} {} {}", local.0, local.1, remote.0, remote.1);
        let key = SharedString::from(key);
        let connection = self.connections.entry(key.clone()).or_insert_with(|| Connection {
            flow: ConnectionFlow {
                key,
                process: None,
                pid: None,
                protocol,
                scope: address_scope(&remote.0),
                local,
                remote,
                state: None,
                location: None,
                bytes: Traffic::default(),
                rate: Traffic::default(),
                total: Traffic::default(),
                metered: false,
                first_seen: record.at,
                last_seen: record.at,
            },
            counted: None,
            samples: Vec::new(),
        });
        let flow = &mut connection.flow;
        // the latest record says the state; an older one that comes late does not undo it
        if record.at >= flow.last_seen && record.state.is_some() {
            flow.state = record.state;
        }
        flow.process = record.process.or(flow.process.take());
        flow.pid = record.pid.or(flow.pid);
        flow.first_seen = flow.first_seen.min(record.at);
        flow.last_seen = flow.last_seen.max(record.at);
        flow.metered |= record.bytes.is_some();
        self.latest = self.latest.max(record.at);
        let bytes = record.bytes.unwrap_or_default();
        let moved = match (self.deltas, connection.counted.replace(bytes)) {
            (true, _) => bytes,
            // a first record has nothing to count from
            (false, None) => {
                flow.total = bytes;
                return;
            }
            // a total that fell means the counter started again
            (false, Some(before)) => bytes.map2(before, |now, before| if now >= before { now - before } else { now }),
        };
        flow.total.add(moved);
        connection.samples.push((record.at, moved));
    }

    /// Drops what fell out of the window that ends at `now`, and adds up the rest.
    fn measure(&mut self, now: Option<i64>) {
        let from = now.unwrap_or(self.latest).saturating_sub(millis(self.window));
        self.connections
            .retain(|_, connection| connection.flow.last_seen > from);
        for connection in self.connections.values_mut() {
            connection.samples.retain(|(at, _)| *at > from);
            let mut bytes = Traffic::default();
            connection.samples.iter().for_each(|(_, moved)| bytes.add(*moved));
            connection.flow.bytes = bytes;
            connection.flow.rate = bytes.over(self.window);
        }
    }

    fn gather(&mut self, now: Option<i64>, key: impl Fn(&ConnectionFlow) -> SharedString) -> Vec<FlowGroup> {
        self.measure(now);
        let mut groups = BTreeMap::<SharedString, Vec<&ConnectionFlow>>::new();
        for Connection { flow, .. } in self.connections.values() {
            groups.entry(key(flow)).or_default().push(flow);
        }
        let mut groups = groups
            .into_iter()
            .map(|(key, flows)| {
                let mut bytes = Traffic::default();
                flows.iter().for_each(|flow| bytes.add(flow.bytes));
                FlowGroup {
                    key,
                    connections: flows.len(),
                    remote_addresses: sorted(flows.iter().map(|flow| flow.remote.0.clone())),
                    processes: sorted(flows.iter().filter_map(|flow| flow.process.clone())),
                    protocols: sorted(flows.iter().map(|flow| flow.protocol.clone())),
                    remote_ports: sorted(flows.iter().map(|flow| flow.remote.1)),
                    bytes,
                    rate: bytes.over(self.window),
                    last_seen: flows.iter().map(|flow| flow.last_seen).max().unwrap_or(0),
                }
            })
            .collect::<Vec<_>>();
        groups.sort_by(|a, b| busiest(a.rate, b.rate));
        groups
    }

    /// The connections by remote host, with the busiest first, in the window that ends at `now`, or
    /// at the latest record.
    pub fn by_remote(&mut self, now: impl Into<Option<i64>>) -> Vec<RemoteFlow> {
        let groups = self.gather(now.into(), |flow| flow.remote.0.clone());
        groups
            .into_iter()
            .map(|group| RemoteFlow {
                scope: address_scope(&group.key),
                location: self.place(&group.key),
                group,
            })
            .collect()
    }

    /// The connections by process, with the busiest first. Connections without a process are in a
    /// group without a name.
    pub fn by_process(&mut self, now: impl Into<Option<i64>>) -> Vec<FlowGroup> {
        self.gather(now.into(), |flow| flow.process.clone().unwrap_or_default())
    }

    /// Each connection separately, with the busiest first, and then the newest.
    pub fn by_connection(&mut self, now: impl Into<Option<i64>>) -> Vec<ConnectionFlow> {
        self.measure(now.into());
        let flows = self.connections.values().map(|connection| connection.flow.clone());
        let mut flows = flows.collect::<Vec<_>>();
        flows.sort_by(|a, b| busiest(a.rate, b.rate).then(b.first_seen.cmp(&a.first_seen)));
        for flow in &mut flows {
            flow.location = self.place(&flow.remote.0);
        }
        flows
    }

    /// Removes all records and all stored locations.
    pub fn clear(&mut self) {
        self.connections.clear();
        self.located.clear();
        self.latest = 0;
    }

    fn place(&mut self, address: &SharedString) -> Option<Location> {
        let locate = self.locate.as_ref()?;
        if address_scope(address) != AddressScope::Public {
            return None;
        }
        let known = self.located.entry(address.clone()).or_insert_with(|| locate(address));
        known.clone()
    }
}

fn busiest(a: Traffic, b: Traffic) -> Ordering {
    b.sum().total_cmp(&a.sum())
}

fn sorted<T: Ord>(values: impl Iterator<Item = T>) -> Vec<T> {
    values.collect::<BTreeSet<_>>().into_iter().collect()
}

/// A line on a map from home to a remote host.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowLink {
    /// The id of the track of the remote host.
    pub id: SharedString,
    pub from: Position,
    pub to: Position,
    pub rate: Traffic,
}

/// The remote hosts with a location as tracks of the kind `Other` from the source `network`, and a
/// link from home to each. The result does not include a host without a location.
pub fn flow_tracks(flows: &[RemoteFlow], home: Position) -> (Vec<Track>, Vec<FlowLink>) {
    let located = flows
        .iter()
        .filter_map(|flow| Some((&flow.group, flow.location.as_ref()?)));
    located
        .map(|(group, place)| {
            let mut track = Track::new(format!("flow:{}", group.key), TrackKind::Other, place.position);
            track.label = Some(group.key.clone());
            track.updated_at = Some(group.last_seen);
            track.source = Some("network".into());
            track.keep("address", Some(group.key.as_ref()));
            track.keep("place", Some(place.label.as_ref()));
            track.keep("connections", Some(group.connections));
            track.keep("processes", Some(group.processes.join(", ")));
            track.keep("protocols", Some(group.protocols.join(", ")));
            let ports = group.remote_ports.iter().map(u16::to_string).collect::<Vec<_>>();
            track.keep("remotePorts", Some(ports.join(", ")));
            track.keep("bytesIn", Some(group.bytes.received));
            track.keep("bytesOut", Some(group.bytes.sent));
            track.keep("rateIn", Some(group.rate.received));
            track.keep("rateOut", Some(group.rate.sent));
            let link = FlowLink {
                id: track.id.clone(),
                from: home,
                to: place.position,
                rate: group.rate,
            };
            (track, link)
        })
        .unzip()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A connection of `worker` from this host, on addresses kept for documentation.
    fn record(remote: &'static str, port: u16, received: f64, sent: f64, at: i64) -> ConnectionRecord {
        ConnectionRecord {
            process: Some("worker".into()),
            pid: Some(4100),
            protocol: "tcp".into(),
            local: ("192.168.1.20".into(), port),
            remote: (remote.into(), 443),
            state: Some("ESTABLISHED".into()),
            bytes: Some(Traffic::new(received, sent)),
            at,
        }
    }

    fn locate(address: &str) -> Option<Location> {
        let (position, label) = match address {
            "203.0.113.10" => ((50.11, 8.68), "Frankfurt"),
            "2001:db8::5" => ((52.37, 4.9), "Amsterdam"),
            _ => return None,
        };
        Some(Location {
            position,
            label: label.into(),
        })
    }

    #[test]
    fn an_address_names_a_kind_of_place() {
        use AddressScope::*;
        for (scope, addresses) in [
            (Loopback, &["127.0.0.1", "127.8.9.10", "::1"][..]),
            (
                Private,
                &[
                    "10.0.0.5",
                    "172.31.255.255",
                    "192.168.1.20",
                    "100.64.0.1",
                    "fd12:3456::1",
                    "::ffff:10.1.2.3",
                ],
            ),
            (LinkLocal, &["169.254.10.20", "fe80::1", "fe80::1%en0"]),
            (Multicast, &["224.0.0.251", "ff02::fb"]),
            (
                Unspecified,
                &["0.0.0.0", "::", "*", "no address", "256.1.1.1", "1.2.3", "1::2::3", ""],
            ),
            (
                Public,
                &[
                    "203.0.113.10",
                    "172.32.0.1",
                    "100.128.0.1",
                    "[2001:db8::5]:443",
                    "::ffff:203.0.113.10",
                ],
            ),
        ] {
            for address in addresses {
                assert_eq!(address_scope(address), scope, "{address}");
            }
        }
        for (written, plain) in [
            (" [2001:DB8::5]:443 ", "2001:db8::5"),
            ("fe80::1%en0", "fe80::1"),
            ("0:0:0:0:0:ffff:203.0.113.10", "203.0.113.10"),
            ("*", "*"),
        ] {
            assert_eq!(normalize_address(written), plain);
        }
    }

    #[test]
    fn running_totals_count_from_the_second_record() {
        let mut tracker = FlowTracker::new();
        tracker.add([
            record("203.0.113.10", 1, 1000.0, 500.0, 0),
            record("203.0.113.10", 1, 6000.0, 1500.0, 1000),
            record("203.0.113.10", 1, 16000.0, 2500.0, 2000),
        ]);
        let flow = &tracker.by_remote(None)[0];
        assert_eq!((flow.group.connections, flow.group.last_seen), (1, 2000));
        assert_eq!(flow.group.bytes, Traffic::new(15000.0, 2000.0));
        assert_eq!(flow.group.rate, Traffic::new(1500.0, 200.0));
        let one = &tracker.by_connection(None)[0];
        assert_eq!((one.total, one.metered), (Traffic::new(16000.0, 2500.0), true));
        // a total that fell started again
        tracker.add([record("203.0.113.10", 1, 300.0, 2500.0, 12_500)]);
        assert_eq!(tracker.by_remote(None)[0].group.bytes, Traffic::new(300.0, 0.0));
    }

    #[test]
    fn deltas_are_counted_as_they_come_and_fall_out_of_the_window() {
        let mut tracker = FlowTracker::new().deltas().window(Duration::from_secs(5));
        tracker.add([
            record("203.0.113.10", 1, 1000.0, 0.0, 0),
            record("198.51.100.7", 2, 50.0, 0.0, 0),
            record("203.0.113.10", 1, 2000.0, 0.0, 4000),
        ]);
        let received = |flows: Vec<RemoteFlow>| flows.iter().map(|flow| flow.group.bytes.received).collect::<Vec<_>>();
        assert_eq!(received(tracker.by_remote(4000)), [3000.0, 50.0]);
        assert_eq!(received(tracker.by_remote(6000)), [2000.0]);
        assert_eq!(tracker.by_connection(None)[0].total.received, 3000.0);
        tracker.clear();
        assert!(tracker.by_remote(None).is_empty() && tracker.by_process(None).is_empty());
    }

    #[test]
    fn connections_gather_by_host_and_by_process() {
        let mut tracker = FlowTracker::new().deltas();
        let mut scheduler = record("203.0.113.10", 3, 5000.0, 0.0, 0);
        (scheduler.process, scheduler.pid) = (Some("scheduler".into()), None);
        scheduler.remote.1 = 8443;
        let mut nobody = record("::ffff:203.0.113.10", 4, 0.0, 10.0, 0);
        (nobody.process, nobody.pid, nobody.protocol) = (None, None, "TCP6".into());
        tracker.add([
            record("198.51.100.7", 1, 100.0, 0.0, 0),
            record("203.0.113.10", 2, 5000.0, 0.0, 0),
            scheduler,
            nobody,
        ]);
        let hosts = tracker.by_remote(None);
        assert_eq!(
            hosts.iter().map(|flow| flow.group.key.as_ref()).collect::<Vec<_>>(),
            ["203.0.113.10", "198.51.100.7"]
        );
        let busiest = &hosts[0].group;
        assert_eq!((busiest.connections, &busiest.remote_ports), (3, &vec![443, 8443]));
        assert_eq!(busiest.processes, ["scheduler", "worker"]);
        assert_eq!(busiest.protocols, ["tcp", "tcp6"]);
        let processes = tracker.by_process(None);
        let counted = processes.iter().map(|group| (group.key.as_ref(), group.connections));
        assert_eq!(counted.collect::<Vec<_>>(), [("worker", 2), ("scheduler", 1), ("", 1)]);
    }

    #[test]
    fn a_connection_keeps_its_latest_state_and_the_newest_come_first() {
        let mut tracker = FlowTracker::new();
        let still = |remote, port, state: &'static str, at| ConnectionRecord {
            state: Some(state.into()),
            bytes: None,
            ..record(remote, port, 0.0, 0.0, at)
        };
        tracker.add([
            still("203.0.113.10", 1, "SYN_SENT", 0),
            still("198.51.100.7", 2, "ESTABLISHED", 1000),
            still("203.0.113.10", 1, "CLOSE_WAIT", 1000),
            still("203.0.113.10", 1, "ESTABLISHED", 500),
        ]);
        let flows = tracker.by_connection(None);
        assert_eq!(flows[0].remote.0, "198.51.100.7");
        assert_eq!(
            (flows[1].state.as_deref(), flows[1].metered),
            (Some("CLOSE_WAIT"), false)
        );
        assert_eq!((flows[1].first_seen, flows[1].last_seen), (0, 1000));
    }

    #[test]
    fn only_public_hosts_are_looked_up_and_each_once() {
        let asked = Rc::new(RefCell::new(Vec::new()));
        let log = asked.clone();
        let mut tracker = FlowTracker::new().deltas().locate(move |address| {
            log.borrow_mut().push(address.to_owned());
            locate(address)
        });
        let hosts = [
            "203.0.113.10",
            "192.0.2.99",
            "2001:db8::5",
            "127.0.0.1",
            "10.0.0.8",
            "fe80::1%en0",
        ];
        tracker.add(hosts.map(|host| record(host, 1, 2000.0, 100.0, 500)));
        tracker.by_remote(None);
        let flows = tracker.by_remote(None);
        asked.borrow_mut().sort();
        assert_eq!(*asked.borrow(), ["192.0.2.99", "2001:db8::5", "203.0.113.10"]);

        let home = (59.91, 10.75);
        let (tracks, links) = flow_tracks(&flows, home);
        assert_eq!(
            tracks.iter().map(|track| track.id.as_ref()).collect::<Vec<_>>(),
            ["flow:2001:db8::5", "flow:203.0.113.10"]
        );
        assert_eq!(
            (tracks[1].text("place"), tracks[1].text("remotePorts")),
            (Some("Frankfurt"), Some("443"))
        );
        assert_eq!(
            (tracks[1].number("rateIn"), tracks[1].updated_at),
            (Some(200.0), Some(500))
        );
        assert_eq!((links[1].from, links[1].to), (home, (50.11, 8.68)));
    }
}
