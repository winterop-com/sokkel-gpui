//! The data of a drag from one place to another. Examples are the row of a tree, the card of a board, or the row of a
//! table by its grip. A place that accepts things gets them with gpui's `on_drop::<DragData>`.

use std::path::PathBuf;

use gpui::{
    App, Context, Div, ElementId, ExternalDragPayload, FileDragPaths, Pixels, Point, Render, SharedString, Stateful,
    Window, div, prelude::*, px,
};

use crate::{Icon, PaintExt, TextExt, TextRole, row, text_width, tokens};

/// A thing that the user drags.
#[derive(Clone, Debug, PartialEq)]
pub struct DragData {
    /// The kind of the thing, `job` or `file`. A place uses it to decide whether it accepts the thing.
    pub kind: SharedString,
    pub id: SharedString,
    /// The ids of all the things in the drag: only the one, or the full selection that it is part of.
    pub ids: Vec<SharedString>,
    /// The name of the thing, which the copy below the pointer shows.
    pub label: SharedString,
    pub icon: Option<Icon>,
    /// What the thing itself is, if its kind only tells where it comes from. An example is the asset's own kind, which
    /// a reference field uses to decide whether it accepts the asset.
    pub what: Option<SharedString>,
    /// The component that the drag started in.
    pub from: Option<ElementId>,
}

impl DragData {
    pub fn new(kind: impl Into<SharedString>, id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        let id = id.into();
        Self {
            kind: kind.into(),
            ids: vec![id.clone()],
            id,
            label: label.into(),
            icon: None,
            what: None,
            from: None,
        }
    }

    /// Drags more than one thing of the kind, as for a selection. `id` stays the thing where the drag started.
    pub fn ids(mut self, ids: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.ids = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn what(mut self, what: impl Into<SharedString>) -> Self {
        self.what = Some(what.into());
        self
    }

    pub(super) fn from(mut self, part: &ElementId) -> Self {
        self.from = Some(part.clone());
        self
    }
}

/// Hands the file at `path` to the system once a drag of `el` leaves the window, for the program it
/// is let go on. After `on_drag`, of a [`DragData`].
pub(crate) fn gives_file(el: Stateful<Div>, path: PathBuf) -> Stateful<Div> {
    el.external_drag_payload(move |_: &DragData, _, _| {
        let file = FileDragPaths::new([(path.clone(), false)]);
        Some(ExternalDragPayload::Files(file))
    })
}

/// The copy that follows the pointer: the name of the thing on a surface, below the pointer and to its right.
pub struct DragPreview {
    label: SharedString,
    icon: Option<Icon>,
    offset: Point<Pixels>,
}

impl DragPreview {
    /// The form that gpui's `on_drag` needs.
    pub fn new(data: &DragData, offset: Point<Pixels>, _: &mut Window, cx: &mut App) -> gpui::Entity<Self> {
        let (label, icon) = (data.label.clone(), data.icon);
        cx.new(|_| Self { label, icon, offset })
    }
}

impl Render for DragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        // at the window's end it stands before the pointer
        let icon = if self.icon.is_some() { px(22.0) } else { px(0.0) };
        let width = text_width(&self.label, TextRole::Body, &t, window).ceil() + icon + px(20.0);
        let width = width.min(px(320.0));
        let beside = match window.mouse_position().x + px(12.0) + width > window.viewport_size().width {
            true => -px(12.0) - width,
            false => px(12.0),
        };
        // gpui draws it where the thing was picked up; from there to beside the pointer
        div()
            .relative()
            .left(self.offset.x + beside)
            .pt(self.offset.y + px(12.0))
            .child(
                row()
                    .max_w(px(320.0))
                    .h(px(32.0))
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
