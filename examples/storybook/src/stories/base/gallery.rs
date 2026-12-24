use gpui::prelude::*;

use crate::{Story, gallery::Gallery};

/// The storybook's own window.
pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Gallery", "Window", (1280.0, 800.0), |window, cx| {
            let gallery = Gallery::family("base", window, cx);
            cx.new(|_| gallery).into()
        })
        .act("theme", |s| s.click("Theme")),
    ]
}
