//! Every story, by family. A family's pictures lie in `tests/snapshots/<family>`.

use crate::Story;

mod base;
mod calendar;
mod casework;
mod charts;
mod chat;
mod data;
mod deck;
mod dock;
mod forms;
mod frame;
mod graph;
mod health;
mod mail;
mod maps;
mod media;
mod notes;
mod records;
mod runs;
mod scene;
mod status;
mod values;

/// Every story, in the sidebar's order.
pub fn all() -> Vec<Story> {
    let families = [
        ("base", base::stories()),
        ("values", values::stories()),
        ("forms", forms::stories()),
        ("frame", frame::stories()),
        ("data", data::stories()),
        ("chat", chat::stories()),
        ("charts", charts::stories()),
        ("maps", maps::stories()),
        ("dock", dock::stories()),
        ("graph", graph::stories()),
        ("scene", scene::stories()),
        ("media", media::stories()),
        ("runs", runs::stories()),
        ("notes", notes::stories()),
        ("records", records::stories()),
        ("status", status::stories()),
        ("mail", mail::stories()),
        ("casework", casework::stories()),
        ("calendar", calendar::stories()),
        ("health", health::stories()),
        ("deck", deck::stories()),
    ];
    let named = families
        .into_iter()
        .flat_map(|(family, stories)| stories.into_iter().map(move |story| Story { family, ..story }));
    named.collect()
}
