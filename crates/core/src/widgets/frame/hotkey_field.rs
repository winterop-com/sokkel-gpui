//! Hotkey field (sokkel-design `parts/hotkey-field`): the keys for an action, which the user records with a press. The
//! field only records and shows the keys. The app decides whether the keys are available.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Context, ElementId, Entity, FocusHandle, KeystrokeEvent, Modifiers, ModifiersChangedEvent,
    SharedString, Subscription, Window, div, prelude::*, px,
};

use super::{KeyCaps, key_name, pressable};
use crate::{
    Button, ControlSize, IconButton, PaintExt, TextExt, TextRole, Tooltip, col, focus_outline, icons, phrase, probe,
    prose, ring, row, spoken, tokens, word,
};

/// A press, in the form that a [`HotkeyField`] gives it.
///
/// gpui does not tell where on the keyboard the key is. If an app registers keys by their position, it must ask the
/// platform inside `on_record`, during the press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub modifiers: Modifiers,
    /// The name of the key in the layout of the keyboard: `a`, `\u{f8}`, `space`, `f5`.
    pub key: SharedString,
}

impl KeyPress {
    /// The names of the keys as the keyboard of this platform writes them, one for each cap.
    pub fn names(&self, cx: &App) -> Vec<SharedString> {
        let mac = cx.platform_info().is_mac();
        let mut names = held_names(&self.modifiers, mac);
        names.push(key_name(&self.key, mac));
        names
    }
}

fn held_names(held: &Modifiers, mac: bool) -> Vec<SharedString> {
    let names = if mac {
        ["\u{2303}", "\u{2325}", "\u{21e7}", "\u{2318}"]
    } else {
        ["Ctrl", "Alt", "Shift", if cfg!(windows) { "Win" } else { "Super" }]
    };
    [held.control, held.alt, held.shift, held.platform]
        .into_iter()
        .zip(names)
        .filter(|(held, _)| *held)
        .map(|(_, name)| name.into())
        .collect()
}

type Record = Rc<dyn Fn(&KeyPress, &mut Window, &mut App) -> Result<(), SharedString>>;
type Recording = Rc<dyn Fn(&bool, &mut App)>;
type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct HotkeyField {
    id: ElementId,
    label: SharedString,
    prompt: SharedString,
    value: Vec<SharedString>,
    record: Option<Record>,
    recording: Option<Recording>,
    at_start: bool,
    clear: Option<Click>,
    default: Option<(Vec<SharedString>, Click)>,
    error: Option<SharedString>,
    reason: Option<SharedString>,
}

impl HotkeyField {
    /// `label` is the name for a screen reader. `prompt` shows while the field has no keys and while it records: "Press
    /// the keys".
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, prompt: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            prompt: prompt.into(),
            value: Vec::new(),
            record: None,
            recording: None,
            at_start: false,
            clear: None,
            default: None,
            error: None,
            reason: None,
        }
    }

    /// The names of the keys in the field, one for each cap, as [`KeyPress::names`] gives them.
    pub fn value(mut self, names: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.value = names.into_iter().map(Into::into).collect();
        self
    }

    /// Called with each press while the field records, except a plain Escape. This includes a letter alone and Tab.
    /// `Ok` ends the recording. An error shows, and the recording continues.
    pub fn on_record(
        mut self,
        record: impl Fn(&KeyPress, &mut Window, &mut App) -> Result<(), SharedString> + 'static,
    ) -> Self {
        self.record = Some(Rc::new(record));
        self
    }

    /// Called when the recording starts and when it ends, for any reason. Keys that the app has registered for all
    /// programs do not reach the field, so the app must release them during the recording. The function gets no window,
    /// because the recording also ends when its window closes.
    pub fn on_recording(mut self, recording: impl Fn(&bool, &mut App) + 'static) -> Self {
        self.recording = Some(Rc::new(recording));
        self
    }

    /// Starts to record when the field first shows, and moves the focus to it, as for a hotkey that the user added a
    /// moment ago. This occurs only one time, and not in a window behind another program.
    pub fn record_at_start(mut self) -> Self {
        self.at_start = true;
        self
    }

    /// Adds a button that removes the keys.
    pub fn on_clear(mut self, clear: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.clear = Some(Rc::new(clear));
        self
    }

    /// Adds a button that sets these default keys again. It shows while the field has other keys.
    pub fn default_keys(
        mut self,
        names: impl IntoIterator<Item = impl Into<SharedString>>,
        back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.default = Some((names.into_iter().map(Into::into).collect(), Rc::new(back)));
        self
    }

    /// Why the keys in the field are not available, such as that the system refused them.
    pub fn error(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.error = words.into();
        self
    }

    /// Why the user cannot change the field. This disables the field.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }
}

struct Recorder {
    /// Every key of the window, while it records.
    keys: Option<Subscription>,
    held: Modifiers,
    refused: Option<SharedString>,
    record: Option<Record>,
    recording: Option<Recording>,
    /// Not drawn yet.
    fresh: bool,
    _ends: [Subscription; 3],
}

impl Recorder {
    fn new(handle: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let blurred = cx.on_blur(handle, window, |own, _, cx| own.stop(cx));
        let behind = cx.observe_window_activation(window, |own, window, cx| {
            if !window.is_window_active() {
                own.stop(cx);
            }
        });
        let gone = cx.on_release(|own, cx| own.end(cx));
        Self {
            keys: None,
            held: Modifiers::default(),
            refused: None,
            record: None,
            recording: None,
            fresh: true,
            _ends: [blurred, behind, gone],
        }
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (own, this) = (window.window_handle(), cx.weak_entity());
        self.refused = None;
        self.held = window.modifiers();
        self.keys = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if let Some(this) = this.upgrade().filter(|_| window.window_handle() == own) {
                hear(&this, event, window, cx);
            }
        }));
        cx.notify();
        if let Some(told) = self.recording.clone() {
            cx.defer(move |cx| told(&true, cx));
        }
    }

    fn end(&mut self, cx: &mut App) {
        self.refused = None;
        if self.keys.take().is_some()
            && let Some(told) = self.recording.clone()
        {
            cx.defer(move |cx| told(&false, cx));
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.end(cx);
        cx.notify();
    }
}

fn hear(own: &Entity<Recorder>, event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
    if own.read(cx).keys.is_none() {
        return;
    }
    cx.stop_propagation();
    let stroke = &event.keystroke;
    if stroke.key == "escape" && !stroke.modifiers.modified() {
        return own.update(cx, |own, cx| own.stop(cx));
    }
    let press = KeyPress {
        modifiers: stroke.modifiers,
        key: stroke.key.clone().into(),
    };
    let answer = match own.read(cx).record.clone() {
        Some(record) => record(&press, window, cx),
        None => Ok(()),
    };
    own.update(cx, |own, cx| match answer {
        Ok(()) => own.stop(cx),
        Err(why) => {
            own.refused = Some(why);
            cx.notify();
        }
    });
}

impl RenderOnce for HotkeyField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shut = self.reason.is_some();
        let (face, focus) = pressable(self.id.clone(), self.label, window, cx);
        let handle = focus.handle.clone();
        let own = window.use_keyed_state((self.id.clone(), "recorder"), cx, |window, cx| {
            Recorder::new(&handle, window, cx)
        });
        let (recording, held, refused) = own.update(cx, |own, cx| {
            own.record = self.record;
            own.recording = self.recording;
            if shut && own.keys.is_some() {
                own.stop(cx);
            }
            (own.keys.is_some(), own.held, own.refused.clone())
        });
        let fresh = own.update(cx, |own, _| std::mem::take(&mut own.fresh));
        if fresh && self.at_start && !shut && window.is_window_active() {
            let (own, handle) = (own.clone(), handle.clone());
            window.defer(cx, move |window, cx| {
                window.focus(&handle, cx);
                own.update(cx, |own, cx| own.start(window, cx));
            });
        }
        let error = refused.or(self.error);
        let paint = |state: &str, piece: &str| t.paint(&format!("hotkey-field.base.{state}.{piece}"));
        let look = match (recording, error.is_some()) {
            (_, true) => paint("invalid", "field"),
            (true, _) => paint("recording", "field"),
            _ => paint("rest", "field"),
        };
        let shown = if recording {
            held_names(&held, cx.platform_info().is_mac())
        } else {
            self.value.clone()
        };
        let height = t.target(ControlSize::Md.height(&t));
        let clear = self.clear.filter(|_| !recording && !shut && !self.value.is_empty());
        let radius = t.radius("control");
        let (pressed, moved) = (own.clone(), own.clone());
        let field = face
            .flex()
            .items_center()
            .h(height)
            .min_w(px(160.0))
            .pl(px(8.0))
            .pr(px(if clear.is_some() { 36.0 } else { 8.0 }))
            .border_1()
            .rounded(radius)
            .paint(look)
            .aria_selected(recording)
            .when(shut, |f| f.opacity(t.number("disabled-opacity")).cursor_not_allowed())
            .when(!shut && !recording, |f| f.hover(|f| f.paint(paint("hover", "field"))))
            .when(!shut, |f| {
                f.on_click(move |_, window, cx| {
                    pressed.update(cx, |own, cx| match own.keys.is_some() {
                        true => own.stop(cx),
                        false => own.start(window, cx),
                    })
                })
                .on_modifiers_changed(move |event: &ModifiersChangedEvent, _, cx| {
                    moved.update(cx, |own, cx| {
                        own.held = event.modifiers;
                        cx.notify();
                    })
                })
            })
            .child(if shown.is_empty() {
                div()
                    .truncate()
                    .text_role(&t, TextRole::Body)
                    .paint(paint("rest", "prompt"))
                    .child(self.prompt)
                    .into_any_element()
            } else {
                KeyCaps::new(shown).into_any_element()
            })
            .when(focus.visible && !recording, |f| {
                f.child(ring(focus_outline(&t), radius, px(1.0)))
            });
        let field = match self.reason {
            Some(reason) => Tooltip::new(reason)
                .tap()
                .on((self.id.clone(), "why"), focus.visible, field, window, cx)
                .into_any_element(),
            None => field.into_any_element(),
        };
        let clear = clear.map(|clear| {
            // over the field, which would record at the same press
            div()
                .occlude()
                .absolute()
                .right(px(4.0))
                .top_0()
                .h(height)
                .flex()
                .items_center()
                .child(
                    IconButton::new((self.id.clone(), "clear"), icons::X, word(cx, "timeField.clear"))
                        .size(ControlSize::Xs)
                        .on_click(move |event, window, cx| clear(event, window, cx)),
                )
        });
        let default = self
            .default
            .filter(|(names, _)| !shut && !recording && *names != self.value)
            .map(|(names, back)| {
                let words = phrase(cx, "schemaForm.useDefault", &[("value", names.join(" ").into())]);
                Button::new((self.id.clone(), "default"), words)
                    .ghost()
                    .on_click(move |event, window, cx| back(event, window, cx))
            });
        col()
            .min_w_0()
            .gap(px(4.0))
            .child(
                row()
                    .gap(px(8.0))
                    .child(div().relative().flex_none().child(field).children(clear))
                    .children(default),
            )
            .children(error.map(|error| {
                spoken((self.id, "error"), error.clone()).urgent(true).around(
                    div()
                        .relative()
                        .text_role(&t, TextRole::Help)
                        .paint(paint("rest", "error"))
                        .child(probe(error.clone()))
                        .child(prose(error)),
                )
            }))
    }
}
