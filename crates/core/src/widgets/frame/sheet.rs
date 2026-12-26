//! Sheet (sokkel-ui's primitive `sheet`): a panel on top of the page, from its left or its right side.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::shell::{Edge, over};
use crate::{IconButton, TextExt, TextRole, col, icons, probe, row, tokens, word};

type Close = Rc<dyn Fn(&mut Window, &mut App)>;

/// Content that does not fit beside the page in a narrow window, such as the conversations of a chat. The children are
/// below its title, and a child that fills gets the remaining height. Draw it only while it is open. Escape, a press
/// beside it, and its button close it.
#[derive(IntoElement)]
pub struct Sheet {
    id: ElementId,
    title: SharedString,
    left: bool,
    close: Close,
    children: Vec<AnyElement>,
}

impl Sheet {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            left: false,
            close: Rc::new(close),
            children: Vec::new(),
        }
    }

    /// Opens from the start of the page, as for a list that leads to the page.
    pub fn left(mut self) -> Self {
        self.left = true;
        self
    }
}

impl ParentElement for Sheet {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for Sheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let left = self.left;
        let edge = if left { Edge::Left } else { Edge::Right };
        let shade = tokens(window, cx).color_at("shade", 0.10);
        let (close, shut) = (self.close.clone(), self.close);
        over(
            self.id,
            edge,
            shade,
            None,
            close,
            window,
            cx,
            move |room, window, cx| {
                let t = tokens(window, cx);
                let width = (room.width * 0.75).min(px(384.0));
                let head = row()
                    .flex_none()
                    .gap(px(8.0))
                    .p(px(16.0))
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_role(&t, TextRole::DetailTitle)
                            .child(self.title.clone()),
                    )
                    .child(
                        IconButton::new("close", icons::X, word(cx, "sheet.close"))
                            .on_click(move |_, window, cx| shut(window, cx)),
                    );
                let sheet = col()
                    .id("sheet")
                    .role(Role::Dialog)
                    .aria_label(self.title.clone())
                    .relative()
                    .size_full()
                    .bg(t.color("popover"))
                    .text_color(t.color("popover-foreground"))
                    .text_role(&t, TextRole::Sm)
                    .border_color(t.color("border"))
                    .map(|sheet| if left { sheet.border_r_1() } else { sheet.border_l_1() })
                    .child(probe(format!("{} sheet", self.title)))
                    .child(head)
                    .children(self.children);
                (sheet.into_any_element(), width)
            },
        )
    }
}
