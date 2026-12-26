//! The files that go with the message of a composer.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ImageSource, ObjectFit, Role, SharedString, Stateful, Window, div, img, prelude::*, px,
};

use super::writing::Act;
use crate::{
    PaintExt, TextExt, TextRole, Tokens, Weight, col, focus_outline, icons, pressable, progress_ring, ring, row,
    spinner, word,
};

type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

enum Kind {
    File,
    Image(ImageSource),
    Video(Option<ImageSource>, Draw),
    Audio(AnyElement),
}

/// One file that goes with the message of a composer.
pub struct ComposerAttachment {
    pub(super) id: SharedString,
    pub(super) name: SharedString,
    kind: Kind,
    detail: Option<SharedString>,
    upload: Option<Option<f32>>,
}

impl ComposerAttachment {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: Kind::File,
            detail: None,
            upload: None,
        }
    }

    /// A picture, shown as a square.
    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.kind = Kind::Image(image.into());
        self
    }

    /// A video, shown as a square with its poster. A press opens a dialog, where `player` draws the app's player.
    pub fn video<E: IntoElement>(
        mut self,
        poster: Option<ImageSource>,
        player: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.kind = Kind::Video(poster, Rc::new(move |window, cx| player(window, cx).into_any_element()));
        self
    }

    /// A recording, with the app's player on a line below its name.
    pub fn audio(mut self, player: impl IntoElement) -> Self {
        self.kind = Kind::Audio(player.into_any_element());
        self
    }

    /// A second line below the name of a file, such as its size.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The upload is in progress. The value is the completed part from 0 to 1, if the app knows it.
    pub fn uploading(mut self, progress: Option<f32>) -> Self {
        self.upload = Some(progress);
        self
    }

    pub(super) fn waits(&self) -> bool {
        self.upload.is_some()
    }

    /// What its dialog shows, for a video.
    pub(super) fn player(&self) -> Option<Draw> {
        match &self.kind {
            Kind::Video(_, player) => Some(player.clone()),
            _ => None,
        }
    }

    /// The file with its remove button at its corner. `play` opens a video, `drop` takes the file
    /// off, or stops its upload.
    pub(super) fn draw(
        self,
        play: Act,
        drop: Option<Act>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let id = self.id.clone();
        window.with_id(id.clone(), |window| {
            let group = SharedString::from(format!("composer-file-{id}"));
            let corner = drop.map(|drop| {
                let words = if self.waits() {
                    "composer.cancel"
                } else {
                    "composer.remove"
                };
                let label = format!("{} {}", word(cx, words), self.name);
                remove(group.clone(), label.into(), drop, t, window, cx)
            });
            div()
                .id(id)
                .group(group)
                .relative()
                .flex_none()
                .max_w_full()
                .child(self.chip(play, t, window, cx))
                .children(corner)
        })
    }

    fn chip(self, play: Act, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let paint = t.paint("composer.base.rest.fileChip");
        let radius = t.length("radius-md");
        let edge = paint.edge.unwrap_or(t.color("border"));
        let mark = |share: Option<f32>| match share {
            Some(share) => progress_ring(share, px(16.0), t).into_any_element(),
            None => spinner("upload", px(16.0)).into_any_element(),
        };
        let square = || div().relative().flex_none().size(px(56.0)).rounded(radius);
        let over = || row().absolute().inset_0().justify_center();
        let picture = |image: ImageSource| {
            img(image)
                .absolute()
                .inset_0()
                .size_full()
                .rounded(radius)
                .object_fit(ObjectFit::Cover)
        };
        let frame = || div().absolute().inset_0().rounded(radius).border_1().border_color(edge);
        match (self.kind, self.upload) {
            (Kind::Image(image), upload) => square()
                .id("picture")
                .role(Role::Image)
                .aria_label(self.name.clone())
                .child(picture(image).when(upload.is_some(), |el| el.opacity(0.5)))
                .child(frame())
                .children(upload.map(|share| over().child(mark(share))))
                .into_any_element(),
            (Kind::Video(poster, _), None) => {
                let name = format!("{} {}", word(cx, "videoPlayer.play"), self.name);
                let (press, focus) = pressable("play", name, window, cx);
                press
                    .relative()
                    .flex_none()
                    .size(px(56.0))
                    .rounded(radius)
                    .bg(t.color("terminal"))
                    .text_color(t.color("terminal-foreground"))
                    .cursor_pointer()
                    .children(poster.map(picture))
                    .child(
                        over()
                            .rounded(radius)
                            .bg(t.color_at("terminal", 0.3))
                            .child(icons::PLAY.filled().size(px(16.0))),
                    )
                    .child(frame())
                    .when(focus.visible, |el| el.child(ring(focus_outline(t), radius, px(0.0))))
                    .on_click(move |_, window, cx| play(window, cx))
                    .into_any_element()
            }
            (Kind::Audio(player), None) => col()
                .w(px(288.0))
                .max_w_full()
                .min_h(px(56.0))
                .justify_center()
                .py(px(4.0))
                .pr(px(10.0))
                .pl(px(4.0))
                .rounded(radius)
                .border_1()
                .paint(paint)
                .child(
                    div()
                        .truncate()
                        .pl(px(6.0))
                        .text_role(t, TextRole::Xs)
                        .weight(t, Weight::Medium)
                        .child(self.name),
                )
                .child(player)
                .into_any_element(),
            (_, upload) => {
                let muted = t.color("muted-foreground");
                let detail = match upload {
                    Some(Some(share)) => {
                        let done = (share.clamp(0.0, 1.0) * 100.0).round();
                        Some(format!("{} \u{b7} {done}%", word(cx, "composer.uploading")).into())
                    }
                    Some(None) => Some(word(cx, "composer.uploading")),
                    None => self.detail,
                };
                row()
                    .h(px(56.0))
                    .max_w(px(224.0))
                    .gap(px(8.0))
                    .px(px(10.0))
                    .rounded(radius)
                    .border_1()
                    .paint(paint)
                    .child(match upload {
                        Some(share) => div()
                            .flex_none()
                            .text_color(muted)
                            .child(mark(share))
                            .into_any_element(),
                        None => icons::FILE_TEXT.size(px(16.0)).ink(muted).into_any_element(),
                    })
                    .child(
                        col()
                            .min_w_0()
                            .text_role(t, TextRole::Xs)
                            .child(
                                div()
                                    .truncate()
                                    .weight(t, Weight::Medium)
                                    .when(upload.is_some(), |el| el.text_color(muted))
                                    .child(self.name),
                            )
                            .children(detail.map(|detail| div().truncate().tabular().text_color(muted).child(detail))),
                    )
                    .into_any_element()
            }
        }
    }
}

/// The round button at a file's corner, seen near the pointer, on focus, and always on a phone.
fn remove(
    group: SharedString,
    label: SharedString,
    drop: Act,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let (rest, hover) = (
        t.paint("composer.base.rest.remove"),
        t.paint("composer.base.hover.remove"),
    );
    let (press, focus) = pressable("remove", label, window, cx);
    press
        .absolute()
        .top(px(-6.0))
        .right(px(-6.0))
        .size(px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .paint(rest)
        .cursor_pointer()
        .when(!focus.visible && !t.phone, |el| {
            el.opacity(0.0).group_hover(group, |el| el.opacity(1.0))
        })
        .hover(move |el| el.paint(hover))
        .child(icons::X.size(px(12.0)))
        .when(focus.visible, |el| el.child(ring(focus_outline(t), px(10.0), px(1.0))))
        .on_click(move |_, window, cx| drop(window, cx))
}
