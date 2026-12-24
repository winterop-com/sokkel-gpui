//! The app's pictures, at 2026-11-18 09:00 UTC.

use std::time::Duration;

use casework::Casework;
use tidevann_shared::shots::{NOW, shot, take};

/// Enough for a map to be drawn, a tooltip to open and a graph to stand.
const REST: Duration = Duration::from_secs(1);

fn main() {
    take::<Casework>(
        NOW,
        vec![
            shot("cases", ""),
            shot("cases_phone", "").phone(),
            shot("new_case", "").act(|stage, _| {
                stage.activate();
                stage.click("New");
                stage.click("Open case");
            }),
            shot("overview", "cases/harbor"),
            shot("overview_phone", "cases/juniper").phone(),
            shot("entity", "cases/harbor/entities/silver-tern").tall(1000.0),
            shot("entities_dark", "cases/larkspur/entities").dark(),
            shot("evidence", "cases/harbor/evidence"),
            shot("capture", "cases/harbor/evidence/harbor-ais-3")
                .tall(1100.0)
                .act(|stage, _| {
                    stage.click("Check the hash");
                }),
            shot("marks", "cases/harbor/evidence/harbor-imagery-3")
                .dark()
                .act(|stage, _| {
                    stage.advance(REST);
                    stage.click("Marks 2");
                    stage.advance(REST);
                }),
            shot("graph", "cases/harbor/graph").act(|stage, _| stage.advance(REST)),
            shot("timeline", "cases/juniper/timeline"),
            shot("map", "cases/harbor/map").act(|stage, _| stage.advance(REST)),
            shot("map_chosen", "cases/juniper/map/gwc377")
                .dark()
                .act(|stage, _| stage.advance(REST)),
            shot("note", "cases/harbor/notes/harbor-ownership"),
            shot("sources", "cases/harbor/sources"),
            shot("report", "cases/harbor/report").tall(1200.0),
            shot("search", "search/tern"),
            shot("found", "cases/larkspur").act(|stage, _| {
                stage.activate();
                stage.keys("cmd-k");
                stage.type_text("lease");
                stage.advance(REST);
            }),
            shot("settings", "settings/collectors"),
        ],
    );
}
