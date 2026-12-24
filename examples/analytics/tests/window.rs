//! What a person does with the company's figures, pressed and typed in a window.

use std::time::Duration;

use analytics::Analytics;
use analytics::model::{ChangeKind, InvoiceStatus, Pace, PanelId, Plan, Step};
use gpui::Entity;
use sokkel_gpui_testkit::run;
use tidevann_shared::shots::{NOW, Stage, put, stage};

/// A paying team of the history.
const TEAM: &str = "t20606-12";

struct Home {
    stage: Stage,
    app: Entity<Analytics>,
}

impl Home {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Analytics>((1440.0, 1500.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Analytics) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn path(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn press_all(&mut self, names: &[&str]) {
        for name in names {
            self.stage.click(name);
        }
    }

    /// Presses the dialog's button, where the page under it has one of the same name.
    fn press_over(&mut self, name: &str) {
        let at = self.stage.names().into_iter().rfind(|(one, _)| one == name);
        self.stage.press_at(at.expect("the button").1.center(), 1);
    }
}

fn a_dashboard_is_arranged_and_put_back() {
    let mut home = Home::at("");
    let held = |app: &Analytics| app.layouts.get("overview").map_or(0, |layout| layout.panels.len());
    let was = home.read(held);
    home.press_all(&["Edit", "Remove MRR", "Done"]);
    assert_eq!(home.read(held), was - 1);
    home.press_all(&["Edit", "Reset", "Done"]);
    assert_eq!(home.read(held), was);
}

fn a_segment_and_a_range_hold_on_every_page() {
    let mut home = Home::at("");
    let everyone = home.read(|app| app.world().map(|world| world.teams.len()));
    assert_eq!(everyone, Some(13_665));
    put(&mut home.stage, &home.app, |app| {
        app.segment.plan = Some(Plan::Business)
    });
    home.press_all(&["Customers"]);
    let plans = home.stage.update(|_, cx| {
        let teams = home.app.update(cx, |app, _| app.reads().map(|reads| reads.customers()));
        teams.map(|teams| teams.iter().all(|team| team.now.plan == Plan::Business) && !teams.is_empty())
    });
    assert_eq!(plans, Some(true));
}

fn an_invoice_is_paid_back_and_a_view_is_kept() {
    let mut home = Home::at("revenue/invoices");
    home.press_all(&["All invoices", "Failed payments"]);
    assert_eq!(home.read(|app| app.invoices.view.clone()), "failed");
    home.press_all(&["Failed payments", "All invoices"]);
    // the first is the head over the rows' menus
    let menus: Vec<_> = home
        .stage
        .names()
        .into_iter()
        .filter(|(name, _)| name == "Actions")
        .collect();
    home.stage.press_at(menus[1].1.center(), 1);
    home.press_all(&["Refund", "Refund"]);
    let status = home.read(|app| app.changes.invoice_changes.last().map(|one| one.status));
    assert_eq!(status, Some(InvoiceStatus::Refunded));
}

fn a_team_moves_to_a_plan_and_leaves() {
    let mut home = Home::at(&format!("customers/{TEAM}"));
    let now = |app: &Analytics| {
        let reads = app.world().cloned().expect("the world");
        let team = reads.team(TEAM).expect("the team");
        analytics::world::standing(team, NOW, &reads.zone)
    };
    let was = home.read(now);
    home.press_all(&["Change plan", "Increase"]);
    home.press_over("Change plan");
    assert_eq!(home.read(now).seats, was.seats + 1);
    home.press_all(&["Cancel plan"]);
    home.press_over("Cancel plan");
    assert_eq!(home.read(now).mrr, 0);
    let last = home.read(|app| app.changes.changes.last().map(|change| (change.kind, change.live)));
    assert_eq!(last, Some((ChangeKind::Churn, false)));
}

fn a_funnel_is_built_and_deleted() {
    let mut home = Home::at("funnels/new");
    home.press_all(&["Name"]);
    home.stage.type_text("Seats in a month");
    home.press_all(&["Add step", "Bought more seats", "Save"]);
    let made = home.read(|app| app.funnels.rows()[0].clone());
    assert_eq!(made.name, "Seats in a month");
    assert_eq!(made.steps, [Step::SignedUp, Step::Project, Step::Seats]);
    assert_eq!(home.path(), format!("funnels/{}", made.id));
    let left = home.read(|app| app.funnels.rows().len()) - 1;
    home.press_all(&["Delete funnel", "Delete"]);
    assert_eq!(home.read(|app| app.funnels.rows().len()), left);
    assert_eq!(home.path(), "funnels");
}

fn a_changed_report_asks_before_it_is_left() {
    let mut home = Home::at("reports/monthly-board");
    let name = PanelId::Kpis.name();
    home.press_all(&["Goals"]);
    assert_eq!(home.path(), "goals", "nothing had changed");
    home.press_all(&["Reports", &format!("Take {name} out"), "Goals"]);
    assert_eq!(home.path(), "reports");
    home.press_all(&["Stay", "Goals", "Leave"]);
    assert_eq!(home.path(), "goals");
    let kept = home.read(|app| {
        app.reports
            .get("monthly-board")
            .map(|report| report.panels.contains(&PanelId::Kpis))
    });
    assert_eq!(kept, Some(true));
}

fn a_report_is_made_and_saved() {
    let mut home = Home::at("reports/new");
    home.press_all(&["Name"]);
    home.stage.type_text("Leavers");
    home.press_all(&["Save"]);
    let made = home.read(|app| app.reports.rows()[0].clone());
    assert_eq!((made.name.as_str(), made.panels.len()), ("Leavers", 2));
    assert_eq!(home.path(), format!("reports/{}", made.id));
    home.press_all(&["Goals"]);
    assert_eq!(home.path(), "goals", "nothing is left to save");
}

fn a_goal_is_refused_then_set() {
    let mut home = Home::at("goals");
    let count = home.read(|app| app.goals.rows().len());
    home.press_all(&["New", "Set goal"]);
    assert!(home.read(|app| app.asked.is_some()));
    assert!(home.stage.has("A goal needs a name."));
    home.press_all(&["Name"]);
    home.stage.type_text("MRR by spring");
    home.press_all(&["Target"]);
    home.stage.type_text("700000");
    home.press_all(&["Set goal"]);
    let goal = home.read(|app| app.goals.rows()[0].clone());
    assert_eq!((goal.name.as_str(), goal.target), ("MRR by spring", 700_000.0));
    assert_eq!(home.read(|app| app.goals.rows().len()), count + 1);
}

fn the_stream_goes_on_and_pauses() {
    let mut home = Home::at("");
    let sent = |app: &Analytics| app.changes.changes.len();
    // a window in a test is never seen, so its events are sent by hand
    let send = |home: &mut Home| {
        let app = home.app.clone();
        home.stage
            .update(|window, cx| app.update(cx, |app, cx| app.send(window, cx)));
        home.stage.advance(Duration::from_secs(1));
    };
    (0..8).for_each(|_| send(&mut home));
    let after = home.read(sent);
    assert!(after >= 2, "{after} changes from eight events");
    assert_eq!(home.read(|app| app.world().map(|world| world.live_count)), Some(after));
    home.press_all(&["Pause the live stream"]);
    assert_eq!(home.read(|app| app.prefs.pace), Pace::Off);
    let after = home.read(sent);
    send(&mut home);
    assert_eq!(home.read(sent), after);
}

fn main() {
    run(&[
        (
            "a_dashboard_is_arranged_and_put_back",
            a_dashboard_is_arranged_and_put_back,
        ),
        (
            "a_segment_and_a_range_hold_on_every_page",
            a_segment_and_a_range_hold_on_every_page,
        ),
        (
            "an_invoice_is_paid_back_and_a_view_is_kept",
            an_invoice_is_paid_back_and_a_view_is_kept,
        ),
        ("a_team_moves_to_a_plan_and_leaves", a_team_moves_to_a_plan_and_leaves),
        ("a_funnel_is_built_and_deleted", a_funnel_is_built_and_deleted),
        (
            "a_changed_report_asks_before_it_is_left",
            a_changed_report_asks_before_it_is_left,
        ),
        ("a_report_is_made_and_saved", a_report_is_made_and_saved),
        ("a_goal_is_refused_then_set", a_goal_is_refused_then_set),
        ("the_stream_goes_on_and_pauses", the_stream_goes_on_and_pauses),
    ]);
}
