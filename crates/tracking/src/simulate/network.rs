//! A simulated machine with network connections. Its hosts are addresses on the documentation
//! networks (203.0.113.0/24, 198.51.100.0/24, 192.0.2.0/24 and 2001:db8::/32). These addresses are
//! not of real hosts. Each has a location in a city.

use std::net::IpAddr;

use gpui::SharedString;

use super::draw::{Run, whole};
use crate::{ConnectionRecord, Location, Traffic, normalize_address};

/// The processes that the machine runs from the start, each with its process id.
pub const NETWORK_PROCESSES: [(&str, u32); 6] = [BROWSER, MAIL, SYNC, UPDATER, BACKUP, SHELL];

const BROWSER: (&str, u32) = ("browser", 4211);
const MAIL: (&str, u32) = ("mail", 3302);
const SYNC: (&str, u32) = ("sync", 2950);
const UPDATER: (&str, u32) = ("updater", 1877);
const BACKUP: (&str, u32) = ("backup", 5120);
const SHELL: (&str, u32) = ("shell", 6034);

/// The process that starts later. The machine does not know it.
pub const NETWORK_NEWCOMER: (&str, u32) = ("nightly-export", 7408);

/// The location of a simulated host, and its country.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkPlace {
    pub location: Location,
    pub country: &'static str,
}

type City = (&'static str, &'static str, f64, f64);

/// Where the common hosts are: the cities data centers and offices gather in.
const CITIES: [City; 26] = [
    ("Frankfurt", "Germany", 50.11, 8.68),
    ("Amsterdam", "Netherlands", 52.37, 4.9),
    ("London", "United Kingdom", 51.51, -0.13),
    ("Dublin", "Ireland", 53.35, -6.26),
    ("Stockholm", "Sweden", 59.33, 18.07),
    ("Paris", "France", 48.86, 2.35),
    ("Ashburn", "United States", 39.04, -77.49),
    ("New York", "United States", 40.71, -74.01),
    ("Chicago", "United States", 41.88, -87.63),
    ("Dallas", "United States", 32.78, -96.8),
    ("San Jose", "United States", 37.34, -121.89),
    ("Seattle", "United States", 47.61, -122.33),
    ("Toronto", "Canada", 43.65, -79.38),
    ("Oslo", "Norway", 59.91, 10.75),
    ("Copenhagen", "Denmark", 55.68, 12.57),
    ("Helsinki", "Finland", 60.17, 24.94),
    ("Warsaw", "Poland", 52.23, 21.01),
    ("Madrid", "Spain", 40.42, -3.7),
    ("Milan", "Italy", 45.46, 9.19),
    ("Zurich", "Switzerland", 47.38, 8.54),
    ("Tokyo", "Japan", 35.69, 139.69),
    ("Singapore", "Singapore", 1.35, 103.82),
    ("Sydney", "Australia", -33.87, 151.21),
    ("S\u{e3}o Paulo", "Brazil", -23.55, -46.63),
    ("Mumbai", "India", 19.08, 72.88),
    ("Seoul", "South Korea", 37.57, 126.98),
];

/// Where the rare hosts are, reached by nothing but a process new to the machine.
const RARE: [City; 4] = [
    ("Reykjavik", "Iceland", 64.15, -21.94),
    ("Nairobi", "Kenya", -1.29, 36.82),
    ("Santiago", "Chile", -33.45, -70.67),
    ("Auckland", "New Zealand", -36.85, 174.76),
];

/// The location of a documentation address. It is `None` for any other address.
pub fn network_place(address: &str) -> Option<NetworkPlace> {
    let (city, country, lat, lon) = match normalize_address(address).parse::<IpAddr>().ok()? {
        IpAddr::V4(four) => match four.octets().map(usize::from) {
            [203, 0, 113, host] => CITIES[host % CITIES.len()],
            [198, 51, 100, host] => CITIES[(host * 7 + 3) % CITIES.len()],
            [192, 0, 2, host] => RARE[host % RARE.len()],
            _ => return None,
        },
        IpAddr::V6(six) => match six.segments() {
            [0x2001, 0xdb8, .., last] => CITIES[(usize::from(last) * 5 + 1) % CITIES.len()],
            _ => return None,
        },
    };
    Some(NetworkPlace {
        location: Location {
            position: (lat, lon),
            label: format!("{city}, {country}").into(),
        },
        country,
    })
}

/// The remote hosts of a simulated machine: the usual hosts, and the hosts to which only the newcomer connects.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkHosts {
    pub common: Vec<SharedString>,
    pub rare: Vec<SharedString>,
}

/// Documentation addresses only, each one [`network_place`] places.
impl Default for NetworkHosts {
    fn default() -> Self {
        let all = |addresses: Vec<String>| addresses.into_iter().map(Into::into).collect();
        let mut common = (10..70).map(|host| format!("203.0.113.{host}")).collect::<Vec<_>>();
        common.extend((20..50).map(|host| format!("198.51.100.{host}")));
        common.extend((1..=8).map(|host| format!("2001:db8:4::{host:x}")));
        Self {
            common: all(common),
            rare: all((200..204).map(|host| format!("192.0.2.{host}")).collect()),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Opening,
    Open,
    /// With the seconds left.
    Closing(u32),
}

struct Connection {
    process: (&'static str, u32),
    udp: bool,
    local: (&'static str, u16),
    remote: (SharedString, u16),
    state: Option<&'static str>,
    phase: Phase,
    /// The second it closes at.
    ends: i64,
    /// Bytes a second it moves while open.
    rate: Traffic,
    bytes: Traffic,
    /// Whether it moves in bursts now and then, as a page loads.
    bursty: bool,
}

/// A simulated machine. Six processes open and close connections, each at its own rate. Each second
/// gives the connection table of a host, with the total bytes of each connection. The updater
/// downloads in bursts, and the backup uploads in bursts.
///
/// A process that the machine has not run before starts at a set second, and then every ten
/// minutes. Each time, it connects to a host in another place far away. A second machine with the
/// same options does the same from its start.
pub struct NetworkSimulation {
    hosts: NetworkHosts,
    newcomer_at: i64,
    random: Run,
    open: Vec<Connection>,
    port: u16,
    tick: i64,
}

impl NetworkSimulation {
    pub fn new(seed: u32) -> Self {
        Self {
            hosts: NetworkHosts::default(),
            newcomer_at: 60,
            random: Run(seed),
            open: Vec::new(),
            port: 49_152,
            tick: 0,
        }
    }

    /// Sets the remote hosts of the machine.
    pub fn hosts(mut self, hosts: NetworkHosts) -> Self {
        self.hosts = hosts;
        self
    }

    /// Sets the second at which the newcomer first starts, counted from the first second of the
    /// machine. The default is 60.
    pub fn newcomer_at(mut self, second: u32) -> Self {
        self.newcomer_at = second.into();
        self
    }

    /// The number of seconds that the machine has run.
    pub fn ticks(&self) -> i64 {
        self.tick
    }

    /// Moves the machine one second forward, and reads its connection table. Each record has the
    /// time `at`.
    pub fn tick(&mut self, at: i64) -> Vec<ConnectionRecord> {
        self.tick += 1;
        self.step();
        self.run();
        let records = self.open.iter().map(|each| ConnectionRecord {
            process: Some(each.process.0.into()),
            pid: Some(each.process.1),
            protocol: match (each.udp, each.remote.0.contains(':')) {
                (true, false) => "udp".into(),
                (true, true) => "udp6".into(),
                (false, false) => "tcp".into(),
                (false, true) => "tcp6".into(),
            },
            local: (each.local.0.into(), each.local.1),
            remote: each.remote.clone(),
            state: each.state.map(Into::into),
            bytes: Some(each.bytes),
            at,
        });
        records.collect()
    }

    fn common(&self, index: usize) -> SharedString {
        let hosts = &self.hosts.common;
        match hosts.is_empty() {
            true => "203.0.113.10".into(),
            false => hosts[index % hosts.len()].clone(),
        }
    }

    /// Opens a connection to a host for `life` seconds.
    fn connect(
        &mut self,
        process: (&'static str, u32),
        remote: (SharedString, u16),
        life: f64,
        rate: Traffic,
    ) -> &mut Connection {
        self.port = match self.port {
            65_000.. => 49_152,
            port => port + 1 + self.random.below(7) as u16,
        };
        let home = if remote.0.contains(':') {
            "fd00:1::20"
        } else {
            "192.168.1.20"
        };
        self.open.push(Connection {
            process,
            udp: false,
            local: (home, self.port),
            remote,
            state: Some("SYN_SENT"),
            phase: Phase::Opening,
            ends: self.tick + whole(life).max(1.0) as i64,
            rate,
            bytes: Traffic::default(),
            bursty: false,
        });
        self.open.last_mut().expect("just opened")
    }

    /// How many connections of a process are not closing.
    fn count(&self, process: (&str, u32), holds: impl Fn(&Connection) -> bool) -> usize {
        let open = |each: &&Connection| each.process == process && !matches!(each.phase, Phase::Closing(_));
        self.open.iter().filter(open).filter(|each| holds(each)).count()
    }

    fn close_all(&mut self, process: (&str, u32)) {
        for each in &mut self.open {
            if each.process == process && !matches!(each.phase, Phase::Closing(_)) {
                each.ends = self.tick;
            }
        }
    }

    /// Keeps each process's long-lived connections and opens its short ones. The draws are taken in
    /// a fixed order, as each moves every one after it.
    fn run(&mut self) {
        let tick = self.tick;
        // many short connections, mostly to the busiest hosts, some over QUIC, and a lookup now and then
        let browsing = self.count(BROWSER, |_| true);
        if browsing < 6 || (browsing < 16 && self.random.next() < 0.55) {
            let hosts = self.hosts.common.len().max(1) as f64;
            let busy = hosts * self.random.next().powf(2.2);
            let host = self.common(busy as usize);
            let quic = self.random.next() < 0.25;
            let life = self.random.between(4.0, 80.0);
            let received = self.random.between(2_000.0, 220_000.0);
            let sent = self.random.between(300.0, 14_000.0);
            let page = self.connect(BROWSER, (host, 443), life, Traffic::new(received, sent));
            page.bursty = true;
            if quic {
                page.datagram();
            }
        }
        if self.random.next() < 0.12 {
            let rate = Traffic::new(300.0, 90.0);
            self.connect(BROWSER, ("192.168.1.1".into(), 53), 2.0, rate).datagram();
        }

        // two long connections, quiet with a message now and then
        if self.count(MAIL, |_| true) < 2 {
            let host = match self.count(MAIL, |each| each.remote.1 == 993) {
                0 => (self.common(3), 993),
                _ => (self.common(17), 587),
            };
            let life = self.random.between(600.0, 2400.0);
            let received = self.random.between(40.0, 2_500.0);
            let sent = self.random.between(20.0, 800.0);
            self.connect(MAIL, host, life, Traffic::new(received, sent)).bursty = true;
        }

        // a few steady connections, and its helper on the loopback
        if self.count(SYNC, |_| true) < 3 {
            let pick = self.random.below(3);
            let host = self.common([5, 22, 40][pick]);
            let life = self.random.between(120.0, 900.0);
            let received = self.random.between(800.0, 40_000.0);
            let sent = self.random.between(800.0, 70_000.0);
            self.connect(SYNC, (host, 443), life, Traffic::new(received, sent))
                .bursty = true;
        }
        let ever = |open: &[Connection], process, holds: fn(&Connection) -> bool| {
            open.iter().any(|each| each.process == process && holds(each))
        };
        if !ever(&self.open, SYNC, |each| each.remote.0 == "127.0.0.1") {
            let rate = Traffic::new(1_200.0, 1_200.0);
            self.connect(SYNC, ("127.0.0.1".into(), 7210), 100_000.0, rate);
        }

        // a session out over SSH, and one coming in from the next machine on the network
        if !ever(&self.open, SHELL, |each| each.remote.1 == 22) {
            let life = self.random.between(900.0, 3000.0);
            let host = (self.common(27), 22);
            self.connect(SHELL, host, life, Traffic::new(600.0, 250.0)).bursty = true;
        }
        if !ever(&self.open, SHELL, |each| each.local.1 == 22) {
            let life = self.random.between(1200.0, 3600.0);
            let host = ("192.168.1.23".into(), 52_144);
            let incoming = self.connect(SHELL, host, life, Traffic::new(180.0, 900.0));
            (incoming.bursty, incoming.local.1) = (true, 22);
        }

        // a burst of downloading every five minutes
        if tick >= 90 && (tick - 90) % 300 < 25 {
            if self.count(UPDATER, |_| true) == 0 {
                let host = self.common([9, 31][(tick / 300) as usize % 2]);
                let received = self.random.between(6.0, 8.5) * 1e6;
                let sent = self.random.between(8_000.0, 30_000.0);
                self.connect(UPDATER, (host, 443), 25.0, Traffic::new(received, sent));
            }
        } else {
            self.close_all(UPDATER);
        }

        // an hour's changes sent every seven minutes
        if tick >= 200 && (tick - 200) % 420 < 60 {
            if self.count(BACKUP, |_| true) == 0 {
                let received = self.random.between(10_000.0, 40_000.0);
                let sent = self.random.between(2.9, 3.8) * 1e6;
                let host = (self.common(12), 443);
                self.connect(BACKUP, host, 60.0, Traffic::new(received, sent));
            }
        } else {
            self.close_all(BACKUP);
        }

        // an export no one has seen the machine run, each run to the next far host
        let since = tick - self.newcomer_at;
        if since >= 0 && since % 600 < 90 {
            if self.count(NETWORK_NEWCOMER, |_| true) == 0 {
                let run = (since / 600) as usize;
                let host = match self.hosts.rare.len() {
                    0 => self.common(run),
                    rare => self.hosts.rare[run % rare].clone(),
                };
                let received = self.random.between(5_000.0, 20_000.0);
                let sent = self.random.between(300_000.0, 650_000.0);
                self.connect(NETWORK_NEWCOMER, (host, 443), 90.0, Traffic::new(received, sent));
            }
        } else {
            self.close_all(NETWORK_NEWCOMER);
        }
    }

    /// Moves each connection on a second: opened, closed, and its bytes counted.
    fn step(&mut self) {
        let Self { open, random, tick, .. } = self;
        open.retain_mut(|each| {
            match each.phase {
                Phase::Closing(..=1) => return false,
                Phase::Closing(left) => each.phase = Phase::Closing(left - 1),
                _ if *tick >= each.ends => {
                    if each.udp {
                        return false;
                    }
                    each.state = Some(if random.next() < 0.8 { "TIME_WAIT" } else { "CLOSE_WAIT" });
                    each.phase = Phase::Closing(2);
                }
                Phase::Opening => {
                    each.phase = Phase::Open;
                    each.state = Some("ESTABLISHED");
                }
                Phase::Open => {
                    let burst = match each.bursty && random.next() < 0.08 {
                        true => random.between(3.0, 8.0),
                        false => 1.0,
                    };
                    let up = if burst > 1.0 { 1.5 } else { 1.0 };
                    each.bytes.received += whole(each.rate.received * random.between(0.45, 1.5) * burst);
                    each.bytes.sent += whole(each.rate.sent * random.between(0.45, 1.5) * up);
                }
            }
            true
        });
    }
}

impl Connection {
    /// A datagram has no state and is open at once.
    fn datagram(&mut self) {
        (self.udp, self.state, self.phase) = (true, None, Phase::Open);
    }
}

/// The connection table of the machine at each of its first `seconds` seconds. The first is at
/// `start`, and each of the others is one second later.
pub fn simulate_network(seed: u32, start: i64, seconds: usize) -> Vec<Vec<ConnectionRecord>> {
    let mut machine = NetworkSimulation::new(seed);
    (0..seconds as i64)
        .map(|second| machine.tick(start + second * 1000))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AddressScope, FlowTracker, address_scope};

    #[test]
    fn the_machine_does_what_sokkel_uis_does_from_the_seed() {
        let start = 1_795_194_000_000;
        let table = simulate_network(3, start, 251).pop().expect("a second");
        assert_eq!(table.len(), 22);
        let sum = |of: fn(Traffic) -> f64| table.iter().filter_map(|each| each.bytes.map(of)).sum::<f64>();
        assert_eq!(
            (sum(|bytes| bytes.received), sum(|bytes| bytes.sent)),
            (79_789_702.0, 193_408_441.0)
        );
        let last = table.last().expect("a connection");
        assert_eq!((last.process.as_deref(), last.local.1), (Some("browser"), 49_710));
        assert_eq!(
            (last.remote.0.as_ref(), last.bytes),
            ("203.0.113.62", Some(Traffic::new(162_899.0, 535.0)))
        );
        assert_eq!(last.at, start + 250_000);
    }

    #[test]
    fn every_remote_host_is_a_documentation_address_with_a_place() {
        let NetworkHosts { common, rare } = NetworkHosts::default();
        for host in common.iter().chain(&rare) {
            assert!(network_place(host).is_some(), "{host}");
        }
        assert_eq!(network_place("8.8.8.8"), None);
        let mut flows = FlowTracker::new().locate(|address| Some(network_place(address)?.location));
        let mut machine = NetworkSimulation::new(1).newcomer_at(3);
        for second in 0..5 {
            flows.add(machine.tick(second * 1000));
        }
        let remotes = flows.by_remote(None);
        let public = remotes.iter().filter(|flow| flow.scope == AddressScope::Public);
        assert!(public.clone().count() > 0 && public.clone().all(|flow| flow.location.is_some()));
        assert_eq!(address_scope("192.168.1.20"), AddressScope::Private);
        assert!(
            flows
                .by_process(None)
                .iter()
                .any(|group| group.key == NETWORK_NEWCOMER.0)
        );
    }
}
