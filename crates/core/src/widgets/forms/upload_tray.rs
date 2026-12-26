//! Upload tray (sokkel-ui `UploadTray`): the files that upload now, in a card on top of the corner of a page.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px, relative};

use crate::numbers::file_size;
use crate::numbers::percent;
use crate::{
    Button, ControlSize, IconButton, PaintExt, TextExt, TextRole, Tokens, Weight, col, icons, phrase, row, scroll_area,
    spoken, tokens, widgets::values::Change, word,
};

#[derive(Clone, Debug, PartialEq)]
pub enum UploadState {
    /// In progress, from 0 to 1.
    Uploading(f64),
    Done,
    /// Why the upload failed, in one line. If the text is empty, only the size of the file shows.
    Failed(SharedString),
}

/// One file that uploads.
#[derive(Clone, Debug)]
pub struct Upload {
    id: SharedString,
    name: SharedString,
    size: u64,
    state: UploadState,
}

impl Upload {
    /// `size` is in bytes.
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, size: u64, state: UploadState) -> Self {
        let state = match state {
            UploadState::Uploading(share) if share.is_finite() => UploadState::Uploading(share.clamp(0.0, 1.0)),
            UploadState::Uploading(_) => UploadState::Uploading(0.0),
            other => other,
        };
        Self {
            id: id.into(),
            name: name.into(),
            size,
            state,
        }
    }

    /// How much of it has been dealt with, in bytes.
    fn sent(&self) -> f64 {
        match self.state {
            UploadState::Uploading(share) => self.size as f64 * share,
            _ => self.size as f64,
        }
    }
}

type Told = Option<Change<SharedString>>;

/// The card for the uploads. Its head counts the files in progress, or gives the result when there are none. Then comes
/// a row for each file, with its progress, or why it failed and a button to try again. The head folds the rows. The app
/// sets the position of the card, such as the lower corner of the page.
#[derive(IntoElement)]
pub struct UploadTray {
    id: ElementId,
    uploads: Vec<Upload>,
    open: Option<bool>,
    default_open: bool,
    change: Option<Change<bool>>,
    retry: Told,
    cancel: Told,
    clear: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl UploadTray {
    pub fn new(id: impl Into<ElementId>, uploads: impl IntoIterator<Item = Upload>) -> Self {
        Self {
            id: id.into(),
            uploads: uploads.into_iter().collect(),
            open: None,
            default_open: true,
            change: None,
            retry: None,
            cancel: None,
            clear: None,
        }
    }

    /// Whether the rows show, when the app controls this. The change comes through [`UploadTray::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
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

    /// Tries the upload of a failed file again, by its id.
    pub fn on_retry(mut self, retry: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.retry = Some(Rc::new(retry));
        self
    }

    /// Stops an upload in progress, by its id.
    pub fn on_cancel(mut self, cancel: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.cancel = Some(Rc::new(cancel));
        self
    }

    /// Removes the tray. The button for this shows when no upload is in progress.
    pub fn on_clear(mut self, clear: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.clear = Some(Rc::new(clear));
        self
    }
}

fn line(upload: Upload, first: bool, retry: &Told, cancel: &Told, t: &Tokens, cx: &App) -> impl IntoElement + use<> {
    let quiet = t.color("muted-foreground");
    let (ink, below) = match &upload.state {
        UploadState::Uploading(_) => {
            let sent = file_size(upload.sent().round() as u64, cx);
            (quiet, format!("{sent} / {}", file_size(upload.size, cx)).into())
        }
        UploadState::Failed(why) if !why.is_empty() => (t.color("critical-ink"), why.clone()),
        UploadState::Failed(_) => (t.color("critical-ink"), file_size(upload.size, cx).into()),
        UploadState::Done => (quiet, SharedString::from(file_size(upload.size, cx))),
    };
    let share = match upload.state {
        UploadState::Uploading(share) => Some(share),
        _ => None,
    };
    let failed = matches!(upload.state, UploadState::Failed(_));
    let good = t.color("good-ink");
    let id = upload.id.clone();
    let stop = cancel.clone().filter(|_| share.is_some()).map(|cancel| {
        let name = format!("{} {}", word(cx, "uploadTray.cancel"), upload.name);
        let id = id.clone();
        IconButton::new("cancel", icons::X, name)
            .tooltip(word(cx, "uploadTray.cancel"))
            .size(ControlSize::Xs)
            .on_click(move |_, window, cx| cancel(&id, window, cx))
    });
    let again = retry.clone().filter(|_| failed).map(|retry| {
        let words = word(cx, "uploadTray.retry");
        let name = format!("{words} {}", upload.name);
        let id = id.clone();
        Button::new("retry", words)
            .named(name)
            .ghost()
            .size(ControlSize::Xs)
            .icon(icons::ROTATE_CW)
            .on_click(move |_, window, cx| retry(&id, window, cx))
    });
    let bar = share.map(|share| {
        div()
            .id("bar")
            .role(Role::ProgressIndicator)
            .aria_label(upload.name.clone())
            .aria_value(percent(share, cx))
            .aria_numeric_value((share * 100.0).round())
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .h(px(4.0))
            .w_full()
            .rounded_full()
            .bg(t.color("muted"))
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .w(relative(share as f32))
                    .bg(t.color("primary")),
            )
    });
    col()
        .id(id)
        .role(Role::ListItem)
        .aria_label(upload.name.clone())
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(10.0))
        .when(!first, |line| line.border_t_1().border_color(t.color("border")))
        .child(
            row()
                .min_w_0()
                .gap(px(8.0))
                .text_role(t, TextRole::Sm)
                .child(div().flex_1().min_w_0().truncate().child(upload.name))
                .children(share.map(|share| {
                    div()
                        .flex_none()
                        .text_role(t, TextRole::Help)
                        .tabular()
                        .text_color(quiet)
                        .child(percent(share, cx))
                }))
                .when(upload.state == UploadState::Done, |line| {
                    line.child(
                        row()
                            .flex_none()
                            .gap(px(4.0))
                            .text_role(t, TextRole::Help)
                            .text_color(good)
                            .child(icons::CHECK.size(px(14.0)))
                            .child(word(cx, "uploadTray.done")),
                    )
                })
                .children(again)
                .children(stop),
        )
        .children(bar)
        .child(
            row()
                .min_w_0()
                .gap(px(6.0))
                .text_role(t, TextRole::Help)
                .tabular()
                .text_color(ink)
                .when(failed, |line| line.child(icons::CIRCLE_ALERT.size(px(14.0))))
                .child(div().min_w_0().truncate().child(below)),
        )
}

impl RenderOnce for UploadTray {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        window.with_id(id, |window| self.draw(window, cx))
    }
}

impl UploadTray {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let first = self.default_open;
        let kept = window.use_keyed_state("open", cx, |_, _| first);
        let open = self.open.unwrap_or(*kept.read(cx));
        let count = |state: fn(&UploadState) -> bool| self.uploads.iter().filter(|one| state(&one.state)).count();
        let going = count(|state| matches!(state, UploadState::Uploading(_)));
        let failed = count(|state| matches!(state, UploadState::Failed(_)));
        let done = self.uploads.len() - going - failed;
        let title = match going {
            0 => {
                let args = [("done", done.into()), ("failed", failed.into())];
                phrase(cx, "uploadTray.finished", &args)
            }
            _ => phrase(cx, "uploadTray.uploading", &[("count", going.into())]),
        };
        let (icon, ink) = match (going, failed) {
            (0, 0) => (icons::CHECK, "good-ink"),
            (0, _) => (icons::CIRCLE_ALERT, "critical-ink"),
            _ => (icons::CLOUD_UPLOAD, "primary-ink"),
        };
        let held = self.open.is_some();
        let change = self.change;
        let (turned, turn) = match open {
            true => (icons::CHEVRON_DOWN, "uploadTray.fold"),
            false => (icons::CHEVRON_UP, "uploadTray.unfold"),
        };
        let fold = IconButton::new("fold", turned, word(cx, turn))
            .menu(open)
            .on_click(move |_, window, cx| {
                if !held {
                    kept.update(cx, |kept, cx| {
                        *kept = !open;
                        cx.notify();
                    });
                }
                if let Some(change) = &change {
                    change(&!open, window, cx);
                }
            });
        let close = self.clear.filter(|_| going == 0).map(|clear| {
            IconButton::new("close", icons::X, word(cx, "uploadTray.close"))
                .on_click(move |_, window, cx| clear(window, cx))
        });
        let head = row()
            .flex_none()
            .h(px(40.0))
            .gap(px(4.0))
            .pl(px(12.0))
            .pr(px(6.0))
            .child(icon.size(px(16.0)).ink(t.color(ink)))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(title.clone())
                    .ml(px(4.0))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::Sm)
                    .weight(&t, Weight::Medium)
                    .child(title.clone()),
            )
            .child(fold)
            .children(close);
        let all: f64 = self.uploads.iter().map(|one| one.size as f64).sum();
        let sent: f64 = self.uploads.iter().map(Upload::sent).sum();
        let share = if all > 0.0 { (sent / all) as f32 } else { 0.0 };
        let border = t.color("border");
        let line_under = match going {
            0 => div().when(open, |line| line.h(px(1.0)).bg(border)),
            _ => div()
                .h(px(2.0))
                .bg(t.color("muted"))
                .child(div().h_full().w(relative(share)).bg(t.color("primary"))),
        };
        // said once all is over: a count on its way down would talk over the page
        let over = if going == 0 {
            title.clone()
        } else {
            SharedString::default()
        };
        let most = px(384.0).min(window.viewport_size().height * 0.5);
        let mut lines = Vec::new();
        if open {
            for (at, upload) in self.uploads.into_iter().enumerate() {
                lines.push(line(upload, at == 0, &self.retry, &self.cancel, &t, cx).into_any_element());
            }
        }
        let list = open.then(|| {
            let list = scroll_area("files", window, cx, |area| area.children(lines));
            list.max_h(most)
        });
        col()
            .id("tray")
            .role(Role::Region)
            .aria_label(title)
            .w(px(320.0))
            .max_w_full()
            .overflow_hidden()
            .rounded(t.radius("surface"))
            .border_1()
            .border_color(t.color("border-strong"))
            .bg(t.color("popover"))
            .text_color(t.color("popover-foreground"))
            .elevation(&t, "pop")
            .child(head)
            .child(line_under)
            .children(list)
            .child(spoken("over", over).changes())
    }
}
