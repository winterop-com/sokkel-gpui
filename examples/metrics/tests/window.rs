//! What a person does with the dashboards, their panels and the rules, pressed and typed in a window.

use std::time::Duration;

use gpui::{Entity, Pixels, Point};
use metrics::model::{Panel, PanelKind, ReadsIn};
use metrics::source::{Aggregation, MetricId};
use metrics::{Kept, Metrics};
use sokkel_gpui::Moved;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

struct Home {
    stage: Stage,
    app: Entity<Metrics>,
}

impl Home {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Metrics>((1440.0, 1800.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Metrics) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn put(&mut self, change: impl FnOnce(&mut Metrics)) {
        put(&mut self.stage, &self.app, change);
    }

    fn go(&mut self, path: &str) {
        self.put(|app| app.go(path));
    }

    fn path(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn press_all(&mut self, names: &[&str]) {
        for name in names {
            self.stage.click(name);
        }
    }

    fn boards(&mut self) -> Vec<String> {
        self.read(|app| app.boards.iter().map(|board| board.title.clone()).collect())
    }

    /// The panels the dashboard shown keeps.
    fn panels(&mut self) -> Vec<Panel> {
        self.read(|app| app.board().map(|board| board.panels.clone()).unwrap_or_default())
    }

    fn menus(&mut self) -> Vec<Point<Pixels>> {
        let names = self.stage.names().into_iter();
        let menus = names.filter(|(name, _)| name == "Panel actions");
        menus.map(|(_, at)| at.center()).collect()
    }

    /// Presses what the menu of the panel at that place on the dashboard offers.
    fn pick(&mut self, place: usize, act: &str) {
        let menu = self.menus()[place];
        self.stage.press_at(menu, 1);
        self.stage.click(act);
    }

    /// Lets `seconds` pass for the source, as the window's clock does.
    fn scrape(&mut self, seconds: i64) {
        let app = self.app.clone();
        for _ in 0..seconds {
            self.stage.update(|window, cx| {
                let now = sokkel_gpui::now(cx) + 1000;
                sokkel_gpui::set_now(Some(now), cx);
                app.update(cx, |app, cx| app.tick(window, cx));
            });
        }
        self.stage.settle();
    }
}

fn a_panel_made_and_saved_to_its_dashboard() {
    let mut home = Home::at("d/workers");
    home.press_all(&["Add panel", "Gauge", "Metric"]);
    home.stage.keys("down enter");
    home.stage.click("Add to dashboard");
    assert_eq!(home.path(), "d/workers");
    let panels = home.panels();
    let made = panels.last().expect("a panel");
    assert_eq!((panels.len(), made.kind), (10, PanelKind::Gauge));
    assert_eq!((made.metric, made.aggregation), (MetricId::Errors, Aggregation::Avg));
    assert!(home.read(|app| app.focus.is_some()), "it is scrolled to");
}

fn leaving_a_changed_panel_asks_first() {
    let mut home = Home::at("d/jobs/edit/jobs-1");
    home.stage.click("Discard");
    assert_eq!(home.path(), "d/jobs", "nothing has changed yet");
    home.go("d/jobs/edit/jobs-1");
    home.stage.click("Gauge");
    home.stage.click("Settings");
    assert!(home.read(|app| app.frame.settings.is_some()), "settings stand over it");
    home.stage.keys("escape");
    home.stage.click("Discard");
    home.stage.click("Stay");
    assert_eq!(home.path(), "d/jobs/edit/jobs-1");
    home.stage.click("Discard");
    home.stage.click("Leave");
    assert_eq!(home.path(), "d/jobs");
    assert_eq!(home.panels()[0].kind, PanelKind::Stat);
}

fn the_window_asks_before_a_changed_panel_is_lost() {
    let mut home = Home::at("d/jobs/edit/jobs-1");
    home.stage.click("Gauge");
    home.stage.update(|_, cx| sokkel_gpui::desktop::start("Metrics", cx));
    home.stage
        .keys(if cfg!(target_os = "macos") { "cmd-w" } else { "ctrl-w" });
    home.stage.click("Stay");
    assert_eq!(home.path(), "d/jobs/edit/jobs-1");
}

fn a_metric_keeps_what_it_can_be_read_by() {
    let mut home = Home::at("d/jobs/edit/jobs-5");
    home.stage.click("Metric");
    home.stage.keys("home enter");
    home.stage.click("Save");
    let panel = &home.panels()[4];
    assert_eq!(
        (panel.metric, panel.group_by),
        (MetricId::Requests, None),
        "no jobs there"
    );
}

fn a_panel_copied_and_deleted_from_its_menu() {
    let mut home = Home::at("d/jobs");
    home.pick(1, "Duplicate");
    let titles = |home: &mut Home| home.panels().into_iter().map(|one| one.title).collect::<Vec<_>>();
    assert_eq!(titles(&mut home)[1..3], ["Mean run", "Mean run copy"]);
    home.pick(2, "Delete");
    assert_eq!(home.panels().len(), 9, "it asks first");
    home.stage.click("Delete");
    assert_eq!(titles(&mut home).len(), 8);

    // while the panels are arranged it goes at once, and Cancel brings it back
    home.stage.click("Edit");
    home.pick(1, "Delete");
    assert_eq!(home.menus().len(), 7);
    assert_eq!(titles(&mut home).len(), 8);
    home.stage.click("Cancel");
    assert_eq!(home.menus().len(), 8);
}

fn a_panel_opens_in_its_window() {
    let mut home = Home::at("d/workers");
    home.pick(8, "View");
    assert_eq!(home.read(|app| app.viewing.clone()).as_deref(), Some("workers-9"));
    home.stage.keys("escape");
    assert_eq!(home.read(|app| app.viewing.clone()), None);
    home.pick(0, "Inspect data");
    assert!(home.stage.has("Download CSV"));
}

fn a_service_drops_the_other_s_host() {
    let mut home = Home::at("d/services?service=api&host=api-1");
    home.stage.click("service");
    home.stage.keys("down enter");
    let vars = home.read(|app| app.view.vars.clone());
    assert_eq!((vars.service.as_str(), vars.host.as_str()), ("worker", "all"));
    home.stage.click("Workers");
    assert_eq!(
        home.read(|app| app.view.vars.service.clone()),
        "worker",
        "kept between dashboards"
    );
    home.go("alerts");
    home.go("d/services");
    assert_eq!(
        home.read(|app| app.view.vars.service.clone()),
        "all",
        "left behind elsewhere"
    );
}

fn a_dashboard_made_as_a_copy_ordered_and_deleted() {
    let mut home = Home::at("dashboards");
    home.stage.click("New");
    home.stage.type_text("Night shift");
    home.stage.click("Start from");
    home.stage.keys("end enter");
    home.stage.click("Create");
    assert_eq!(home.path(), "d/dashboard-1");
    let ids: Vec<String> = home.panels().into_iter().map(|panel| panel.id).collect();
    assert_eq!(ids.len(), 8);
    assert!(ids.iter().all(|id| id.starts_with("panel-")), "copies of their own");
    home.put(|app| {
        app.reorder(&Moved {
            id: "dashboard-1".into(),
            from: 3,
            to: 0,
        });
    });
    assert_eq!(home.boards(), ["Night shift", "Services overview", "Workers", "Jobs"]);
    home.press_all(&["More", "Delete dashboard", "Delete"]);
    assert_eq!(home.path(), "dashboards");
    assert_eq!(home.boards().len(), 3);
}

fn a_link_locks_the_times() {
    let mut home = Home::at("d/jobs?range=1h");
    home.stage.click("Share");
    assert!(home.stage.has("Lock the time range"));
    home.stage.click("Lock the time range");
    home.stage.click("Copy link");
    let copied = home
        .stage
        .update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    let link = copied.expect("a link");
    let from = NOW - 3_600_000;
    assert!(
        link.ends_with(&format!("#/d/jobs?from={from}&to={NOW}&refresh=0")),
        "{link}"
    );
}

fn the_panels_follow_the_source() {
    let mut home = Home::at("d/jobs");
    let at = |home: &mut Home| home.read(|app| (app.at - app.scraped) as i64);
    home.scrape(3);
    assert_eq!(at(&mut home), -3);
    home.stage.click("Refresh");
    assert!(home.read(|app| app.refreshing));
    home.stage.advance(Duration::from_millis(400));
    assert_eq!(at(&mut home), 0);
    home.scrape(4);
    home.stage.advance(Duration::from_secs(5));
    assert_eq!(at(&mut home), 0, "every five seconds by itself");
    home.stage.click("Pause");
    home.scrape(4);
    home.stage.advance(Duration::from_secs(20));
    assert_eq!(at(&mut home), -4, "held");
}

fn a_rule_fires_and_is_cleared() {
    let mut home = Home::at("d/jobs");
    home.go("alerts");
    home.stage.click("New rule");
    home.stage.type_text("Always over");
    home.press_all(&["At once", "Threshold"]);
    home.stage.keys("cmd-a");
    home.stage.type_text("1");
    home.stage.click("Add");
    let events = |home: &mut Home| {
        home.read(|app| {
            app.alerting
                .events
                .iter()
                .filter(|one| one.resolved_at.is_none())
                .count()
        })
    };
    assert_eq!(events(&mut home), 1);
    home.stage.click("Turn Always over off");
    assert_eq!(events(&mut home), 0, "what is turned off resolves");
    home.press_all(&["Fired", "Clear resolved", "Clear"]);
    assert!(home.read(|app| app.alerting.events.is_empty()));
}

fn what_changed_is_kept_and_put_back() {
    let mut home = Home::at("d/jobs");
    assert_eq!(home.read(|app| app.kept()), Kept::default(), "nothing changed yet");
    home.put(|app| {
        app.prefs.reads_in = ReadsIn::Utc;
        app.boards.remove(0);
    });
    let kept = home.read(|app| app.kept());
    let mut next = Home::at("d/jobs");
    let app = next.app.clone();
    next.stage
        .update(|window, cx| app.update(cx, |app, cx| app.restore(kept, window, cx)));
    assert_eq!(next.boards(), ["Workers", "Jobs"]);
    assert_eq!(next.path(), "d/workers");
    next.stage
        .update(|window, cx| app.update(cx, |app, cx| app.reset(window, cx)));
    assert_eq!(next.boards().len(), 3);
    assert_eq!(next.read(|app| app.kept()), Kept::default());
}

fn main() {
    run(&[
        (
            "a panel made and saved to its dashboard",
            a_panel_made_and_saved_to_its_dashboard,
        ),
        ("leaving a changed panel asks first", leaving_a_changed_panel_asks_first),
        (
            "the window asks before a changed panel is lost",
            the_window_asks_before_a_changed_panel_is_lost,
        ),
        (
            "a metric keeps what it can be read by",
            a_metric_keeps_what_it_can_be_read_by,
        ),
        (
            "a panel copied and deleted from its menu",
            a_panel_copied_and_deleted_from_its_menu,
        ),
        ("a panel opens in its window", a_panel_opens_in_its_window),
        ("a service drops the other's host", a_service_drops_the_other_s_host),
        (
            "a dashboard made as a copy, ordered and deleted",
            a_dashboard_made_as_a_copy_ordered_and_deleted,
        ),
        ("a link locks the times", a_link_locks_the_times),
        ("the panels follow the source", the_panels_follow_the_source),
        ("a rule fires and is cleared", a_rule_fires_and_is_cleared),
        ("what changed is kept and put back", what_changed_is_kept_and_put_back),
    ]);
}
