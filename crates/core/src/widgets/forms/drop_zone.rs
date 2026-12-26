//! Drop zone (sokkel-ui `DropZone`): an area, such as a full page, that accepts files that the user drags from the
//! desktop.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, ExternalPaths, SharedString, Window, div, prelude::*, px};

use super::{FileLimits, FileRefusal};
use crate::{BroughtFile, TextExt, TextRole, Weight, col, icons, tokens, widgets::values::Change, word};

/// Files after the check of a [`FileLimits`].
#[derive(Clone, Debug, Default)]
pub struct DroppedFiles {
    pub taken: Vec<BroughtFile>,
    /// The files that break a limit, each with the reason.
    pub refused: Vec<(BroughtFile, FileRefusal)>,
}

/// The area. While files are above it, a dashed frame covers it, with a line that tells where the files go. A drop
/// gives the files to the app. A list inside the area works as before.
#[derive(IntoElement)]
pub struct DropZone {
    id: ElementId,
    limits: FileLimits,
    held: usize,
    open: bool,
    title: Option<SharedString>,
    detail: Option<SharedString>,
    files: Option<Change<DroppedFiles>>,
    children: Vec<AnyElement>,
}

impl DropZone {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            limits: FileLimits::default(),
            held: 0,
            open: false,
            title: None,
            detail: None,
            files: None,
            children: Vec::new(),
        }
    }

    /// The files that it accepts. The default is every file.
    pub fn limits(mut self, limits: FileLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The number of files that the app has already. The maximum number of files includes them.
    pub fn held(mut self, count: usize) -> Self {
        self.held = count;
        self
    }

    /// Shows the frame when there is no drag, as for a drag above another window of the app.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The words on the area while files are above it. The default is "Drop to upload".
    pub fn title(mut self, words: impl Into<SharedString>) -> Self {
        self.title = Some(words.into());
        self
    }

    /// Where the files go: "The files go into this folder."
    pub fn detail(mut self, words: impl Into<SharedString>) -> Self {
        self.detail = Some(words.into());
        self
    }

    pub fn on_files(mut self, files: impl Fn(&DroppedFiles, &mut Window, &mut App) + 'static) -> Self {
        self.files = Some(Rc::new(files));
        self
    }
}

impl ParentElement for DropZone {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for DropZone {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let title = self.title.unwrap_or_else(|| word(cx, "dropZone.title"));
        let detail = self.detail.unwrap_or_else(|| word(cx, "dropZone.detail"));
        let ground = t.color("background").blend(t.color_at("primary", 0.08));
        let cover = col()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(t.radius("surface"))
            .border_2()
            .border_dashed()
            .border_color(t.color("primary"))
            // nothing is blurred under it here, so more of the ground covers it
            .bg(ground.opacity(0.9))
            .text_center()
            .child(icons::CLOUD_UPLOAD.size(px(32.0)).ink(t.color("primary-ink")))
            .child(
                div()
                    .text_role(&t, TextRole::Sm)
                    .weight(&t, Weight::Medium)
                    .child(title),
            )
            .child(
                div()
                    .text_role(&t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child(detail),
            );
        let cover = div().absolute().inset_0().p(px(8.0)).child(cover);
        let takes = self.files.is_some();
        let cover = match self.open {
            true => cover,
            // told of the drag itself: gpui hears a group's only where the element has an area of
            // its own to be over
            false => cover.invisible().when(takes, |cover| {
                cover.drag_over::<ExternalPaths>(|cover, _, _, _| cover.visible())
            }),
        };
        let (limits, held) = (self.limits, self.held);
        div()
            .id(self.id)
            .relative()
            .children(self.children)
            .when_some(self.files, |zone, files| {
                zone.can_drop(|dragged, _, _| dragged.is::<ExternalPaths>()).on_drop(
                    move |paths: &ExternalPaths, window, cx| {
                        let brought = paths.paths().iter().map(|path| BroughtFile::read(path)).collect();
                        let (taken, refused) = limits.check(brought, held);
                        files(&DroppedFiles { taken, refused }, window, cx);
                    },
                )
            })
            .child(cover)
    }
}
