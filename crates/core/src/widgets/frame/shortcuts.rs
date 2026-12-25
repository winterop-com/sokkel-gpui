//! Keys an app binds for a whole window, heard once nothing that has the focus has taken them:
//! quiet in a field and under a dialog unless a binding says otherwise. Space and Enter are left to
//! the button that has the focus.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, ElementId, Global, Keystroke, SharedString, Subscription, Task, Window, div, prelude::*, px};

use crate::widgets::dialog::{Act, Close};
use crate::{Dialog, DialogClose, Paint, PaintExt, TextExt, TextRole, Tokens, dialogs_open, row, tokens, word};

/// One press of a binding.
#[derive(Clone, Debug, PartialEq)]
struct Press {
    /// Command on a Mac, Ctrl elsewhere.
    main: bool,
    shift: bool,
    key: String,
}

impl Press {
    fn parse(text: &str) -> Self {
        let mut press = Self {
            main: false,
            shift: false,
            key: String::new(),
        };
        let mut rest = text;
        while let Some((word, after)) = rest.split_once('-').filter(|(word, _)| !word.is_empty()) {
            match word {
                "mod" => press.main = true,
                "shift" => press.shift = true,
                _ => break,
            }
            rest = after;
        }
        press.key = rest.to_owned();
        press
    }

    /// A symbol goes by the character typed, wherever its key is; a letter by its key.
    fn heard(&self, stroke: &Keystroke, mac: bool) -> bool {
        let held = &stroke.modifiers;
        let main = if mac {
            held.platform || held.control
        } else {
            held.control
        };
        let symbol = self.key.chars().count() == 1 && !self.key.chars().all(char::is_alphanumeric);
        if symbol && !self.main {
            return !main && stroke.key_char.as_deref().unwrap_or(&stroke.key) == self.key;
        }
        main == self.main && held.shift == self.shift && !held.alt && stroke.key.eq_ignore_ascii_case(&self.key)
    }

    /// Its keys, each as this platform's keyboard writes it.
    fn labels(&self, mac: bool) -> Vec<SharedString> {
        let key = match self.key.as_str() {
            "escape" => "Esc".to_owned(),
            "enter" if mac => "\u{23ce}".to_owned(),
            "backspace" if mac => "\u{232b}".to_owned(),
            "up" => "\u{2191}".to_owned(),
            "down" => "\u{2193}".to_owned(),
            "left" => "\u{2190}".to_owned(),
            "right" => "\u{2192}".to_owned(),
            key if key.chars().count() == 1 => key.to_uppercase(),
            key => {
                let mut letters = key.chars();
                let first = letters.next().into_iter().flat_map(char::to_uppercase);
                first.chain(letters.clone()).collect()
            }
        };
        let held = if mac {
            [(self.shift, "\u{21e7}"), (self.main, "\u{2318}")]
        } else {
            [(self.main, "Ctrl"), (self.shift, "Shift")]
        };
        held.into_iter()
            .filter(|(held, _)| *held)
            .map(|(_, name)| name.into())
            .chain([key.into()])
            .collect()
    }
}

/// How keys are written in a menu or a tooltip: `mod-k` is \u{2318}K on a Mac and Ctrl K elsewhere.
pub fn shortcut_label(keys: &str, cx: &App) -> SharedString {
    let between = if cx.platform_info().is_mac() { "" } else { " " };
    let presses: Vec<String> = shortcut_caps(keys, cx)
        .iter()
        .map(|press| press.join(between))
        .collect();
    presses.join(" ").into()
}

/// The presses of `keys`, each as its caps say it.
pub(super) fn shortcut_caps(keys: &str, cx: &App) -> Vec<Vec<SharedString>> {
    let mac = cx.platform_info().is_mac();
    keys.split_whitespace()
        .map(|press| Press::parse(press).labels(mac))
        .collect()
}

/// Keys and what they do.
#[derive(Clone)]
pub struct Shortcut {
    text: SharedString,
    keys: Vec<Press>,
    label: Option<SharedString>,
    group: Option<SharedString>,
    in_fields: bool,
    in_dialogs: bool,
    act: Act,
}

impl Shortcut {
    /// `keys` as `"?"`, `"mod-k"` or a sequence such as `"g d"`, its second press within a second.
    pub fn new(keys: &str, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self {
            text: keys.to_owned().into(),
            keys: keys.split_whitespace().map(Press::parse).collect(),
            label: None,
            group: None,
            in_fields: false,
            in_dialogs: false,
            act: Rc::new(act),
        }
    }

    /// What it does, as the shortcuts dialog lists it.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Whose list it stands in there.
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Heard while a field has the focus too.
    pub fn in_fields(mut self) -> Self {
        self.in_fields = true;
        self
    }

    /// Heard under a dialog, a drawer or a sheet too.
    pub fn in_dialogs(mut self) -> Self {
        self.in_dialogs = true;
        self
    }
}

/// Every labelled binding a window listens for, for the shortcuts dialog.
#[derive(Default)]
struct Bound(Vec<(gpui::WindowId, gpui::EntityId, Vec<Shortcut>)>);

impl Global for Bound {}

/// What is bound in this window now.
fn bound(window: &Window, cx: &App) -> Vec<Shortcut> {
    let own = window.window_handle().window_id();
    cx.try_global::<Bound>().map_or(Vec::new(), |bound| {
        bound
            .0
            .iter()
            .filter(|(window, ..)| *window == own)
            .flat_map(|(.., shortcuts)| shortcuts.iter().filter(|s| s.label.is_some()).cloned())
            .collect()
    })
}

struct Listener {
    shortcuts: Vec<Shortcut>,
    /// The presses of a sequence heard so far, forgotten after a second.
    heard: Vec<Keystroke>,
    forget: Option<Task<()>>,
    _keys: Subscription,
}

/// Listens for `shortcuts` while the part that asks is drawn.
pub fn listen(id: impl Into<ElementId>, shortcuts: Vec<Shortcut>, window: &mut Window, cx: &mut App) {
    let listener = window.use_keyed_state((id.into(), "keys"), cx, |window, cx| {
        let own = window.window_handle();
        let this = cx.entity();
        let weak = this.downgrade();
        let entity = cx.entity_id();
        cx.on_release(move |_: &mut Listener, cx| {
            cx.default_global::<Bound>().0.retain(|(_, id, _)| *id != entity);
        })
        .detach();
        Listener {
            shortcuts: Vec::new(),
            heard: Vec::new(),
            forget: None,
            _keys: cx.observe_keystrokes(move |_, event, window, cx| {
                if window.window_handle() != own || event.action.is_some() {
                    return;
                }
                let within = |name: &str| event.context_stack.iter().any(|context| context.contains(name));
                let stroke = event.keystroke.clone();
                let presses = matches!(stroke.key.as_str(), "space" | "enter") && !stroke.modifiers.modified();
                // a slider has no press of its own
                let pressed = presses && !within("Slider") && window.focused(cx).is_some_and(|own| own.tab_stop);
                let typing = within("Input") || pressed;
                let weak = weak.clone();
                window.defer(cx, move |window, cx| {
                    let Some(act) = weak
                        .update(cx, |listener, cx| listener.hear(stroke, typing, window, cx))
                        .ok()
                        .flatten()
                    else {
                        return;
                    };
                    act(window, cx);
                });
            }),
        }
    });
    let own = (window.window_handle().window_id(), listener.entity_id());
    let all = &mut cx.default_global::<Bound>().0;
    match all.iter_mut().find(|(w, id, _)| (*w, *id) == own) {
        Some((.., held)) => *held = shortcuts.clone(),
        None => all.push((own.0, own.1, shortcuts.clone())),
    }
    listener.update(cx, |listener, _| listener.shortcuts = shortcuts);
}

impl Listener {
    fn hear(&mut self, stroke: Keystroke, typing: bool, window: &Window, cx: &mut gpui::Context<Self>) -> Option<Act> {
        let mac = cx.platform_info().is_mac();
        // it ends a sequence, and is a key of its own where none is waited for
        if stroke.key == "escape" && !self.heard.is_empty() {
            self.heard.clear();
            return None;
        }
        self.heard.push(stroke);
        let under = dialogs_open(window, cx) > 0;
        let open: Vec<&Shortcut> = self
            .shortcuts
            .iter()
            .filter(|s| (s.in_fields || !typing) && (s.in_dialogs || !under))
            .collect();
        let starts = |shortcut: &Shortcut, heard: &[Keystroke]| {
            heard.len() <= shortcut.keys.len()
                && heard
                    .iter()
                    .zip(&shortcut.keys)
                    .all(|(stroke, press)| press.heard(stroke, mac))
        };
        // a press that carries no sequence on may start one
        if !open.iter().any(|s| starts(s, &self.heard)) {
            self.heard.drain(..self.heard.len() - 1);
        }
        let act = open
            .iter()
            .find(|s| s.keys.len() == self.heard.len() && starts(s, &self.heard))
            .map(|s| s.act.clone());
        let waits = act.is_none() && open.iter().any(|s| starts(s, &self.heard));
        if !waits {
            self.heard.clear();
        }
        self.forget = waits.then(|| {
            cx.spawn(async move |listener, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                listener.update(cx, |listener, _| listener.heard.clear()).ok();
            })
        });
        act
    }
}

/// A key as a cap.
pub(crate) fn key_cap(keys: impl Into<SharedString>, paint: Paint, t: &Tokens) -> gpui::Div {
    row()
        .flex_none()
        .justify_center()
        .h(px(20.0))
        .min_w(px(20.0))
        .px(px(4.0))
        .rounded(t.length("radius-sm"))
        .text_role(t, TextRole::Badge)
        .paint(paint)
        .child(keys.into())
}

/// A binding's keys as caps, with `then` between the presses of a sequence.
pub(super) fn key_caps(presses: Vec<Vec<SharedString>>, then: &SharedString, paint: Paint, t: &Tokens) -> gpui::Div {
    row()
        .flex_none()
        .gap(px(6.0))
        .children(presses.into_iter().enumerate().map(|(i, press)| {
            let between = (i > 0).then(|| {
                div()
                    .text_role(t, TextRole::Help)
                    .when_some(paint.ink, |b, ink| b.text_color(ink))
                    .child(then.clone())
            });
            row().gap(px(6.0)).children(between).child(
                row()
                    .gap(px(4.0))
                    .children(press.into_iter().map(|key| key_cap(key, paint, t))),
            )
        }))
}

/// Keys and what they do under one heading, in the shortcuts dialog.
pub struct ShortcutGroup {
    title: SharedString,
    /// Each as its keys, and what they do.
    rows: Vec<(SharedString, SharedString)>,
}

impl ShortcutGroup {
    /// Each row as its keys, written as a [`Shortcut`]'s are, and what they do.
    pub fn new<K: Into<SharedString>, W: Into<SharedString>>(
        title: impl Into<SharedString>,
        rows: impl IntoIterator<Item = (K, W)>,
    ) -> Self {
        Self {
            title: title.into(),
            rows: rows
                .into_iter()
                .map(|(keys, words)| (keys.into(), words.into()))
                .collect(),
        }
    }
}

/// The window's keys, each with what it does, as [`listen`] knows them: a shell opens it on `?`.
#[derive(IntoElement)]
pub struct ShortcutsDialog {
    id: ElementId,
    groups: Vec<ShortcutGroup>,
    close: Close,
}

impl ShortcutsDialog {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            groups: Vec::new(),
            close: Rc::new(|_, _, _| {}),
        }
    }

    /// Asked to close; the app stops drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Rc::new(close);
        self
    }

    /// Keys heard elsewhere, such as a canvas's own, after the ones listened for.
    pub fn groups(mut self, groups: impl IntoIterator<Item = ShortcutGroup>) -> Self {
        self.groups = groups.into_iter().collect();
        self
    }
}

impl RenderOnce for ShortcutsDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let close = self.close;
        Dialog::new(self.id, word(cx, "shortcutsDialog.title"))
            .on_close(move |why, window, cx| close(why, window, cx))
            .child(shortcut_list(self.groups, window, cx))
    }
}

fn shortcut_list(extra: Vec<ShortcutGroup>, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let general = word(cx, "shortcutsDialog.general");
    let mut groups: Vec<ShortcutGroup> = Vec::new();
    for shortcut in bound(window, cx) {
        let title = shortcut.group.clone().unwrap_or_else(|| general.clone());
        let row = (shortcut.text.clone(), shortcut.label.clone().unwrap_or_default());
        match groups.iter_mut().find(|group| group.title == title) {
            Some(group) => group.rows.push(row),
            None => groups.push(ShortcutGroup { title, rows: vec![row] }),
        }
    }
    groups.extend(extra);
    let caps = Paint {
        ground: Some(t.color("muted")),
        ink: Some(t.color("muted-foreground")),
        ..Default::default()
    };
    let then = word(cx, "shortcutsDialog.sequence");
    crate::col().gap(px(20.0)).children(groups.into_iter().map(|group| {
        crate::col()
            .gap(px(8.0))
            .child(super::GroupLabel::new(group.title).heading(3))
            .children(group.rows.into_iter().map(|(keys, words)| {
                let keys = shortcut_caps(&keys, cx);
                row()
                    .justify_between()
                    .gap(px(16.0))
                    .text_role(&t, TextRole::Body)
                    .child(div().min_w_0().child(words))
                    .child(key_caps(keys, &then, caps, &t))
            }))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(text: &'static str, typed: Option<&str>) -> Keystroke {
        let mut stroke = Keystroke::parse(text).unwrap();
        stroke.key_char = typed.map(str::to_owned);
        stroke
    }

    #[test]
    fn a_symbol_goes_by_what_is_typed_and_a_letter_by_its_key() {
        // Shift and 7 type a slash on a Norwegian keyboard
        assert!(Press::parse("/").heard(&stroke("shift-7", Some("/")), true));
        assert!(!Press::parse("/").heard(&stroke("cmd-/", Some("/")), true));
        assert!(Press::parse("mod-k").heard(&stroke("cmd-k", None), true));
        assert!(Press::parse("mod-k").heard(&stroke("ctrl-k", None), false));
        assert!(!Press::parse("mod-k").heard(&stroke("k", Some("k")), true));
        assert!(!Press::parse("g").heard(&stroke("shift-g", Some("G")), true));
    }

    #[test]
    fn keys_are_written_as_the_platform_does() {
        assert_eq!(Press::parse("mod-k").labels(true), ["\u{2318}", "K"]);
        assert_eq!(Press::parse("mod-shift-p").labels(false), ["Ctrl", "Shift", "P"]);
        assert_eq!(Press::parse("?").labels(true), ["?"]);
        assert_eq!(Press::parse("enter").labels(false), ["Enter"]);
        assert_eq!(Press::parse("shift-escape").labels(false), ["Shift", "Esc"]);
        // written wrong, it is shown as written
        assert_eq!(Press::parse("mod-").labels(false), ["Ctrl", ""]);
        assert_eq!(Press::parse("\u{e5}s").labels(false), ["\u{c5}s"]);
    }
}
