//! Form bar (sokkel-ui `FormBar`): the actions of a form, with the state of the form before them.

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

/// The bar, with the actions at its end and the main action last. If the row is too narrow for the note and the
/// actions, the actions go below the note. The bar stays at the bottom of the shell's page at any scroll position. Use
/// only one on a page, among the children of the page.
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

    /// A control before the note, separate from the actions: Reset or Cancel.
    pub fn start(mut self, control: impl IntoElement) -> Self {
        self.start = Some(control.into_any_element());
        self
    }

    /// The state of the form, such as the time when its draft was saved.
    pub fn note(mut self, note: impl IntoElement) -> Self {
        self.note = Some(note.into_any_element());
        self
    }

    /// For the bottom of a sheet or a panel. Put the bar last in it, below the content that scrolls.
    pub fn in_panel(mut self) -> Self {
        self.stands = Stands::Panel;
        self
    }

    /// A plain row at the end of a short form.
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
