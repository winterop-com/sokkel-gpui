//! What the parts do in a window: pressed, typed in and read back, with no picture taken. A module
//! per part of the library; a story's act is the place for what should also be seen.
//!
//! `make test` runs them all; `cargo test -p sokkel-gpui --test window -- menu` those whose name
//! holds "menu".

pub use sokkel_gpui_testkit::{Held, Test, stage};

mod access;
mod accounts;
mod base;
mod calendar;
mod chat;
mod data;
mod filling;
mod focus;
mod forms;
mod frame;
mod notes;
mod pages;
mod play;
mod questions;
mod replies;
mod schemas;
mod settings;
mod values;
mod waits;
mod wizards;

fn main() {
    sokkel_gpui_testkit::run(
        &[
            accounts::TESTS,
            access::TESTS,
            base::TESTS,
            calendar::TESTS,
            chat::TESTS,
            data::TESTS,
            filling::TESTS,
            focus::TESTS,
            forms::TESTS,
            frame::TESTS,
            notes::TESTS,
            pages::TESTS,
            questions::TESTS,
            replies::TESTS,
            schemas::TESTS,
            settings::TESTS,
            values::TESTS,
            waits::TESTS,
            wizards::TESTS,
        ]
        .concat(),
    );
}
