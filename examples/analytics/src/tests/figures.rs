//! The world and its figures are the web's to the last digit: each value here is what bun reads
//! from the web's own `seed.ts`, `world.ts` and `metrics.ts` at 2026-11-18 09:00 UTC.

use crate::csv::{ReportContext, file_name, report_csv};
use crate::days::day_from;
use crate::metrics::{EVERYONE, Figures, SIGNUP_FUNNEL, Segment};
use crate::model::{Currency, InvoiceStatus, PanelId, Plan, Region, Step};
use crate::progress::progress;
use crate::view::{Range, previous_of, span_of};
use crate::world::{Base, Kept, build};
use sokkel_gpui::Zone;

const NOW: i64 = 1_794_992_400_000;

#[test]
fn the_world_is_the_webs() {
    let world = build(&Base::new(NOW, Zone::utc()), &Kept::default(), NOW);
    assert_eq!(world.teams.len(), 13_665);
    assert_eq!(world.invoices.len(), 21_363);
    assert_eq!(world.latest[0].team, "t20775-2");
    assert_eq!(world.latest[79].team, "t20773-0");
    let first = &world.teams[0];
    assert_eq!(
        (
            first.id.as_str(),
            first.name.as_str(),
            first.country.as_str(),
            first.created,
            first.dormant
        ),
        (
            "t20046-0",
            "Onyx Florists",
            "United States",
            1_732_024_115_247,
            Some(20_059)
        )
    );
    let last = world.invoices.last().unwrap();
    assert_eq!(
        (
            last.id.as_str(),
            world.teams[last.team].name.as_str(),
            last.amount,
            last.at,
            last.status
        ),
        (
            "INV-261118-003",
            "Sorrelgate Ventures",
            192,
            1_794_991_090_332,
            InvoiceStatus::Paid
        )
    );
}

#[test]
fn the_figures_are_the_webs() {
    let world = build(&Base::new(NOW, Zone::utc()), &Kept::default(), NOW);
    let figures = Figures::new(&world);
    let span = span_of(Range::Preset("30d"), NOW, &Zone::utc());
    let k = figures.kpis(EVERYONE, &span);
    assert_eq!(
        (k.revenue, k.mrr, k.active, k.paying, k.signups),
        (554_767, 577_236, 6061, 1656, 809)
    );
    assert_eq!(k.conversion, 11.866501854140916);
    assert_eq!(k.churn, 2.0100502512562812);
    assert_eq!(k.trend.revenue[..5], [13607.0, 19937.0, 21678.0, 16942.0, 12127.0]);
    let funnel = figures.funnel(EVERYONE, span.from, span.to, &SIGNUP_FUNNEL, 60);
    let counts: Vec<i64> = funnel.iter().map(|s| s.count).collect();
    assert_eq!(counts, [2663, 809, 589, 301, 14]);
    assert_eq!(funnel[2].of_previous, 72.80593325092707);
}

#[test]
fn every_figure_is_the_webs() {
    use crate::view::Step as Cut;
    let world = build(&Base::new(NOW, Zone::utc()), &Kept::default(), NOW);
    let figures = Figures::new(&world);
    let segment = Segment {
        plan: Some(Plan::Business),
        region: Some(Region::Europe),
    };
    for (id, buckets, cut, figures_of, churn_sum) in [
        ("today", 24, Cut::Hour, (0, 147_150, 178, 178, 2, 0.0, 0.0), 0.0),
        (
            "12m",
            53,
            Cut::Week,
            (
                1_259_417,
                147_150,
                178,
                178,
                2681,
                3.4315553897799327,
                26.31578947368421,
            ),
            14.884504227873343,
        ),
        (
            "ytd",
            46,
            Cut::Week,
            (
                1_170_943,
                147_150,
                178,
                178,
                2431,
                3.455368161250514,
                20.689655172413794,
            ),
            12.478399979237947,
        ),
    ] {
        let span = span_of(Range::Preset(id), NOW, &Zone::utc());
        assert_eq!((span.buckets.len(), span.step), (buckets, cut), "{id}");
        let k = figures.kpis(segment, &span);
        assert_eq!(
            (k.revenue, k.mrr, k.active, k.paying, k.signups, k.conversion, k.churn),
            figures_of,
            "{id}"
        );
        assert_eq!(k.trend.churn.iter().fold(0.0, |a, b| a + b), churn_sum, "{id}");
    }
    let span = span_of(Range::Preset("90d"), NOW, &Zone::utc());
    let previous = previous_of(&span, &Zone::utc());
    let f = figures.flows(EVERYONE, span.from, span.to);
    assert_eq!(
        (
            f.signups,
            f.converted,
            f.churned,
            f.new_mrr,
            f.expansion,
            f.contraction,
            f.churn_mrr
        ),
        (2340, 308, 88, 77_718, 45_066, 9516, 19_980)
    );
    let top: Vec<(&str, i64, i64)> = figures
        .top_customers(EVERYONE, &span, 8)
        .iter()
        .map(|t| (world.teams[t.team].name.as_str(), t.mrr, t.before))
        .collect();
    assert_eq!(top[0], ("Onyxgate Robotics", 2790, 2790));
    assert_eq!(top[6], ("Tansybrook Marine", 2430, 2130));
    assert_eq!(top[7], ("Granitemere Aviation", 2400, 2400));
    let countries = figures.countries(EVERYONE, &span, &previous);
    assert_eq!(
        (countries[1].country.name, countries[1].revenue, countries[1].before),
        ("Germany", 118_528, 105_501)
    );
    let cohorts = figures.cohorts(EVERYONE, span.last);
    assert_eq!(cohorts.cells.len(), 78);
    assert_eq!(
        (cohorts.cells[1].cohort.as_str(), cohorts.cells[1].retained),
        ("Dec 2025", 98.9)
    );
    assert_eq!(cohorts.cells[2].retained, 95.4);
    assert_eq!(cohorts.cells[77].cohort, "Nov 2026");
    let (team, business) = figures.revenue_by_plan(EVERYONE, &span);
    assert_eq!(team[team.len() - 3..], [Some(4875), Some(6368), Some(624)]);
    assert_eq!(business[business.len() - 3..], [Some(14_238), Some(17_785), Some(0)]);
    assert_eq!(world.teams[13_000].name, "Basaltstone Audio");
    assert_eq!(figures.refunds(EVERYONE, span.from, span.to), (44, 18_042));
    let steps = [Step::SignedUp, Step::Upgraded, Step::Seats, Step::Business];
    let team_plan = Segment {
        plan: Some(Plan::Team),
        region: None,
    };
    let counts: Vec<i64> = figures
        .funnel(team_plan, span.from, span.to, &steps, 365)
        .iter()
        .map(|s| s.count)
        .collect();
    assert_eq!(counts, [2340, 172, 15, 0]);
    assert_eq!(span_of(Range::Preset("ytd"), NOW, &Zone::utc()).first, 20_454);
    assert_eq!(span_of(Range::Preset("mtd"), NOW, &Zone::utc()).first, 20_758);
}

/// Every panel's lines in five views, then a funnel's steps and a file's name: `reports.csv` is
/// what the web's own `report.ts` writes for the same.
#[test]
fn a_report_says_what_the_webs_says() {
    let world = build(&Base::new(NOW, Zone::utc()), &Kept::default(), NOW);
    let (zone, figures) = (&world.zone, Figures::new(&world));
    let of = |plan, region| Segment { plan, region };
    let days = Range::Days {
        from: day_from(2026, 8, 3),
        to: day_from(2026, 9, 20),
    };
    let views = [
        (Range::Preset("30d"), EVERYONE, Currency::Usd),
        (Range::Preset("today"), of(None, Some(Region::Europe)), Currency::Eur),
        (Range::Preset("ytd"), of(Some(Plan::Team), None), Currency::Nok),
        (
            Range::Preset("12m"),
            of(Some(Plan::Business), Some(Region::AsiaPacific)),
            Currency::Usd,
        ),
        (days, of(Some(Plan::Free), None), Currency::Usd),
    ];
    let mut said = Vec::new();
    for (range, segment, currency) in views {
        let span = span_of(range, NOW, zone);
        let context = ReportContext {
            figures: &figures,
            segment,
            span: &span,
            previous: &previous_of(&span, zone),
            compare: true,
            range,
            currency,
        };
        said.push(report_csv("Check", &PanelId::ALL, &context));
        let (count, amount) = figures.refunds(segment, span.from, span.to);
        said.push(format!("refunds {count} {amount}"));
    }
    let span = span_of(Range::Preset("90d"), NOW, zone);
    let steps = [Step::SignedUp, Step::Upgraded, Step::Seats, Step::Business];
    for stage in figures.funnel(EVERYONE, span.from, span.to, &steps, 365) {
        let (name, count) = (stage.name, stage.count);
        said.push(format!(
            "stage {name} {count} {:.3} {:.3}",
            stage.of_previous, stage.of_first
        ));
    }
    said.push(file_name("Weekly growth!", NOW, zone));
    let said = said.join("\n");
    let web = include_str!("reports.csv");
    for (line, (ours, webs)) in said.lines().zip(web.lines()).enumerate() {
        assert_eq!(ours, webs, "line {}", line + 1);
    }
    assert_eq!(said.lines().count(), web.lines().count());
}

#[test]
fn a_goal_stands_where_the_webs_does() {
    let world = build(&Base::new(NOW, Zone::utc()), &Kept::default(), NOW);
    let webs = [
        ("Business teams in Europe", 165.0, 178.0, "0.2889 187.39", false, 104),
        ("MRR this quarter", 532_974.0, 577_236.0, "0.5396 625060.89", true, 84),
        ("Sign-ups this month", 0.0, 463.0, "0.6614 799.42", true, 30),
    ];
    let goals = crate::collections::goals(NOW, &world.zone);
    for (name, began, current, heading, on_track, days) in webs {
        let at = progress(&world, goals.iter().find(|goal| goal.name == name).unwrap());
        assert_eq!((at.began, at.current), (began, current), "{name}");
        assert_eq!(format!("{:.4} {:.2}", at.share, at.projected), heading, "{name}");
        assert_eq!((at.on_track, at.labels.len()), (on_track, days), "{name}");
    }
}
