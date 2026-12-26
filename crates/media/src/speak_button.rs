//! A button that reads a text aloud.

use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, prelude::*};
use sokkel_gpui::{Button, IconButton, Tooltip, icons, tokens, word};

/// The state of the speech.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpeakState {
    #[default]
    Idle,
    /// The sound loads or is made.
    Loading,
    Playing,
    Failed,
}

/// The request from a press on a [`SpeakButton`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeakPress {
    /// Speak the text. Load its sound, or play a sound that the app kept. After a failure, load it
    /// again.
    Speak,
    /// Stop the sound, and go back to its start.
    Stop,
    /// Stop the load.
    Cancel,
}

impl SpeakState {
    fn press(self) -> SpeakPress {
        match self {
            Self::Idle | Self::Failed => SpeakPress::Speak,
            Self::Playing => SpeakPress::Stop,
            Self::Loading => SpeakPress::Cancel,
        }
    }
}

type Heard = Rc<dyn Fn(&SpeakPress, &mut Window, &mut App)>;

/// An icon button for a bar that shows at the pointer, or a button with words for a row of actions.
/// The app has the sound and plays it, and stops its other sounds.
#[derive(IntoElement)]
pub struct SpeakButton {
    id: ElementId,
    state: SpeakState,
    labeled: bool,
    speak: Option<SharedString>,
    press: Option<Heard>,
}

impl SpeakButton {
    pub fn new(id: impl Into<ElementId>, state: SpeakState) -> Self {
        Self {
            id: id.into(),
            state,
            labeled: false,
            speak: None,
            press: None,
        }
    }

    /// Shows the words of the button.
    pub fn labeled(mut self) -> Self {
        self.labeled = true;
        self
    }

    /// The name of the button before it plays, in place of the word from the catalog.
    pub fn speak(mut self, words: impl Into<SharedString>) -> Self {
        self.speak = Some(words.into());
        self
    }

    pub fn on_press(mut self, press: impl Fn(&SpeakPress, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }
}

impl RenderOnce for SpeakButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let speak = self.speak.unwrap_or_else(|| word(cx, "speakButton.speak"));
        let failed = word(cx, "speakButton.failed");
        let state = self.state;
        let (icon, name, text) = match state {
            SpeakState::Idle => (icons::VOLUME_2, speak.clone(), speak),
            SpeakState::Loading => (icons::LOADER_CIRCLE, word(cx, "speakButton.loading"), speak),
            SpeakState::Playing => {
                let stop = word(cx, "speakButton.stop");
                (icons::SQUARE.filled(), stop.clone(), stop)
            }
            SpeakState::Failed => (icons::CIRCLE_ALERT, failed.clone(), word(cx, "speakButton.retry")),
        };
        let (loading, ink) = (
            state == SpeakState::Loading,
            (state == SpeakState::Failed).then(|| t.color("critical-ink")),
        );
        let press = move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            if let Some(press) = &self.press {
                press(&state.press(), window, cx);
            }
        };
        if !self.labeled {
            return IconButton::new(self.id, icon, name)
                .ink(ink)
                .turning(loading)
                .on_click(press)
                .into_any_element();
        }
        Button::new(self.id, text)
            .named(name)
            .ghost()
            .icon(icon)
            .icon_ink(ink)
            .turning(loading)
            .when(state == SpeakState::Failed, |b| b.tooltip(Tooltip::new(failed)))
            .on_click(press)
            .into_any_element()
    }
}
