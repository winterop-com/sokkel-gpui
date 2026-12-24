//! Form bar (sokkel-ui `FormBar`): a form's actions, with what state the form is in before them.

use gpui::{AnyElement, App, Role, Window, div, prelude::*, px};

use super::shell::state_foot;
use crate::{TextExt, TextRole, col, row, tokens};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Stands {
    #[default]
    Page,
    Panel,
    End,
}

/// The actions at the end, the main verb last; where the row is too narrow for the note and them,
/// they go under it. It stands at the foot of the shell's page however far the page is scrolled:
/// a page has one, and gives it among its children.
#[derive(IntoElement, Default)]
pub struct FormBar {
    start: Option<AnyElement>,
    note: Option<AnyElement>,
    stands: Stands,
    children: Vec<AnyElement>,
}

impl FormBar {
    pub fn new() -> Self {
        Self::default()
    }

    /// A control before the note, apart from the verbs: Reset, Cancel.
    pub fn start(mut self, control: impl IntoElement) -> Self {
        self.start = Some(control.into_any_element());
        self
    }

    /// What state the form is in, such as when its draft was saved.
    pub fn note(mut self, note: impl IntoElement) -> Self {
        self.note = Some(note.into_any_element());
        self
    }

    /// At the foot of a sheet or a panel: the last thing in it, under what scrolls.
    pub fn in_panel(mut self) -> Self {
        self.stands = Stands::Panel;
        self
    }

    /// A plain row that closes a short form.
    pub fn at_end(mut self) -> Self {
        self.stands = Stands::End;
        self
    }
}

impl ParentElement for FormBar {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for FormBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let line = row()
            .flex_wrap()
            .gap(px(8.0))
            .children(self.start)
            .children(self.note.map(|note| {
                row()
                    .id("note")
                    .role(Role::Status)
                    .min_w_0()
                    .gap(px(8.0))
                    .text_role(&t, TextRole::Sm)
                    .text_color(t.color("muted-foreground"))
                    .child(note)
            }))
            .child(
                row()
                    .ml_auto()
                    .min_w_0()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(8.0))
                    .children(self.children),
            );
        if self.stands == Stands::End {
            return line.into_any_element();
        }
        let page = self.stands == Stands::Page;
        let inset = match (page, t.phone) {
            (true, false) => "page-inset-wide",
            (true, true) => "page-inset-narrow",
            (false, _) => "panel-pad",
        };
        // as tall as the shell's foot, so its line meets the rail's beside it
        let bar = col()
            .flex_none()
            .w_full()
            .min_h(t.length("spacing-shell-foot"))
            .justify_center()
            .px(t.density(inset))
            .py(px(4.0))
            .border_t_1()
            .border_color(t.color("border-strong"))
            .bg(t.color("sidebar"))
            .child(line);
        let mut bar = Some(bar.into_any_element());
        if page {
            state_foot(&mut bar, cx);
        }
        bar.unwrap_or_else(|| div().absolute().into_any_element())
    }
}
