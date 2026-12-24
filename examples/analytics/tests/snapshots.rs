//! The pages' pictures, at 2026-11-18 09:00 UTC, before the live stream has sent anything.

use std::time::Duration;

use analytics::Analytics;
use analytics::model::Currency;
use tidevann_shared::shots::{Act, NOW, Shot, put, shot, take};

fn shots() -> Vec<Shot<Analytics>> {
    let edit: Act<Analytics> = |stage, _| stage.click("Edit");
    let country: Act<Analytics> = |stage, app| {
        put(stage, app, |app| app.prefs.currency = Currency::Nok);
        // Canada
        stage.press_at(gpui::point(gpui::px(590.0), gpui::px(910.0)), 1);
    };
    let failed: Act<Analytics> = |stage, app| put(stage, app, |app| app.open_view("failed"));
    let plan: Act<Analytics> = |stage, _| stage.click("Change plan");
    let goal: Act<Analytics> = |stage, _| {
        stage.activate();
        stage.click("New");
        stage.click("Set goal");
    };
    let leaving: Act<Analytics> = |stage, _| {
        stage.activate();
        stage.click("Take Retention by cohort out");
        stage.click("Goals");
    };
    let palette: Act<Analytics> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
        stage.type_text("onyx");
        // the pause before a search is asked
        stage.advance(Duration::from_secs(1));
    };
    vec![
        shot("overview", ""),
        shot("overview_whole", "").tall(1720.0).dark(),
        shot("overview_phone", "").phone(),
        shot("country", "").tall(1400.0).act(country),
        shot("edit", "").act(edit),
        shot("revenue", "revenue").tall(1560.0),
        shot("invoices", "revenue/invoices"),
        shot("invoices_failed", "revenue/invoices").dark().act(failed),
        shot("invoices_phone", "revenue/invoices").phone(),
        shot("customers", "customers"),
        shot("customer", "customers/t20606-12").tall(1240.0),
        shot("change_plan", "customers/t20606-12").act(plan),
        shot("funnels", "funnels").tall(1240.0),
        shot("funnels_phone", "funnels/activation").phone(),
        shot("reports", "reports").tall(1900.0),
        shot("leaving", "reports").act(leaving),
        shot("goals", "goals").tall(960.0),
        shot("new_goal", "goals").dark().act(goal),
        shot("palette", "").act(palette),
        shot("settings", "settings/live"),
    ]
}

fn main() {
    take(NOW, shots());
}
