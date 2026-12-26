//! Attachment list (sokkel-ui `AttachmentList`): the files of a letter or a message.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, ImageSource, ObjectFit, Pixels, Role, SharedString, Window, div, img, prelude::*, px,
};

use super::{DragData, DragGrip, DragPreview, press};
use crate::widgets::button::Click;
use crate::{
    ControlSize, FileKind, IconButton, TextExt, TextRole, Tokens, Tooltip, Weight, col, focus, focus_outline, icons,
    phrase, progress_ring, ring, row, spinner, tokens, word,
};

/// One file in an [`AttachmentList`].
pub struct AttachmentFile {
    id: SharedString,
    name: SharedString,
    detail: Option<SharedString>,
    kind: Option<FileKind>,
    image: Option<ImageSource>,
    player: Option<AnyElement>,
    upload: Option<Option<f32>>,
    drag: Option<DragData>,
}

impl AttachmentFile {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            detail: None,
            kind: None,
            image: None,
            player: None,
            upload: None,
            drag: None,
        }
    }

    /// A short fact below the name: `CSV, 2.1 MB`.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The kind of the file, which sets its icon. The default is the icon of a document.
    pub fn kind(mut self, kind: FileKind) -> Self {
        self.kind = Some(kind);
        self
    }

    /// A picture in place of the icon.
    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.image = Some(image.into());
        self
    }

    /// A recording, with the app's player on a line below its name. The file does not open.
    pub fn audio(mut self, player: impl IntoElement) -> Self {
        self.player = Some(player.into_any_element());
        self.kind = Some(FileKind::Audio);
        self
    }

    /// The upload is in progress. The value is the completed part from 0 to 1, if the app knows it.
    pub fn uploading(mut self, progress: Option<f32>) -> Self {
        self.upload = Some(progress);
        self
    }

    /// The data that the user can drag from the file to another place on the page.
    pub fn drag(mut self, drag: impl Into<Option<DragData>>) -> Self {
        self.drag = drag.into();
        self
    }
}

type Act = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// Files side by side, each with its icon, its name and a detail. The list uses more lines if one row does not have
/// sufficient space.
#[derive(IntoElement)]
pub struct AttachmentList {
    id: ElementId,
    files: Vec<AttachmentFile>,
    size: ControlSize,
    remove: Option<Act>,
    cancel: Option<Act>,
    open: Option<Act>,
    download: Option<Act>,
}

impl AttachmentList {
    pub fn new(id: impl Into<ElementId>, files: impl IntoIterator<Item = AttachmentFile>) -> Self {
        Self {
            id: id.into(),
            files: files.into_iter().collect(),
            size: ControlSize::Sm,
            remove: None,
            cancel: None,
            open: None,
            download: None,
        }
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Removes a file by its id, before the message is sent.
    pub fn on_remove(mut self, remove: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }

    /// Stops the upload of a file. Without it, a file has no button during its upload.
    pub fn on_cancel(mut self, cancel: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.cancel = Some(Rc::new(cancel));
        self
    }

    /// Opens a file by its id, on a press on the file.
    pub fn on_open(mut self, open: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Saves a file by its id. This adds a button.
    pub fn on_download(mut self, download: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.download = Some(Rc::new(download));
        self
    }
}

/// The tile's own measures at a size: its padding, the gap, the mark's side and the icon in it.
fn measures(size: ControlSize) -> (Pixels, Pixels, Pixels, Pixels) {
    match size {
        ControlSize::Xs => (px(4.0), px(6.0), px(28.0), px(14.0)),
        ControlSize::Sm => (px(6.0), px(10.0), px(32.0), px(16.0)),
        ControlSize::Md | ControlSize::Lg => (px(8.0), px(8.0), px(40.0), px(16.0)),
    }
}

impl AttachmentFile {
    fn mark(&self, size: ControlSize, t: &Tokens) -> AnyElement {
        let (.., side, icon) = measures(size);
        let radius = if size == ControlSize::Xs {
            t.length("radius-md")
        } else {
            t.length("radius-lg")
        };
        let tile = row()
            .flex_none()
            .size(side)
            .justify_center()
            .overflow_hidden()
            .rounded(radius)
            .bg(t.color("muted"));
        match (&self.upload, &self.image) {
            (Some(Some(share)), _) => tile.child(progress_ring(*share, px(16.0), t)),
            (Some(None), _) => tile.child(spinner("upload", px(16.0))),
            (None, Some(image)) => tile.child(
                img(image.clone())
                    .size(side)
                    .rounded(radius)
                    .object_fit(ObjectFit::Cover),
            ),
            (None, None) => tile.child(match self.kind {
                Some(kind) => kind.icon().size(icon).ink(kind.ink(t)),
                None => icons::FILE_TEXT.size(icon),
            }),
        }
        .into_any_element()
    }

    fn draw(self, list: &AttachmentList, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let (pad, gap, ..) = measures(list.size);
        let waits = self.upload.is_some();
        let small = list.size != ControlSize::Md && list.size != ControlSize::Lg;
        let muted = t.color("muted-foreground");
        let radius = match list.size {
            ControlSize::Xs => t.length("radius-lg"),
            _ => t.radius("surface"),
        };
        let detail = match self.upload {
            Some(Some(share)) => {
                let done = (share.clamp(0.0, 1.0) * 100.0).round();
                Some(format!("{} \u{b7} {done}%", word(cx, "attachmentList.uploading")).into())
            }
            Some(None) => Some(word(cx, "attachmentList.uploading")),
            None => self.detail.clone().filter(|_| self.player.is_none()),
        };
        let named = |words: &str, cx: &App| phrase(cx, words, &[("name", (&self.name).into())]);
        let button = |id: &'static str, icon, words: &str, act: &Option<Act>, cx: &App| {
            let (act, file) = (act.clone()?, self.id.clone());
            let button = IconButton::new(id, icon, named(words, cx)).size(ControlSize::Xs);
            Some(button.on_click(move |_, window, cx| {
                // the file around it is not opened
                cx.stop_propagation();
                act(&file, window, cx);
            }))
        };
        let download = match waits {
            true => None,
            false => button(
                "download",
                icons::DOWNLOAD,
                "attachmentList.download",
                &list.download,
                cx,
            ),
        };
        let drop = match waits {
            true => button("cancel", icons::X, "attachmentList.cancel", &list.cancel, cx),
            false => button("remove", icons::X, "attachmentList.remove", &list.remove, cx),
        };
        let lifted = window.use_keyed_state("lifted", cx, |_, _| false);
        let away = *lifted.read(cx) && cx.has_active_drag();
        let drag = self.drag.clone().filter(|_| !waits);
        let group = SharedString::from(format!("attachment/{}", self.id));
        let grip = drag.clone().map(|drag| {
            let lifted = lifted.clone();
            DragGrip::new("grip", named("attachmentList.drag", cx), drag)
                .on_hover(group.clone())
                .on_lift(move |_, _, cx| lifted.update(cx, |lifted, _| *lifted = true))
        });
        let opens = list
            .open
            .clone()
            .filter(|_| !waits && self.player.is_none())
            .map(|open| {
                let file = self.id.clone();
                Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| open(&file, window, cx)) as Click
            });
        let name = named("attachmentList.open", cx);
        let tile = row()
            .relative()
            .group(group)
            .min_w(px(160.0))
            .max_w_full()
            .p(pad)
            .gap(gap)
            .rounded(radius)
            .border_1()
            .border_color(t.color("border"))
            .bg(t.color("card"))
            .text_color(t.color("card-foreground"))
            .text_role(t, if small { TextRole::Xs } else { TextRole::Sm })
            .when(self.player.is_some(), |el| el.w(px(320.0)))
            .when(away, |el| el.opacity(0.4))
            .child(self.mark(list.size, t))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .truncate()
                            .weight(t, Weight::Medium)
                            .when(waits, |el| el.text_color(muted))
                            .child(self.name.clone()),
                    )
                    .children(detail.map(|detail| {
                        div()
                            .truncate()
                            .text_role(t, TextRole::Xs)
                            .text_color(muted)
                            .tabular()
                            .child(detail)
                    }))
                    .children(self.player),
            )
            .children(grip)
            .children(download)
            .children(drop);
        let own = focus("file", window, cx);
        let (rest, hover) = (opens.is_some(), t.color("hover"));
        let tile = match opens {
            Some(open) => press(tile, "file", Role::Button, name.clone(), &own, open)
                .hover(|el| el.bg(hover))
                .when(own.visible, |el| el.child(ring(focus_outline(t), radius, px(1.0)))),
            None => tile.id("file"),
        };
        let tile = tile.when_some(drag, |el, drag| {
            el.on_drag(drag, move |data, offset, window, cx| {
                lifted.update(cx, |lifted, _| *lifted = true);
                DragPreview::new(data, offset, window, cx)
            })
        });
        match rest {
            true => Tooltip::new(name)
                .on("file", own.visible, tile, window, cx)
                .into_any_element(),
            false => tile.into_any_element(),
        }
    }
}

impl RenderOnce for AttachmentList {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let files = std::mem::take(&mut self.files);
        let files: Vec<_> = files
            .into_iter()
            .map(|file| {
                let id = ElementId::from(file.id.clone());
                // two lists may hold the same file
                let own = (self.id.clone(), file.id.clone());
                let drawn = window.with_id(own, |window| file.draw(&self, &t, window, cx));
                div()
                    .id(id)
                    .role(Role::ListItem)
                    .flex()
                    .min_w_0()
                    .max_w_full()
                    .child(drawn)
            })
            .collect();
        row()
            .id(self.id)
            .role(Role::List)
            .min_w_0()
            .flex_wrap()
            .items_stretch()
            .gap(px(8.0))
            .children(files)
    }
}
