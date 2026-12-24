//! What stands around every app's pages: its address, its settings, the question before the demo
//! data is put back, and the palette's and the account menu's shared entries.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, ClickEvent, Context, Entity, SharedString, WeakEntity, Window, prelude::*};
use sokkel_gpui::{
    AccountMenu, Appearance, Button, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, InputEvent, InputState,
    PaletteCommand, PaletteGroup, RailFoot, Setting, SettingsDialog, SettingsGroup, SettingsSection, StatusLine,
    StatusTone, ThemePicker, appearance_commands, icons, set_appearance,
};

use crate::Demo;
use crate::backend::{Answer, Changes, LATENCY, Saving};

/// The settings' section of the look, by the id the account menu opens it under.
const APPEARANCE: &str = "appearance";

pub struct Frame {
    /// The address, split at its slashes.
    pub path: Vec<String>,
    /// The settings' section, while they are open over the page.
    pub settings: Option<SharedString>,
    pub settings_search: Entity<InputState>,
    /// The question before a reset stands.
    pub resetting: bool,
    /// The list of keys shows.
    pub shortcuts: bool,
    pub rail_collapsed: bool,
    first: &'static str,
    changes: Changes,
}

impl Frame {
    /// `first` is the section the settings open at.
    pub fn new<V: Demo>(first: &'static str, window: &mut Window, cx: &mut Context<V>) -> Self {
        Self {
            path: Vec::new(),
            settings: None,
            settings_search: Self::input(window, cx),
            resetting: false,
            shortcuts: false,
            rail_collapsed: false,
            first,
            changes: Changes::default(),
        }
    }

    /// An input the app hears, so it draws again as its words change.
    pub fn input<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        input
    }

    /// The page the address names; empty at the app's first.
    pub fn page(&self) -> &str {
        self.path.first().map_or("", String::as_str)
    }

    pub fn go(&mut self, path: &str) {
        let mut parts = path.split('/').filter(|part| !part.is_empty()).map(str::to_owned);
        let first = parts.next();
        if first.as_deref() == Some("settings") {
            self.settings = Some(parts.next().map_or(self.first.into(), Into::into));
            return;
        }
        self.path = first.into_iter().chain(parts).collect();
        self.settings = None;
    }

    /// Follows a change of the backend until it is saved, or says why it was refused:
    /// `self.frame.follow(self.tasks.remove(id), cx)`.
    pub fn follow<T, V: Demo>(&mut self, answer: Answer<T>, cx: &mut Context<V>) -> Option<T> {
        let (answer, refusal) = match answer {
            Ok(answer) => (Some(answer), None),
            Err(why) => (None, Some(why)),
        };
        self.changes.sent();
        cx.spawn(async move |app, cx| {
            let wait = Duration::from_millis(LATENCY);
            cx.background_executor().timer(wait).await;
            app.update(cx, |app, cx| {
                app.frame_mut().changes.answered(refusal);
                cx.notify();
            })
            .ok();
        })
        .detach();
        answer
    }

    pub fn saving(&self) -> &Saving {
        &self.changes.saving
    }
}

/// What a part's handler reaches the app with.
pub struct Hand<V>(WeakEntity<V>);

impl<V> Clone for Hand<V> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<V: Demo> Hand<V> {
    pub fn new(cx: &Context<V>) -> Self {
        Self(cx.weak_entity())
    }

    pub fn act(
        &self,
        act: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
        let (app, act) = (self.0.clone(), Rc::new(act));
        move |window, cx| {
            let changed = app.update(cx, |app, cx| {
                act(app, window, cx);
                cx.notify();
            });
            changed.ok();
        }
    }

    pub fn press(
        &self,
        act: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let act = self.act(act);
        move |_, window, cx| act(window, cx)
    }

    /// Reads something off the app where only the handler's room is at hand, as in a search.
    pub fn read<T>(&self, cx: &App, read: impl FnOnce(&V) -> T) -> Option<T> {
        self.0.upgrade().map(|app| read(app.read(cx)))
    }

    /// Goes to an address of the app.
    pub fn go(&self, path: impl Into<String>) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
        let path = path.into();
        self.act(move |app, _, _| app.go(&path))
    }

    /// Hears a value a part gives.
    pub fn hear<T: ToOwned + ?Sized>(
        &self,
        hear: impl Fn(&mut V, &T, &mut Window, &mut Context<V>) + 'static,
    ) -> impl Fn(&T, &mut Window, &mut App) + 'static
    where
        T::Owned: 'static,
    {
        let app = self.0.clone();
        move |value, window, cx| {
            let changed = app.update(cx, |app, cx| {
                hear(app, value, window, cx);
                cx.notify();
            });
            changed.ok();
        }
    }
}

/// The palette groups an app lists after its own: the look, and putting the demo data back.
pub fn demo_commands<V: Demo>(hand: &Hand<V>, cx: &App) -> Vec<PaletteGroup> {
    let look = appearance_commands(V::THEMES, cx);
    let ask = hand.act(|app, _, _| app.frame_mut().resetting = true);
    let reset = PaletteCommand::new("demo-reset", "Reset demo data", ask).icon(icons::ROTATE_CCW);
    look.into_iter()
        .map(|group| group.rank(20))
        .chain([PaletteGroup::new("Demo", [reset]).rank(30)])
        .collect()
}

/// The account at the rail's foot, its settings and its look opening the app's settings.
pub fn account_menu<V: Demo>(room: RailFoot, name: impl Into<SharedString>, hand: &Hand<V>) -> AccountMenu {
    AccountMenu::new("account", room, name)
        .location("tidevann.example.org")
        .on_settings(hand.go("settings"))
        .on_appearance(hand.go(format!("settings/{APPEARANCE}")))
}

/// The settings' section of the look.
pub fn appearance_section<V: Demo>(cx: &App) -> SettingsSection {
    let look = ThemePicker::new("look").themes(V::THEMES.iter().copied()).system();
    SettingsSection::new(APPEARANCE, "Appearance", look.settings(cx)).icon(icons::PALETTE)
}

/// The settings' section that puts the demo data back; `puts_back` says what that is.
pub fn demo_section<V: Demo>(puts_back: &'static str, hand: &Hand<V>) -> SettingsSection {
    let reset = Button::new("reset", "Reset")
        .size(ControlSize::Sm)
        .outline()
        .on_click(hand.press(|app, _, _| app.frame_mut().resetting = true));
    let setting = Setting::new("Reset demo data", reset).description(puts_back);
    SettingsSection::new("demo", "Demo data", [setting])
        .icon(icons::DATABASE)
        .no_reset()
}

/// The settings over the page, open at `section`.
pub fn settings_dialog<V: Demo>(
    frame: &Frame,
    section: SharedString,
    groups: impl IntoIterator<Item = SettingsGroup>,
    hand: &Hand<V>,
) -> SettingsDialog {
    let resets = hand.hear(|app, section: &Option<SharedString>, _, cx| match section.as_deref() {
        Some(APPEARANCE) => set_appearance(Appearance::default(), cx),
        Some(section) => app.reset_section(section, cx),
        None => {}
    });
    SettingsDialog::new("settings", groups)
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.frame_mut().settings = None))
        .value(section)
        .on_change(hand.hear(|app, to: &SharedString, _, _| app.frame_mut().settings = Some(to.clone())))
        .search(&frame.settings_search)
        .on_reset(resets)
}

/// The question before the demo data is put back, while it stands. Draw it over everything else.
pub fn reset_question<V: Demo>(frame: &Frame, hand: &Hand<V>) -> Option<ConfirmDialog> {
    frame.resetting.then(|| {
        let reset = hand.press(|app, window, cx| app.reset(window, cx));
        let confirm = DialogConfirm::new("Reset", reset).destructive();
        ConfirmDialog::new("reset-demo", "Reset the demo data?", confirm)
            .detail("Everything changed since the demo started is put back.")
            .on_close(hand.hear(|app, _: &DialogClose, _, _| app.frame_mut().resetting = false))
    })
}

/// The status line's words for where the changes stand.
pub fn saving_line(frame: &Frame) -> StatusLine {
    let line = StatusLine::new();
    match frame.saving() {
        Saving::Saved => line.note("All changes saved"),
        Saving::Saving => line.note("Saving").live(),
        Saving::Failed(why) => line.note(format!("Not saved: {why}")).tone(StatusTone::Error),
    }
}
