//! Key caps (sokkel-design `parts/key-caps`): the keys to press, each shown as a small cap.

use gpui::{App, SharedString, Window, prelude::*};

use super::{key_caps, shortcut_caps};
use crate::{row, tokens, word};

enum Keys {
    Names(Vec<SharedString>),
    Shortcut(SharedString),
}

#[derive(IntoElement)]
pub struct KeyCaps(Keys);

impl KeyCaps {
    /// The keys of one press by any names, with one cap for each: `["\u{2325}", "Space"]`.
    pub fn new(names: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self(Keys::Names(names.into_iter().map(Into::into).collect()))
    }

    /// A shortcut in the form of a [`crate::Shortcut`]. The caps show the names of the keys as the keyboard of this
    /// platform writes them.
    pub fn shortcut(keys: impl Into<SharedString>) -> Self {
        Self(Keys::Shortcut(keys.into()))
    }
}

impl RenderOnce for KeyCaps {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let presses = match self.0 {
            Keys::Names(names) if names.is_empty() => return row(),
            Keys::Names(names) => vec![names],
            Keys::Shortcut(keys) => shortcut_caps(&keys, cx),
        };
        let then = word(cx, "shortcutsDialog.sequence");
        key_caps(presses, &then, t.paint("key-caps.base.rest.cap"), &t)
    }
}
