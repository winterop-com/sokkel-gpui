//! Show more (sokkel-ui `ShowMore`): a text that shows only a few lines until the user opens it.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px, relative};

use super::frame::own_width;
use super::values::Change;
use crate::parts::pressable;
use crate::{TextExt as _, TextRole, Weight, col, focus_outline, ring, row, text_lines, tokens, word};

/// What a line of a text to read is tall, of its size.
pub(crate) const RELAXED: f32 = 1.625;

/// A description, a prompt or a long note. If the text is longer than its lines, Show more is below it.
#[derive(IntoElement)]
pub struct ShowMore {
    id: ElementId,
    text: SharedString,
    lines: usize,
    head: Option<AnyElement>,
    actions: Vec<AnyElement>,
    well: bool,
    open: Option<bool>,
    default_open: bool,
    change: Option<Change<bool>>,
}

impl ShowMore {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            lines: 2,
            head: None,
            actions: Vec::new(),
            well: false,
            open: None,
            default_open: false,
            change: None,
        }
    }

    /// The number of lines that show while the text is folded. The default is 2.
    pub fn lines(mut self, lines: usize) -> Self {
        self.lines = lines.max(1);
        self
    }

    /// A line above the text, such as a count of views and an age.
    pub fn head(mut self, head: impl IntoElement) -> Self {
        self.head = Some(head.into_any_element());
        self
    }

    /// An action at the end of the block, such as an edit button.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Puts the text in a rounded box on the muted background, as for the description below a video.
    pub fn well(mut self) -> Self {
        self.well = true;
        self
    }

    /// Whether the text is open, when the app controls it. Without it, the component controls this itself.
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for ShowMore {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl ShowMore {
    fn drawn(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let start = self.default_open;
        let own = window.use_keyed_state("open", cx, |_, _| start);
        let open = self.open.unwrap_or(*own.read(cx));
        let (width, ruler) = own_width("text", window, cx);
        let past =
            width.is_some_and(|width| text_lines(&self.text, t.role(TextRole::Sm), width, &t, window) > self.lines);

        let control = past.then(|| {
            let words = word(cx, if open { "showMore.less" } else { "showMore.more" });
            let (face, focus) = pressable("turn", words.clone(), window, cx);
            let change = self.change;
            face.self_start()
                .aria_expanded(open)
                .rounded(t.radius("mini"))
                .weight(&t, Weight::Medium)
                .hover(|face| face.underline())
                .child(words)
                .when(focus.visible, |face| {
                    face.child(ring(focus_outline(&t), t.radius("mini"), px(0.0)))
                })
                .on_click(move |_, window, cx| {
                    own.update(cx, |own, cx| {
                        *own = !open;
                        cx.notify();
                    });
                    if let Some(change) = &change {
                        change(&!open, window, cx);
                    }
                })
        });
        let text = col().relative().w_full().min_w_0().child(ruler).child(
            div()
                .id("words")
                .role(Role::Paragraph)
                .w_full()
                .line_height(relative(RELAXED))
                .when(past && !open, |text| text.line_clamp(self.lines).text_ellipsis())
                .child(self.text),
        );
        row()
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(12.0))
            .text_role(&t, TextRole::Sm)
            .when(self.well, |block| {
                block.rounded(t.radius("surface")).bg(t.color("muted")).p(px(12.0))
            })
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .children(self.head)
                    .child(text)
                    .children(control),
            )
            .when(!self.actions.is_empty(), |block| {
                block.child(row().flex_none().gap(px(4.0)).children(self.actions))
            })
            .into_any_element()
    }
}
