//! Each service's last days: the uptime the incidents give each day, weighed by their severity.

use sokkel_gpui::{UptimeDay, Zone, dates::at_clock};

use crate::data::{DAY, Incident, Maintenance, Severity};

/// How much of an incident's time counts as down.
fn weight(severity: Severity) -> f64 {
    match severity {
        Severity::Minor => 0.3,
        Severity::Major => 0.7,
        Severity::Critical => 1.0,
    }
}

/// A number from 0 to 1 that is always the same for the same text (FNV-1a).
fn hashed(text: &str) -> f64 {
    let mut hash: u32 = 2_166_136_261;
    for unit in text.encode_utf16() {
        hash = (hash ^ u32::from(unit)).wrapping_mul(16_777_619);
    }
    f64::from(hash) / f64::from(u32::MAX)
}

/// How many milliseconds two spans share.
fn overlap(from: i64, to: i64, start: i64, end: i64) -> i64 {
    (to.min(end) - from.max(start)).max(0)
}

/// A service's last `count` days, oldest first, today last: each day's uptime from the incidents
/// that touched it, a stray minute lost here and there, and the day drawn in the state of the worst
/// incident it had, or as maintenance when a window ran that day.
pub fn uptime_days(
    service: &str,
    incidents: &[Incident],
    windows: &[Maintenance],
    now: i64,
    count: usize,
    zone: &Zone,
) -> Vec<UptimeDay> {
    let touching: Vec<&Incident> = incidents
        .iter()
        .filter(|incident| incident.services.iter().any(|id| id == service))
        .collect();
    let planned: Vec<&Maintenance> = windows
        .iter()
        .filter(|window| window.service == service && !window.cancelled && window.starts <= now)
        .collect();
    let today = zone.day_at(now);
    (0..count)
        .map(|index| {
            let day = today.plus(index as i32 + 1 - count as i32);
            let from = at_clock(day, 0, zone);
            let to = (from + DAY).min(now);
            let mut lost = 0.0;
            let mut worst: Option<Severity> = None;
            let mut notes = Vec::new();
            for incident in &touching {
                let shared = overlap(incident.opened, incident.resolved.unwrap_or(now), from, to);
                if shared <= 0 {
                    continue;
                }
                lost += shared as f64 * weight(incident.severity);
                notes.push(incident.title.as_str());
                worst = worst.max(Some(incident.severity));
            }
            let blip = if hashed(&format!("{service}:{day}")) < 0.05 {
                0.0003
            } else {
                0.0
            };
            let uptime = (1.0 - lost / (to - from).max(1) as f64 - blip).max(0.0);
            let told = UptimeDay::new(day, Some(uptime));
            if let Some(worst) = worst {
                let status = if worst == Severity::Minor { "degraded" } else { "outage" };
                return told.status(status).note(notes.join("; "));
            }
            match planned
                .iter()
                .find(|window| overlap(window.starts, window.ends, from, to) > 0)
            {
                Some(window) => told.status("maintenance").note(window.title.clone()),
                None => told,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::{Day, format_uptime, overall_uptime};

    use super::*;
    use crate::data::{SERVICES, seed_incidents, seed_maintenance};

    /// 2026-11-18 09:00 UTC.
    const NOW: i64 = 1_794_992_400_000;

    fn days(service: &str) -> Vec<UptimeDay> {
        let zone = Zone::utc();
        let windows = seed_maintenance(zone.day_at(NOW), &zone);
        uptime_days(service, &seed_incidents(NOW), &windows, NOW, 90, &zone)
    }

    #[test]
    fn the_ninety_days_are_the_webs() {
        let told = |service: &str| format_uptime(overall_uptime(&days(service)).unwrap());
        let services = [
            "web",
            "api",
            "worker",
            "scheduler",
            "mail",
            "queue",
            "storage",
            "search",
        ];
        let uptimes = [
            "99.96%", "99.92%", "99.81%", "99.89%", "99.91%", "99.96%", "99.92%", "99.90%",
        ];
        assert_eq!(services.map(told), uptimes);
        assert_eq!(SERVICES.each_ref().map(|service| service.id), services);
    }

    #[test]
    fn a_day_takes_the_state_of_what_happened_on_it() {
        let state = |service: &str, day: &str| {
            let day = Day::parse(day).unwrap();
            let days = days(service);
            days.into_iter().find(|one| one.day == day).unwrap().status
        };
        assert_eq!(state("worker", "2026-11-18").as_deref(), Some("degraded"));
        assert_eq!(state("worker", "2026-11-01").as_deref(), Some("outage"));
        assert_eq!(state("worker", "2026-11-02"), None);
    }
}
