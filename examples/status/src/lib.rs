//! Status, ported one to one from sokkel-ui's `examples/status/web`: a live board over Tidevann's
//! services and sites, the incidents and the people who answer them, and the status page its
//! customers see. Everything it watches is simulated.

mod board;
pub mod data;
mod dialogs;
pub mod history;
pub mod live;
mod pages;
mod parts;
pub mod prefs;
mod settings;
mod watch;
pub mod words;

pub use board::Board;
