//! The app's pictures, on Thursday 3 December 2026 at 09:30 in Oslo, as the web's server has it.

use calendar::Calendar;
use gpui::{point, px};
use tidevann_shared::shots::{Act, put, shot, take};

const NOW: i64 = 1_796_286_600_000;

fn main() {
    let details: Act<Calendar> = |stage, _| stage.click("11:00 12:00, Design review: harbor, Room Fjord");
    let own: Act<Calendar> = |stage, _| stage.click("10:00 11:00, Planning, Room Fjord");
    let carried: Act<Calendar> = |stage, _| {
        let from = stage.find("09:30 12:00, Focus: export formats").center();
        let day = stage.find("Friday, December 4").size.width;
        stage.drag_and_hold(from, from + point(day * 0.7, px(104.0)));
    };
    let asked: Act<Calendar> = |stage, _| {
        let from = stage.find("10:00 11:00, Planning, Room Fjord").center();
        stage.drag(from, from + point(px(0.0), px(96.0)));
    };
    let deleted: Act<Calendar> = |stage, _| {
        stage.click("09:30 12:00, Focus: export formats");
        stage.click("Delete");
    };
    let made: Act<Calendar> = |stage, _| {
        stage.click("New event");
        stage.type_text("Go through the export numbers");
    };
    let edited: Act<Calendar> = |stage, _| {
        stage.click("10:00 11:00, Planning, Room Fjord");
        stage.click("Edit");
    };
    let zones: Act<Calendar> = |stage, app| {
        put(stage, app, |app| {
            app.prefs.second_zone = "America/New_York".into();
            app.prefs.weekends = false;
            app.prefs.hidden = vec![calendar::data::CalendarId::OnCall];
        });
    };
    let searched: Act<Calendar> = |stage, _| {
        stage.activate();
        stage.click("Search the agenda");
        stage.type_text("harbor");
    };
    let found: Act<Calendar> = |stage, _| {
        stage.activate();
        stage.click("Search events");
        stage.type_text("larkspur");
        stage.advance(std::time::Duration::from_millis(300));
    };
    take::<Calendar>(
        NOW,
        vec![
            shot("week", ""),
            shot("week_dark", "").dark(),
            shot("week_phone", "").phone(),
            shot("week_zones", "").act(zones),
            shot("week_moving", "").act(carried),
            shot("day", "day/2026-12-03").act(details),
            shot("month", "month/2026-12-03"),
            shot("month_dark", "month/2026-12-03").dark().act(own),
            shot("month_phone", "month/2026-12-08").phone(),
            shot("agenda", "agenda/2026-12-03"),
            shot("agenda_search", "agenda/2026-12-03").act(searched),
            shot("agenda_phone", "agenda/2026-12-03").phone().act(details),
            shot("own_event", "").act(own),
            shot("scope", "").act(asked),
            shot("deleted", "").act(deleted),
            shot("new", "").act(made),
            shot("edit", "").tall(1100.0).act(edited),
            shot("new_phone", "day/2026-12-04")
                .phone()
                .act(|stage, _| stage.click("New event")),
            shot("search", "").act(found),
            shot("settings_hours", "settings/hours"),
        ],
    );
}
