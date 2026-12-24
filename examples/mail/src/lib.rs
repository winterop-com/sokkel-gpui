//! Mail, ported one to one from sokkel-ui's `examples/mail/web`: a mailbox read beside its list,
//! with labels, snoozing, drafts and a send that can be undone, and a simulated post that brings
//! and answers mail.

mod actions;
mod app;
mod compose;
mod files;
mod menus;
pub mod model;
mod pages;
pub mod post;
mod seed;
mod settings;
mod shell;
pub mod words;

pub use app::Mail;
