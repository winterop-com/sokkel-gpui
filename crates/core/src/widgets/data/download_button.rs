//! Download button (sokkel-ui `DownloadButton`): downloads something that stays on the computer, and shows the
//! progress.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FocusHandle, SharedString, Subscription, Task, Window, prelude::*,
    px,
};

use crate::numbers::percent;
use crate::widgets::button::Click;
use crate::{
    Button, ButtonVariant, ControlSize, Icon, IconButton, TextExt, Tokens, Tooltip, icons, phrase, progress_ring, row,
    spinner, spoken, tokens, word,
};

/// How long a first press to remove waits for the second.
const ARMED_FOR: Duration = Duration::from_secs(4);

/// The progress of a download.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DownloadProgress {
    /// The number of completed parts, and the number of all parts.
    Parts { count: usize, total: usize },
    /// A share from 0 to 1.
    Share(f32),
    /// In progress, but the size is not known.
    Unknown,
}

impl DownloadProgress {
    fn share(self) -> Option<f32> {
        match self {
            Self::Parts { total: 0, .. } => Some(0.0),
            Self::Parts { count, total } => Some(count as f32 / total as f32),
            Self::Share(share) => Some(share),
            Self::Unknown => None,
        }
    }

    fn said(self, cx: &App) -> SharedString {
        match self {
            Self::Parts { count, total } => phrase(
                cx,
                "downloadButton.progress",
                &[("count", count.into()), ("total", total.into())],
            ),
            // the ends are 0 and 100% only where nothing or everything is there
            Self::Share(share) if share > 0.0 && share < 0.01 => "<1%".into(),
            Self::Share(share) if share > 0.99 && share < 1.0 => ">99%".into(),
            Self::Share(share) => percent(f64::from(share.clamp(0.0, 1.0)), cx).into(),
            Self::Unknown => word(cx, "downloadButton.running"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DownloadState {
    #[default]
    Idle,
    Running(DownloadProgress),
    /// Stopped by the user. The value is the progress at that time.
    Paused(DownloadProgress),
    Kept,
}

/// The first press on a kept copy arms it; the second removes it.
struct Armed {
    on: bool,
    focus: FocusHandle,
    _off: Option<Task<()>>,
    _left: Subscription,
}

impl Armed {
    fn set(&mut self, on: bool, cx: &mut Context<Self>) {
        self.on = on;
        self._off = on.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ARMED_FOR).await;
                this.update(cx, |armed, cx| armed.set(false, cx)).ok();
            })
        });
        cx.notify();
    }
}

/// Where the icon stands alone.
#[derive(Clone, Copy, PartialEq)]
enum Compact {
    Never,
    OnPhone,
    Always,
}

/// The button of a download. The app controls the state:
///
/// - When it is idle, a press starts the download.
/// - While it runs, it fills a ring beside the progress.
/// - When the copy is kept, it shows this with a check. A press opens the copy, and another button removes it on a
///   second press.
#[derive(IntoElement)]
pub struct DownloadButton {
    id: ElementId,
    state: DownloadState,
    variant: ButtonVariant,
    size: ControlSize,
    words: (Option<SharedString>, Option<SharedString>),
    share_words: Option<SharedString>,
    kept_detail: Option<SharedString>,
    error: Option<SharedString>,
    compact: Compact,
    download: Option<Click>,
    cancel: Option<Click>,
    pause: Option<Click>,
    resume: Option<Click>,
    open: Option<Click>,
    remove: Option<Click>,
}

macro_rules! presses {
    ($($(#[$doc:meta])* $name:ident => $field:ident,)*) => {$(
        $(#[$doc])*
        pub fn $name(mut self, act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
            self.$field = Some(Rc::new(act));
            self
        }
    )*};
}

impl DownloadButton {
    pub fn new(id: impl Into<ElementId>, state: DownloadState) -> Self {
        Self {
            id: id.into(),
            state,
            variant: ButtonVariant::Outline,
            size: ControlSize::default(),
            words: (None, None),
            share_words: None,
            kept_detail: None,
            error: None,
            compact: Compact::Never,
            download: None,
            cancel: None,
            pause: None,
            resume: None,
            open: None,
            remove: None,
        }
    }

    presses! {
        on_download => download,
        /// Gives a download on its way, or held, a button that stops it.
        on_cancel => cancel,
        /// Offers a pause; the app then holds it as [`DownloadState::Paused`].
        on_pause => pause,
        on_resume => resume,
        /// Shows the kept copy; without it a press downloads again.
        on_open => open,
        /// Removes the kept copy, at the second press.
        on_remove => remove,
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// The words in place of Download and Kept, such as Export and Exported.
    pub fn words(mut self, download: impl Into<SharedString>, kept: impl Into<SharedString>) -> Self {
        self.words = (Some(download.into()), Some(kept.into()));
        self
    }

    /// The words in place of the progress, such as Queued for a download that waits.
    pub fn share_words(mut self, words: impl Into<SharedString>) -> Self {
        self.share_words = Some(words.into());
        self
    }

    /// Facts about the copy, shown on hover: its size or its place.
    pub fn kept_detail(mut self, detail: impl Into<Option<SharedString>>) -> Self {
        self.kept_detail = detail.into();
        self
    }

    /// Why the last download failed, shown on hover of the idle button.
    pub fn error(mut self, error: impl Into<Option<SharedString>>) -> Self {
        self.error = error.into();
        self
    }

    /// Shows only the icon. A screen reader still reads the words. A download in progress still shows its progress.
    pub fn compact(mut self) -> Self {
        self.compact = Compact::Always;
        self
    }

    /// Uses [`Self::compact`] on a phone, where the row has less space.
    pub fn compact_on_phone(mut self) -> Self {
        self.compact = Compact::OnPhone;
        self
    }

    fn alone(&self, t: &Tokens) -> bool {
        self.compact == Compact::Always || self.compact == Compact::OnPhone && t.phone
    }

    /// How far it is, in the frame of the button it stands in for, and what can be done meanwhile.
    fn under_way(self, progress: DownloadProgress, paused: bool, t: &Tokens, cx: &mut App) -> AnyElement {
        let said = match (&self.share_words, paused) {
            (_, true) => word(cx, "downloadButton.paused"),
            (Some(words), false) => words.clone(),
            (None, false) => progress.said(cx),
        };
        let side = self.size.icon();
        let mark = match progress.share() {
            Some(share) => progress_ring(share, side, t).into_any_element(),
            None => spinner("ring", side).into_any_element(),
        };
        let face = row()
            .flex_none()
            .h(self.size.height(t))
            .px(px(10.0))
            .gap(px(6.0))
            .rounded(self.size.radius(t))
            .text_role(t, self.size.words())
            .tabular()
            .when(self.variant == ButtonVariant::Outline, |el| {
                el.border_1().border_color(t.color("input")).bg(t.color("card"))
            })
            .child(mark)
            .child(spoken("said", said.clone()).around(said));
        let act = |id: &'static str, icon: Icon, name: &str, act: Click| {
            IconButton::new(id, icon, word(cx, name))
                .size(self.size)
                .on_click(move |event, window, cx| act(event, window, cx))
        };
        let held = match paused {
            true => self
                .resume
                .map(|go| act("resume", icons::PLAY, "downloadButton.resume", go)),
            false => self
                .pause
                .map(|stop| act("pause", icons::PAUSE, "downloadButton.pause", stop)),
        };
        let cancel = self
            .cancel
            .map(|stop| act("cancel", icons::X, "downloadButton.cancel", stop));
        row()
            .id(self.id)
            .flex_none()
            .gap(px(2.0))
            .child(face)
            .children(held)
            .children(cancel)
            .into_any_element()
    }

    fn kept(self, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let alone = self.alone(t);
        let label = self.words.1.unwrap_or_else(|| word(cx, "downloadButton.kept"));
        let button = |label| {
            Button::new(self.id.clone(), label)
                .square(alone)
                .ghost()
                .size(self.size)
                .icon(icons::CHECK)
        };
        let good = t.color("good-ink");
        let detail = self.kept_detail.map(Tooltip::new);
        let Some(remove) = self.remove else {
            let press = self.open.or(self.download);
            return button(label)
                .icon_ink(good)
                .when_some(detail, |button, detail| button.tooltip(detail))
                .when_some(press, |button, press| {
                    button.on_click(move |event, window, cx| press(event, window, cx))
                })
                .into_any_element();
        };
        let armed = window.use_keyed_state((self.id.clone(), "armed"), cx, |window, cx| {
            let focus = cx.focus_handle();
            let this = cx.weak_entity();
            let left = window.on_focus_out(&focus, cx, move |_, _, cx| {
                this.update(cx, |armed: &mut Armed, cx| armed.set(false, cx)).ok();
            });
            Armed {
                on: false,
                focus,
                _off: None,
                _left: left,
            }
        });
        let (on, focus) = (armed.read(cx).on, armed.read(cx).focus.clone());
        let (label, name) = match on {
            true => (word(cx, "downloadButton.remove"), "downloadButton.removeArmedLabel"),
            false => (label, "downloadButton.removeLabel"),
        };
        let name = word(cx, name);
        let tip = if on { Some(Tooltip::new(name.clone())) } else { detail };
        button(label)
            .named(name)
            .focus(focus)
            .map(|button| match on {
                true => button.ink(t.color("critical-ink")),
                false => button.icon_ink(good),
            })
            .when_some(tip, |button, tip| button.tooltip(tip))
            .on_click(move |event, window, cx| {
                armed.update(cx, |armed, cx| armed.set(!on, cx));
                if on {
                    remove(event, window, cx);
                }
            })
            .into_any_element()
    }
}

impl RenderOnce for DownloadButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        match self.state {
            DownloadState::Running(progress) => self.under_way(progress, false, &t, cx),
            DownloadState::Paused(progress) => self.under_way(progress, true, &t, cx),
            DownloadState::Kept => self.kept(&t, window, cx),
            DownloadState::Idle => {
                let alone = self.alone(&t);
                let label = self.words.0.unwrap_or_else(|| word(cx, "downloadButton.download"));
                let failed = self.error.is_some();
                Button::new(self.id, label)
                    .square(alone)
                    .variant(self.variant)
                    .size(self.size)
                    .icon(icons::DOWNLOAD)
                    .when(failed, |button| button.icon_ink(t.color("critical-ink")))
                    .when_some(self.error, |button, error| button.tooltip(Tooltip::new(error)))
                    .when_some(self.download, |button, download| {
                        button.on_click(move |event, window, cx| download(event, window, cx))
                    })
                    .into_any_element()
            }
        }
    }
}
