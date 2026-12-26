//! The decks and slides of sokkel-ui for gpui:
//!
//! - a dark 16:9 stage
//! - the layouts of a slide
//! - the titles on top of a picture
//! - the deck that shows slides one by one, live or with a narration

mod chapter_badge;
mod deck;
mod deck_player;
mod lines;
mod lower_third;
mod motion;
mod overlay;
mod presenter_window;
mod slides;
mod stage;
mod stops;

pub use chapter_badge::{ChapterBadge, chapter_at};
pub use deck::{Deck, DeckView};
pub use deck_player::DeckPlayer;
pub use lower_third::{LowerThird, in_span};
pub use overlay::VideoOverlaySize;
pub use slides::*;
pub use stage::{SLIDE_HEIGHT, SLIDE_PADDING, SLIDE_WIDTH, SlideView, Stage};
pub use stops::{DeckCaption, DeckCue, DeckSlide, DeckStop, caption_at, cue_at};
