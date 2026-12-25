//! The projects the demo starts with: three edits cut from the bin, one for each of Tidevann's
//! projects.

use std::sync::Arc;

use crate::model::{Clip, Edit, Project, default_tracks};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

fn title(id: &'static str, start: f64, duration: f64, text: &'static str) -> Clip {
    Clip {
        text: Some(text.into()),
        ..Clip::new(id, "T1", start, duration)
    }
}

fn picture(id: &'static str, (start, duration): (f64, f64), source: &'static str, in_point: f64) -> Clip {
    Clip {
        source: Some(source.into()),
        in_point,
        ..Clip::new(id, "V1", start, duration)
    }
}

/// A sound's `(start, duration, in_point)` and its volume.
fn sound(
    (id, track): (&'static str, &'static str),
    (start, duration, in_point): (f64, f64, f64),
    source: &'static str,
    volume: f64,
) -> Clip {
    Clip {
        source: Some(source.into()),
        in_point,
        volume: Some(volume),
        ..Clip::new(id, track, start, duration)
    }
}

/// The three as they stand at `now`.
pub fn projects(now: i64) -> Vec<Project> {
    let project = |id: &str, name: &'static str, owner: &'static str, (made, changed), clips| Project {
        id: id.to_owned(),
        name: name.into(),
        owner: owner.into(),
        created: now - made,
        updated: now - changed,
        edit: Arc::new(Edit {
            tracks: default_tracks(),
            clips,
        }),
    };
    vec![
        project(
            "harbor",
            "Harbor morning",
            "ada",
            (9 * DAY, 2 * HOUR),
            vec![
                title("harbor-t1", 0.0, 4.0, "Harbor morning"),
                title("harbor-t2", 20.0, 3.5, "High water at 06:40"),
                picture("harbor-v1", (0.0, 8.0), "harbor-dawn", 2.0),
                picture("harbor-v2", (8.0, 6.0), "lighthouse", 4.0),
                picture("harbor-v3", (14.0, 6.0), "ferry-route", 1.0),
                picture("harbor-v4", (20.0, 6.0), "tide-chart", 5.0),
                sound(("harbor-a1", "A1"), (0.0, 26.0, 0.0), "surf", 0.8),
            ],
        ),
        project(
            "juniper",
            "Juniper field notes",
            "grace",
            (6 * DAY, DAY),
            vec![
                title("juniper-t1", 0.5, 3.5, "Field notes: the ridge"),
                picture("juniper-v1", (0.0, 7.0), "ridge-snow", 3.0),
                picture("juniper-v2", (7.0, 9.0), "wind-farm", 2.0),
                picture("juniper-v3", (16.0, 8.0), "aurora", 6.0),
                sound(("juniper-a1", "A1"), (0.0, 24.0, 1.0), "high-wind", 0.7),
            ],
        ),
        project(
            "larkspur",
            "Larkspur line",
            "linus",
            (4 * DAY, 3 * DAY),
            vec![
                title("larkspur-t1", 0.0, 3.0, "The Larkspur line"),
                title("larkspur-t2", 13.0, 3.0, "Into the city"),
                picture("larkspur-v1", (0.0, 13.0), "coast-line", 0.0),
                picture("larkspur-v2", (13.0, 9.0), "city-rain", 2.0),
                sound(("larkspur-a1", "A1"), (0.0, 13.0, 4.0), "rails", 0.9),
                sound(("larkspur-a2", "A2"), (12.0, 10.0, 0.0), "roof-rain", 0.6),
            ],
        ),
    ]
}
