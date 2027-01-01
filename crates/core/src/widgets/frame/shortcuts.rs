//! Keys that an app binds for a full window. A shortcut runs only if the element with the focus did not use the key. It
//! does not run in a field or below a dialog, unless the binding permits it. Space and Enter always go to the button
//! that has the focus.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, EntityId, FocusHandle, Global, KeyDownEvent, Keystroke, SharedString, Subscription, Task,
    WeakFocusHandle, Window, WindowId, div, prelude::*, px,
};

use crate::widgets::dialog::{Act, Close};
use crate::{Dialog, DialogClose, Paint, PaintExt, TextExt, TextRole, Tokens, dialogs_open, row, tokens, word};

/// One press of a binding.
#[derive(Clone, Debug, PartialEq)]
struct Press {
    /// Command on a Mac, Ctrl elsewhere.
    main: bool,
    /// Option on a Mac.
    alt: bool,
    shift: bool,
    key: String,
}

impl Press {
    fn parse(text: &str) -> Self {
        let mut press = Self {
            main: false,
            alt: false,
            shift: false,
            key: String::new(),
        };
        let mut rest = text;
        while let Some((word, after)) = rest.split_once('-').filter(|(word, _)| !word.is_empty()) {
            match word {
                "mod" => press.main = true,
                "alt" => press.alt = true,
                "shift" => press.shift = true,
                _ => break,
            }
            rest = after;
        }
        press.key = rest.to_owned();
        press
    }

    /// Whether a keyboard can make this press. A word before the key that [`Press::parse`] does not know stays in the
    /// key, with its hyphen.
    fn can_occur(&self) -> bool {
        self.key == "-" || (!self.key.is_empty() && !self.key.contains('-'))
    }

    /// A symbol goes by the character typed, wherever its key is; a letter by its key. A symbol with Alt also goes by
    /// its key, because Option types another character on a Mac.
    ///
    /// On a Mac, Control stands for Command only where `control` permits it: Control with a letter is a key of the
    /// text system there. The other one of the two never goes with a press. The fn key does not either: fn with a letter
    /// is a key of the system, such as fn+F for full screen.
    fn heard(&self, stroke: &Keystroke, mac: bool, control: bool) -> bool {
        let held = &stroke.modifiers;
        if held.function {
            return false;
        }
        let (main, other) = match mac {
            true if control && self.main && held.control && !held.platform => (true, false),
            true => (held.platform, held.control),
            false => (held.control, held.platform),
        };
        let symbol = self.key.chars().count() == 1 && !self.key.chars().all(char::is_alphanumeric);
        if symbol && !self.main && !self.alt {
            return !main && !other && stroke.key_char.as_deref().unwrap_or(&stroke.key) == self.key;
        }
        main == self.main
            && !other
            && held.alt == self.alt
            && held.shift == self.shift
            && stroke.key.eq_ignore_ascii_case(&self.key)
    }

    /// Its keys, each as this platform's keyboard writes it.
    fn labels(&self, mac: bool) -> Vec<SharedString> {
        let held = if mac {
            [
                (self.alt, "\u{2325}"),
                (self.shift, "\u{21e7}"),
                (self.main, "\u{2318}"),
            ]
        } else {
            [(self.main, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")]
        };
        held.into_iter()
            .filter(|(held, _)| *held)
            .map(|(_, name)| name.into())
            .chain([key_name(&self.key, mac)])
            .collect()
    }
}

/// A key as this platform's keyboard writes it.
pub(super) fn key_name(key: &str, mac: bool) -> SharedString {
    let name = match key {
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
    name.into()
}

/// The text for keys in a menu or a tooltip: `mod-k` is \u{2318}K on a Mac and Ctrl K on other systems.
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

/// Keys and their action.
#[derive(Clone)]
pub struct Shortcut {
    text: SharedString,
    keys: Vec<Press>,
    label: Option<SharedString>,
    group: Option<SharedString>,
    in_fields: bool,
    in_dialogs: bool,
    repeats: bool,
    control: bool,
    fallback: bool,
    act: Act,
}

impl Shortcut {
    /// `keys` is a key such as `"?"`, `"mod-k"`, or a sequence such as `"g d"`. In a sequence, the second press must
    /// come within a second. Before a key, `mod-` is Command on a Mac and Ctrl elsewhere, `alt-` is Option or Alt, and
    /// `shift-` is Shift. In a debug build, any other word before a key is a panic, because the shortcut can never run.
    pub fn new(keys: &str, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        let presses: Vec<Press> = keys.split_whitespace().map(Press::parse).collect();
        debug_assert!(
            presses.iter().all(Press::can_occur),
            "no keyboard can press the keys {keys:?}: use mod-, alt- and shift- before a key"
        );
        Self {
            text: keys.to_owned().into(),
            keys: presses,
            label: None,
            group: None,
            in_fields: false,
            in_dialogs: false,
            repeats: false,
            control: false,
            fallback: false,
            act: Rc::new(act),
        }
    }

    /// The description of the action in the shortcuts dialog.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The group of the shortcut in that dialog.
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// The shortcut also runs while a field has the focus.
    pub fn in_fields(mut self) -> Self {
        self.in_fields = true;
        self
    }

    /// The shortcut also runs below a dialog, a drawer or a sheet.
    pub fn in_dialogs(mut self) -> Self {
        self.in_dialogs = true;
        self
    }

    /// On a Mac, `mod-` is then also Control, as for the key of the command palette. Without it, Control stays with the
    /// text system there, where Control N goes to the next line.
    pub fn also_control(mut self) -> Self {
        self.control = true;
        self
    }

    /// The keys of a part itself. They also run in a field, but not in an editor, where the same keys can format the
    /// text. They do nothing while another shortcut of the window has the same keys.
    fn fallback(mut self) -> Self {
        self.in_fields = true;
        self.fallback = true;
        self
    }

    /// Runs again and again while the user holds the key, as for a step through a list. Without it, the shortcut runs
    /// one time for each press, for any length of the press.
    pub fn repeats(mut self) -> Self {
        self.repeats = true;
        self
    }
}

/// Whether the key heard now is one held down. gpui tells the part that has the focus, and the
/// parts around it, but nobody who listens to a whole window, so the page notes it for them.
#[derive(Default)]
struct HeldKey {
    held: Cell<bool>,
    /// What each window gives the focus to where nothing has it: gpui tells nobody then.
    rests: RefCell<Vec<(WindowId, WeakFocusHandle)>>,
}

impl Global for HeldKey {}

pub(crate) fn init_keys(cx: &mut App) {
    cx.set_global(HeldKey::default());
    // before anyone is told of the key, so none is taken for the one before
    cx.intercept_keystrokes(|_, _, cx| cx.global::<HeldKey>().held.set(false))
        .detach();
}

/// Notes the keys held in a window's page; `rest` has the focus while a key is down that was pressed
/// with the focus nowhere.
pub(crate) fn note_held(page: gpui::Div, rest: &FocusHandle, window: &Window, cx: &App) -> gpui::Div {
    let own = window.window_handle().window_id();
    let mut rests = cx.global::<HeldKey>().rests.borrow_mut();
    rests.retain(|(window, handle)| *window != own && handle.upgrade().is_some());
    rests.push((own, rest.downgrade()));
    let own = rest.clone();
    page.capture_key_down(|event: &KeyDownEvent, _, cx| cx.global::<HeldKey>().held.set(event.is_held))
        .capture_key_up(move |_, window, cx| {
            if own.is_focused(window) {
                window.blur(cx);
            }
        })
        .child(div().absolute().track_focus(rest))
}

/// The page's own handle in this window.
fn rest(window: &Window, cx: &App) -> Option<FocusHandle> {
    let own = window.window_handle().window_id();
    let rests = cx.global::<HeldKey>().rests.borrow();
    let rest = rests.iter().find(|(window, _)| *window == own);
    rest.and_then(|(_, handle)| handle.upgrade())
}

/// Whether nothing in the window has the focus, a key held down or not.
pub(super) fn focus_nowhere(window: &Window, cx: &App) -> bool {
    window
        .focused(cx)
        .is_none_or(|focused| rest(window, cx).is_some_and(|rest| rest == focused))
}

/// Gives the focus to the page where nothing has it, until the key is let go, so its next press is
/// known as one held.
fn rest_focus(window: &mut Window, cx: &mut App) {
    if let Some(rest) = rest(window, cx).filter(|_| window.focused(cx).is_none()) {
        window.focus(&rest, cx);
    }
}

/// Every labelled binding a window listens for, for the shortcuts dialog.
#[derive(Default)]
struct Bound(Vec<(WindowId, EntityId, Vec<Shortcut>)>);

impl Global for Bound {}

/// What is bound in this window now.
fn bound(window: &Window, cx: &App) -> Vec<Shortcut> {
    let own = window.window_handle().window_id();
    cx.try_global::<Bound>().map_or(Vec::new(), |bound| {
        bound
            .0
            .iter()
            .filter(|(window, ..)| *window == own)
            .flat_map(|(_, id, shortcuts)| {
                let heard =
                    move |s: &&Shortcut| s.label.is_some() && (!s.fallback || has_keys(*id, &s.keys, window, cx));
                shortcuts.iter().filter(heard).cloned()
            })
            .collect()
    })
}

/// Whether the listener `own` hears `keys` in this window. Shortcuts of the app come before those of a part, and then
/// the first part comes before the others.
fn has_keys(own: EntityId, keys: &[Press], window: &Window, cx: &App) -> bool {
    let here = window.window_handle().window_id();
    let Some(Bound(all)) = cx.try_global::<Bound>() else {
        return true;
    };
    let same = all
        .iter()
        .filter(|(window, ..)| *window == here)
        .flat_map(|(_, id, held)| {
            held.iter()
                .filter(|held| held.keys == keys)
                .map(move |held| (*id, held.fallback))
        });
    let mut first = None;
    for (id, fallback) in same {
        if !fallback {
            return false;
        }
        first.get_or_insert(id);
    }
    first.is_none_or(|first| first == own)
}

/// Runs `act` for the keys of a part, and tells whether they are free for it. A shortcut of the app comes first.
pub(super) fn listen_fallback(id: impl Into<ElementId>, shortcut: Shortcut, window: &mut Window, cx: &mut App) -> bool {
    let keys = shortcut.keys.clone();
    let own = listener(id.into(), vec![shortcut.fallback()], window, cx);
    has_keys(own, &keys, window, cx)
}

struct Listener {
    shortcuts: Vec<Shortcut>,
    /// The presses of a sequence heard so far, forgotten after a second.
    heard: Vec<Keystroke>,
    forget: Option<Task<()>>,
    _keys: Subscription,
}

/// Runs `shortcuts` for their keys while the caller is drawn.
pub fn listen(id: impl Into<ElementId>, shortcuts: Vec<Shortcut>, window: &mut Window, cx: &mut App) {
    listener(id.into(), shortcuts, window, cx);
}

fn listener(id: ElementId, shortcuts: Vec<Shortcut>, window: &mut Window, cx: &mut App) -> EntityId {
    let listener = window.use_keyed_state((id, "keys"), cx, |window, cx| {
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
                let editing = event.context_stack.iter().any(|context| context.get("mode").is_some());
                let held = cx.global::<HeldKey>().held.get();
                let weak = weak.clone();
                window.defer(cx, move |window, cx| {
                    let act = weak.update(cx, |listener, cx| {
                        listener.hear(stroke, held, (typing, editing), window, cx)
                    });
                    if let Some(act) = act.ok().flatten() {
                        act(window, cx);
                    }
                    rest_focus(window, cx);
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
    own.1
}

impl Listener {
    fn hear(
        &mut self,
        stroke: Keystroke,
        held: bool,
        (typing, editing): (bool, bool),
        window: &Window,
        cx: &mut gpui::Context<Self>,
    ) -> Option<Act> {
        // the first press of a sequence, held, is not its second
        if held && !self.heard.is_empty() {
            return None;
        }
        let mac = cx.platform_info().is_mac();
        // it ends a sequence, and is a key of its own where none is waited for
        if stroke.key == "escape" && !self.heard.is_empty() {
            self.heard.clear();
            return None;
        }
        self.heard.push(stroke);
        let under = dialogs_open(window, cx) > 0;
        let own = cx.entity_id();
        let free = |s: &Shortcut| !s.fallback || (!editing && has_keys(own, &s.keys, window, cx));
        let open: Vec<&Shortcut> = self
            .shortcuts
            .iter()
            .filter(|s| (s.in_fields || !typing) && (s.in_dialogs || !under) && (s.repeats || !held) && free(s))
            .collect();
        let starts = |shortcut: &Shortcut, heard: &[Keystroke]| {
            heard.len() <= shortcut.keys.len()
                && heard
                    .iter()
                    .zip(&shortcut.keys)
                    .all(|(stroke, press)| press.heard(stroke, mac, shortcut.control))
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

/// Keys and their actions below one heading, in the shortcuts dialog.
pub struct ShortcutGroup {
    title: SharedString,
    /// Each as its keys, and what they do.
    rows: Vec<(SharedString, SharedString)>,
}

impl ShortcutGroup {
    /// Each row has its keys, in the form of a [`Shortcut`], and their action.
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

/// The keys of the window, each with its action, from the shortcuts of [`listen`]. A shell opens this dialog on `?`.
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

    /// Called when the dialog asks to close. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Rc::new(close);
        self
    }

    /// Keys that another part handles, such as those of a canvas. They come after the window's own shortcuts.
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
        assert!(Press::parse("/").heard(&stroke("shift-7", Some("/")), true, false));
        assert!(!Press::parse("/").heard(&stroke("cmd-/", Some("/")), true, false));
        assert!(Press::parse("mod-k").heard(&stroke("cmd-k", None), true, false));
        assert!(Press::parse("mod-k").heard(&stroke("ctrl-k", None), false, false));
        assert!(!Press::parse("mod-k").heard(&stroke("k", Some("k")), true, false));
        // Control is a key of the text system on a Mac, but for a shortcut that takes it too
        assert!(!Press::parse("mod-n").heard(&stroke("ctrl-n", None), true, false));
        assert!(Press::parse("mod-k").heard(&stroke("ctrl-k", None), true, true));
        assert!(!Press::parse("mod-k").heard(&stroke("ctrl-cmd-k", None), true, true));
        assert!(!Press::parse("k").heard(&stroke("ctrl-k", None), true, true));
        assert!(!Press::parse("mod-k").heard(&stroke("ctrl-cmd-k", None), false, false));
        assert!(!Press::parse("g").heard(&stroke("shift-g", Some("G")), true, false));
        assert!(!Press::parse("f").heard(&stroke("fn-f", None), true, false));
        assert!(!Press::parse("/").heard(&stroke("fn-/", None), true, false));
    }

    #[test]
    fn alt_goes_by_the_key_and_not_by_what_it_types() {
        let close = Press::parse("mod-alt-w");
        assert!(close.heard(&stroke("cmd-alt-w", None), true, false));
        assert!(close.heard(&stroke("ctrl-alt-w", None), false, false));
        assert!(!close.heard(&stroke("cmd-w", None), true, false));
        assert!(!Press::parse("mod-w").heard(&stroke("cmd-alt-w", None), true, false));
        assert!(Press::parse("alt-w").heard(&stroke("alt-w", Some("\u{2211}")), true, false));
        assert!(Press::parse("alt-/").heard(&stroke("alt-/", Some("\u{f7}")), true, false));
        assert!(!Press::parse("/").heard(&stroke("alt-/", Some("\u{f7}")), true, false));
        assert!(Press::parse("shift-alt-mod-left").heard(&stroke("cmd-alt-shift-left", None), true, false));
        // a symbol that needs Option on this keyboard is still that symbol
        assert!(Press::parse("[").heard(&stroke("alt-8", Some("[")), true, false));
    }

    #[test]
    fn keys_that_no_keyboard_can_press_are_known() {
        for keys in ["k", "-", "mod--", "mod-alt-left", "alt-shift-f6", "\u{e5}"] {
            assert!(Press::parse(keys).can_occur(), "{keys}");
        }
        for keys in ["", "mod-", "ctrl-k", "mod-option-left"] {
            assert!(!Press::parse(keys).can_occur(), "{keys}");
        }
    }

    #[test]
    fn keys_are_written_as_the_platform_does() {
        assert_eq!(Press::parse("mod-k").labels(true), ["\u{2318}", "K"]);
        assert_eq!(Press::parse("mod-shift-p").labels(false), ["Ctrl", "Shift", "P"]);
        assert_eq!(
            Press::parse("shift-mod-alt-w").labels(true),
            ["\u{2325}", "\u{21e7}", "\u{2318}", "W"]
        );
        assert_eq!(
            Press::parse("shift-mod-alt-left").labels(false),
            ["Ctrl", "Alt", "Shift", "\u{2190}"]
        );
        assert_eq!(Press::parse("?").labels(true), ["?"]);
        assert_eq!(Press::parse("enter").labels(false), ["Enter"]);
        assert_eq!(Press::parse("shift-escape").labels(false), ["Shift", "Esc"]);
        // written wrong, it is shown as written
        assert_eq!(Press::parse("mod-").labels(false), ["Ctrl", ""]);
        assert_eq!(Press::parse("\u{e5}s").labels(false), ["\u{c5}s"]);
    }
}
