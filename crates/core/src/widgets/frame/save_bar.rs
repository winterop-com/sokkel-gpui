//! Save bar (sokkel-ui `SaveBar`): the bar at the bottom of a page that has unsaved changes.

use gpui::{App, ClickEvent, Window, div, prelude::*, px};

use super::FormBar;
use crate::words::{phrase, word};
use crate::{Button, ControlSize, row, tokens};

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The number of unsaved changes, with Discard and Save. It is a [`FormBar`], so it stays at the bottom of the shell's
/// page, and a page has only one. Without changes, it shows nothing, so the page keeps its full height.
#[derive(IntoElement)]
pub struct SaveBar {
    count: usize,
    busy: bool,
    in_panel: bool,
    on_save: Option<Press>,
    on_discard: Option<Press>,
}

impl SaveBar {
    pub fn new(count: usize) -> Self {
        Self {
            count,
            busy: false,
            in_panel: false,
            on_save: None,
            on_discard: None,
        }
    }

    pub fn on_save(mut self, save: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_save = Some(Box::new(save));
        self
    }

    pub fn on_discard(mut self, discard: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_discard = Some(Box::new(discard));
        self
    }

    /// The app saves the changes now. The user cannot press the buttons.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// For the bottom of a sheet or a panel. Put the bar last in it, below the content that scrolls.
    pub fn in_panel(mut self) -> Self {
        self.in_panel = true;
        self
    }
}

impl RenderOnce for SaveBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.count == 0 {
            return div().absolute().into_any_element();
        }
        let t = tokens(window, cx);
        let unsaved = phrase(cx, "saveBar.unsaved", &[("count", self.count.into())]);
        let dot = div().flex_none().size(px(8.0)).rounded_full().bg(t.color("warning"));
        let words = div().truncate().text_color(t.color("foreground")).child(unsaved);
        let verb = |id: &'static str, words: &str| {
            Button::new(id, word(cx, words))
                .size(ControlSize::Sm)
                .disabled(self.busy)
        };
        let discard = verb("discard", "saveBar.discard").ghost();
        let save = verb("save", if self.busy { "saveBar.saving" } else { "saveBar.save" });
        FormBar::new()
            .when(self.in_panel, FormBar::in_panel)
            .note(row().min_w_0().gap(px(8.0)).child(dot).child(words))
            .child(match self.on_discard {
                Some(press) => discard.on_click(press),
                None => discard,
            })
            .child(match self.on_save {
                Some(press) => save.on_click(press),
                None => save,
            })
            .into_any_element()
    }
}
