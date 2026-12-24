//! What is carried from one place to another: a tree's row, a board's card, a table's row by its
//! grip. A place that takes things hears them with gpui's `on_drop::<DragData>`.

use gpui::{App, Context, ElementId, Pixels, Point, Render, SharedString, Window, div, prelude::*, px};

use crate::{Icon, PaintExt, TextExt, TextRole, row, tokens};

/// A thing being dragged.
#[derive(Clone, Debug, PartialEq)]
pub struct DragData {
    /// What sort of thing it is, `job` or `file`, by which a place says whether it takes it.
    pub kind: SharedString,
    pub id: SharedString,
    /// Its name, which the copy under the pointer shows.
    pub label: SharedString,
    pub icon: Option<Icon>,
    /// The part it was picked up from.
    pub from: Option<ElementId>,
}

impl DragData {
    pub fn new(kind: impl Into<SharedString>, id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            kind: kind.into(),
            id: id.into(),
            label: label.into(),
            icon: None,
            from: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    pub(super) fn from(mut self, part: &ElementId) -> Self {
        self.from = Some(part.clone());
        self
    }
}

/// The copy that follows the pointer: the thing's name on a surface, below and right of it.
pub struct DragPreview {
    label: SharedString,
    icon: Option<Icon>,
    offset: Point<Pixels>,
}

impl DragPreview {
    /// As gpui's `on_drag` asks for it.
    pub fn new(data: &DragData, offset: Point<Pixels>, _: &mut Window, cx: &mut App) -> gpui::Entity<Self> {
        let (label, icon) = (data.label.clone(), data.icon);
        cx.new(|_| Self { label, icon, offset })
    }
}

impl Render for DragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        // gpui draws it where the thing was picked up; from there to 12 beside the pointer
        div().pl(self.offset.x + px(12.0)).pt(self.offset.y + px(12.0)).child(
            row()
                .h(px(32.0))
                .max_w(px(320.0))
                .px(px(10.0))
                .gap(px(6.0))
                .corner(&t, "surface")
                .elevation(&t, "pop")
                .bg(t.color("card"))
                .text_color(t.color("card-foreground"))
                .text_role(&t, TextRole::Body)
                .children(
                    self.icon
                        .map(|icon| icon.size(px(16.0)).ink(t.color("muted-foreground"))),
                )
                .child(div().min_w_0().truncate().child(self.label.clone())),
        )
    }
}
