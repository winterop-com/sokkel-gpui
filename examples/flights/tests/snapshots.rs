//! Flight watch's pictures, at 2026-11-18 09:00 UTC, over the built-in world and the simulated sky.

use flights::Flights;
use flights::live::{LiveAnswer, REGION};
use flights::prefs::{ColorBy, Coordinates, Prefs, Source, Units};
use gpui::Entity;
use sokkel_gpui::{Filter, FilterOperator};
use sokkel_gpui_tracking::simulate::simulate_flights;
use tidevann_shared::shots::{Act, NOW, Shot, Stage, put, shot, take};

/// Live as it was chosen and answered at once: with the simulated sky as an answer, or with why not.
fn live(stage: &mut Stage, app: &Entity<Flights>, answer: Result<(), &'static str>) {
    put(stage, app, |app| {
        app.prefs.source = Source::Live;
        app.feed.follow(&app.prefs, NOW);
        assert_eq!(app.feed.due(NOW), Some(REGION));
        let answer = answer.map(|()| LiveAnswer {
            body: simulate_flights(NOW, 1),
            remaining: Some(412),
        });
        app.feed.answered(answer.map_err(Into::into), &app.prefs, NOW);
    });
}

fn shots() -> Vec<Shot<Flights>> {
    let by_side: Act<Flights> = |stage, app| put(stage, app, |app| app.prefs.color_by = ColorBy::Affiliation);
    let followed: Act<Flights> = |stage, app| {
        put(stage, app, |app| {
            app.prefs.trail = 10;
            app.prefs.coordinates = Coordinates::Dms;
            app.followed = Some("f2e2f5".into());
        });
        stage.advance(std::time::Duration::from_secs(3));
    };
    let in_view: Act<Flights> = |stage, app| {
        let tab = stage
            .names()
            .into_iter()
            .find(|(name, _)| name.starts_with("In view ("));
        stage.click(&tab.expect("the tab of what is in view").0);
        put(stage, app, |app| app.prefs.units = Units::Metric);
    };
    let globe: Act<Flights> = |stage, _| stage.click("View as a globe");
    let answered: Act<Flights> = |stage, app| live(stage, app, Ok(()));
    let failed: Act<Flights> = |stage, app| live(stage, app, Err("adsb.lol could not be reached."));
    let filtered: Act<Flights> = |stage, app| {
        put(stage, app, |app| {
            if let Some(list) = &mut app.list {
                list.filters = vec![Filter::new("phase", FilterOperator::OneOf, ["climbing", "descending"])];
            }
        });
    };
    let back: Act<Flights> = |stage, app| {
        put(stage, app, |app| {
            if let Some(history) = &mut app.history {
                history.shown_at = Some(NOW - 1_234_000);
            }
        });
    };
    let palette: Act<Flights> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
        stage.type_text("follow");
    };
    let metric: Act<Flights> = |stage, app| {
        put(stage, app, |app| {
            app.prefs = Prefs {
                units: Units::Metric,
                ..Prefs::default()
            };
        });
    };
    vec![
        shot("map", "map"),
        shot("map_affiliation", "map").dark().act(by_side),
        shot("map_followed", "map/f2e2f5").act(followed),
        shot("map_in_view", "map/f2e2f5").act(in_view),
        shot("map_globe", "map").act(globe),
        shot("map_phone", "map").phone(),
        shot("live", "map").act(answered),
        shot("live_failed", "flights").act(failed),
        shot("flights", "flights"),
        shot("flights_filtered", "flights").dark().act(filtered),
        shot("flights_phone", "flights").phone(),
        shot("history", "history"),
        shot("history_back", "history").dark().act(back),
        shot("nowhere", "harbor"),
        shot("palette", "map/f2e2f5").act(palette),
        shot("settings", "settings").act(answered),
        shot("settings_units", "settings/units").act(metric),
    ]
}

fn main() {
    take(NOW, shots());
}
