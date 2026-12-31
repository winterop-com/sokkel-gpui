//! What the parts do in a window: pressed, typed in and read back, with no picture taken. A module
//! per part of the library; a story's act is the place for what should also be seen.
//!
//! `make test` runs them all; `cargo test -p sokkel-gpui --test window -- menu` those whose name
//! holds "menu".

pub use sokkel_gpui_testkit::{Held, Test, stage};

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
mod play;
mod replies;
mod settings;
mod values;
mod wizards;

fn main() {
    sokkel_gpui_testkit::run(
        &[
            accounts::TESTS,
            base::TESTS,
            calendar::TESTS,
            chat::TESTS,
            data::TESTS,
            filling::TESTS,
            focus::TESTS,
            forms::TESTS,
            frame::TESTS,
            notes::TESTS,
            replies::TESTS,
            settings::TESTS,
            values::TESTS,
            wizards::TESTS,
        ]
        .concat(),
    );
}
