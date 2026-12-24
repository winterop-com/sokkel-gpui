//! The app's pictures, at 2026-11-18 09:00 UTC.

use std::time::Duration;

use records::Records;
use tidevann_shared::shots::{Act, NOW, put, shot, take};

fn main() {
    // the server has said that it answers
    let ready: Act<Records> = |stage, _| {
        stage.advance(Duration::from_secs(1));
        stage.activate();
    };
    take::<Records>(
        NOW,
        vec![
            shot("overview", "").act(ready),
            shot("overview_dark", "").dark().act(ready),
            shot("overview_phone", "").phone().act(ready),
            shot("found", "").act(|stage, _| {
                stage.advance(Duration::from_secs(1));
                stage.activate();
                stage.keys("cmd-k");
                stage.type_text("1008");
                stage.advance(Duration::from_secs(1));
            }),
            shot("forms", "forms").act(ready),
            shot("counts_refused", "forms/FRM-MONTH").act(|stage, app| {
                stage.advance(Duration::from_secs(1));
                stage.activate();
                put(stage, app, |app| app.prefs.questions_across = true);
                stage.click("River Readings · Gauge readings taken");
                stage.type_text("1200");
                stage.keys("tab");
            }),
            shot("site_stopped", "forms/FRM-SITE").act(|stage, _| {
                stage.advance(Duration::from_secs(1));
                stage.activate();
                stage.click("Submit");
                stage.click("Close toast");
                stage.advance(Duration::from_secs(1));
                stage.click("3 errors");
            }),
            shot("filed", "forms/FRM-SITE").tall(1700.0).act(|stage, _| {
                stage.advance(Duration::from_secs(1));
                stage.activate();
                stage.click("Fill with test data");
                stage.advance(Duration::from_secs(8));
                stage.click("Submit");
                stage.advance(Duration::from_secs(1));
            }),
            shot("layout_moved", "forms/FRM-SITE/layout").act(|stage, _| {
                stage.advance(Duration::from_secs(1));
                stage.activate();
                stage.click("Water level");
                stage.keys("alt-down");
                stage.advance(Duration::from_secs(1));
            }),
            shot("responses", "responses").act(ready),
            shot("response", "responses").dark().act(|stage, _| {
                stage.advance(Duration::from_secs(1));
                stage.click("Gauge and kit stock");
            }),
            shot("household", "people/household-1").act(ready),
            shot("places", "places").act(ready),
            shot("places_region", "places/bong").act(ready),
            shot("places_site", "places/bong/tern-landing").dark().act(ready),
            shot("places_phone", "places/bong").phone().act(ready),
            shot("playground_asked", "playground").act(|stage, _| {
                stage.advance(Duration::from_secs(1));
                stage.click("Send");
                stage.advance(Duration::from_secs(1));
            }),
            shot("server_open", "server").act(|stage, _| {
                stage.advance(Duration::from_secs(1));
                stage.click("Expand responses");
            }),
            shot("down", "responses").act(|stage, app| {
                put(stage, app, |app| app.backend.down = true);
                stage.advance(Duration::from_secs(1));
                stage.click("Reload");
                stage.advance(Duration::from_secs(1));
            }),
            shot("health", "health").act(ready),
        ],
    );
}
