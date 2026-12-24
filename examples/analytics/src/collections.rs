//! What the fake server starts from, as the web's `collections.ts`: the views, funnels, reports and
//! goals people had saved.

use sokkel_gpui::{Filter, FilterOperator, Sort, TableLayout, Zone};

use crate::days::{DAY, civil, day_from, day_of};
use crate::model::{
    BoardId, BoardLayout, Funnel, Goal, InvoiceView, ListSetup, Metric, PanelId, Person, Plan, Region, Report, Step,
};

pub fn layouts() -> Vec<BoardLayout> {
    let layouts = [BoardId::Overview, BoardId::Revenue].map(|board| BoardLayout {
        id: board.id().to_owned(),
        panels: board.layout(),
    });
    layouts.into()
}

pub fn invoice_views() -> Vec<InvoiceView> {
    let view = |id: &str, name: &str, filters: Vec<Filter>, layout: TableLayout| InvoiceView {
        id: id.to_owned(),
        name: name.to_owned(),
        state: ListSetup { filters, layout },
        locked: id == "all",
    };
    let one_of = |field: &'static str, value: &'static str| Filter::new(field, FilterOperator::OneOf, [value]);
    let sorted = |column: &'static str| TableLayout {
        sort: Some(Sort::down(column)),
        ..TableLayout::default()
    };
    let without_kind = TableLayout {
        hidden: vec!["kind".into()],
        ..TableLayout::default()
    };
    vec![
        view("all", "All invoices", Vec::new(), TableLayout::default()),
        view(
            "failed",
            "Failed payments",
            vec![one_of("status", "failed")],
            sorted("date"),
        ),
        view("refunds", "Refunds", vec![one_of("status", "refunded")], without_kind),
        view(
            "large-business",
            "Large Business invoices",
            vec![
                one_of("plan", "business"),
                Filter::new("amount", FilterOperator::AtLeast, ["1500"]),
            ],
            sorted("amount"),
        ),
    ]
}

pub fn funnels(now: i64) -> Vec<Funnel> {
    use Step::*;
    let funnel = |id: &str, name: &str, steps: &[Step], window, by, days| Funnel {
        id: id.to_owned(),
        name: name.to_owned(),
        steps: steps.to_vec(),
        window,
        by,
        updated: now - days * DAY,
    };
    vec![
        funnel(
            "signup-to-paid",
            "Sign-up to paid",
            &[Visited, SignedUp, Project, Invited, Upgraded],
            60,
            Person::Grace,
            6,
        ),
        funnel(
            "team-to-business",
            "Team to Business",
            &[SignedUp, Upgraded, Seats, Business],
            365,
            Person::Ada,
            20,
        ),
        funnel(
            "activation",
            "Activation",
            &[SignedUp, Project, Invited],
            14,
            Person::Linus,
            2,
        ),
    ]
}

pub fn reports(now: i64) -> Vec<Report> {
    use PanelId::*;
    let report = |id: &str, name: &str, panels: &[PanelId], by, days| Report {
        id: id.to_owned(),
        name: name.to_owned(),
        panels: panels.to_vec(),
        by,
        updated: now - days * DAY,
    };
    vec![
        report(
            "monthly-board",
            "Monthly board report",
            &[Kpis, Revenue, Movements, Cohorts, Countries],
            Person::Margaret,
            3,
        ),
        report(
            "weekly-growth",
            "Weekly growth",
            &[Kpis, Funnel, Regions, Customers],
            Person::Grace,
            9,
        ),
    ]
}

pub fn goals(now: i64, zone: &Zone) -> Vec<Goal> {
    let today = day_of(now, zone);
    let (year, month, _) = civil(today);
    let quarter_end = day_from(year, (month - 1) / 3 * 3 + 4, 0);
    vec![
        Goal {
            id: "mrr-quarter".into(),
            name: "MRR this quarter".into(),
            metric: Metric::Mrr,
            target: 615_000.0,
            start: today - 40,
            due: quarter_end,
            plan: None,
            region: None,
            by: Person::Margaret,
        },
        Goal {
            id: "business-europe".into(),
            name: "Business teams in Europe".into(),
            metric: Metric::Paying,
            target: 210.0,
            start: today - 60,
            due: quarter_end,
            plan: Some(Plan::Business),
            region: Some(Region::Europe),
            by: Person::Ada,
        },
        Goal {
            id: "signups-month".into(),
            name: "Sign-ups this month".into(),
            metric: Metric::Signups,
            target: 700.0,
            start: day_from(year, month, 1),
            due: day_from(year, month + 1, 0),
            plan: None,
            region: None,
            by: Person::Grace,
        },
    ]
}
