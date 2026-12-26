//! The parts that both a player and a deck use, such as the sliders. The captions on a picture, and a picture that
//! opens on top of the window, are also here.

mod captions;
mod image_annotations;
mod image_lightbox;
mod slider;

pub use captions::*;
pub use image_annotations::*;
pub use image_lightbox::*;
pub use slider::*;
