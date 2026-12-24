//! Messages and code, whose text comes from someone else.

use gpui::{SharedString, prelude::*};
use sokkel_gpui::{MarkdownView, col};

use crate::{Test, stage};

pub const TESTS: &[Test] = &[(
    "a message nested deep is drawn in a small stack",
    a_message_nested_deep_is_drawn,
)];

fn a_message_nested_deep_is_drawn() {
    // the main thread has 8 MB on a Mac and on Linux, and an app has views of its own around the message
    with_less_stack(6, &mut || {
        let deep = [
            "> ".repeat(400) + "harbor",
            "- ".repeat(400) + "juniper",
            "> - ".repeat(200) + "larkspur",
            "<blockquote>".repeat(400) + "nightly-export",
            "*a **b ".repeat(400),
        ];
        let (mut stage, _) = stage(deep, |deep, _, _| {
            col().children(deep.iter().enumerate().map(|(at, text)| {
                MarkdownView::new(SharedString::from(format!("message-{at}")), text.clone()).allow_html()
            }))
        });
        stage.settle();
    });
}

/// Runs `then` with `megabytes` of the stack already used.
#[inline(never)]
fn with_less_stack(megabytes: usize, then: &mut dyn FnMut()) {
    if megabytes == 0 {
        return then();
    }
    let used = [0u8; 1 << 20];
    std::hint::black_box(&used);
    with_less_stack(megabytes - 1, then);
    std::hint::black_box(&used);
}
