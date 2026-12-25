//! The simulated server's data values, after the web's `data/values.ts`: each site's monthly
//! report, made from its code and the month so it is the same on every load, with a few months
//! unreported and a few values that break a validation rule, as real reports have. Values above a
//! site are the sums of the sites under it.

use std::f64::consts::PI;
use std::sync::LazyLock;

use super::metadata::{OrgUnit, data_elements, hashed, org_units, periods, sites_under};
use crate::js::round;

/// What a site reported in a month: each data element's values, in the order of its combos.
type Report = Vec<Vec<f64>>;

/// Each unit's sites, and each of those its months' reports.
static REPORTS: LazyLock<Vec<Vec<Site>>> = LazyLock::new(|| {
    let reports = |unit: &OrgUnit| sites_under(&unit.id).into_iter().map(site).collect();
    org_units().iter().map(reports).collect()
});

/// A site's reports by month, none for one it did not send.
type Site = Vec<Option<Report>>;

fn site(site: &OrgUnit) -> Site {
    let size = 0.6 + hashed(&site.code) * 1.2;
    let mut on_hand = round(60.0 * size);
    let month = |(index, period): (usize, &String)| {
        let noise = |what: &str| hashed(&format!("{what}:{}:{period}", site.code));
        let season = 1.0 + 0.25 * ((2.0 * PI * index as f64) / 12.0).sin();
        let young = round(40.0 * size * season * (0.85 + 0.3 * noise("young")));
        let old = round(110.0 * size * season * (0.85 + 0.3 * noise("old")));
        let due = round(18.0 * size * (0.8 + 0.4 * noise("due")));
        let mut vaccinated = round(due * (0.74 + 0.24 * noise("vaccinated")));
        if noise("vaccinated-plant") < 0.03 {
            vaccinated = due + 1.0 + (noise("extra") * 3.0).floor();
        }
        let taken = 3.0 + (noise("taken") * 3.0).floor();
        let mut failed = round(taken * noise("failed") * 0.4);
        if noise("failed-plant") < 0.025 {
            failed = taken + 1.0;
        }
        let received = if noise("delivered") < 0.15 {
            0.0
        } else {
            round(40.0 * size * (0.7 + 0.6 * noise("received")))
        };
        let mut used = (on_hand + received).min(round(35.0 * size * (0.7 + 0.6 * noise("used"))));
        if noise("used-plant") < 0.03 {
            used = on_hand + received + 5.0;
        }
        on_hand = (on_hand + received - used).max(0.0);
        let sent = noise("reported") > 0.07 && !(site.code.ends_with("VOSSESTRAND") && (4..=6).contains(&index));
        let referrals = round((young + old) * (0.02 + 0.03 * noise("referrals")));
        let plain = [referrals, vaccinated, due, taken, failed, received, used, on_hand];
        // in the order of `data_elements`
        sent.then(|| {
            [vec![young, old]]
                .into_iter()
                .chain(plain.map(|one| vec![one]))
                .collect()
        })
    };
    periods().iter().enumerate().map(month).collect()
}

/// A unit's sites' reports for a month, none for a unit or a month the server does not hold.
fn reports_of(unit: &str, period: &str) -> Option<impl Iterator<Item = Option<&'static Report>>> {
    let unit = org_units().iter().position(|one| one.id == unit)?;
    let period = periods().iter().position(|one| one == period)?;
    Some(REPORTS[unit].iter().map(move |site| site[period].as_ref()))
}

/// A data element's value for a unit and a month: one category option combo's, or every combo's
/// summed when `combo` is none, over the sites at or under the unit. None when no site reported it.
pub fn data_value(element: &str, combo: Option<&str>, unit: &str, period: &str) -> Option<f64> {
    let at = data_elements().iter().position(|one| one.id == element)?;
    let combos = &data_elements()[at].category_combo.combos;
    let wanted = match combo {
        Some(combo) => Some(combos.iter().position(|one| one.id == combo)?),
        None => None,
    };
    let sum = |report: &Report| match wanted {
        Some(combo) => report[at][combo],
        None => report[at].iter().sum(),
    };
    reports_of(unit, period)?
        .flatten()
        .map(sum)
        .reduce(|all, one| all + one)
}

/// How many of the sites at or under a unit sent the month's report, of how many should have.
pub fn reports(unit: &str, period: &str) -> (usize, usize) {
    let Some(reports) = reports_of(unit, period) else {
        return (0, 0);
    };
    let (sent, all) = reports.fold((0, 0), |(sent, all), one| (sent + usize::from(one.is_some()), all + 1));
    (sent, all)
}
