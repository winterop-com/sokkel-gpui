//! The keyboard keeps its place in a window. When the element with the focus is not drawn anymore,
//! a control near it gets the focus.
//!
//! gpui leaves the focus on such an element. Then no element gets the keys, and Tab does nothing.

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, KeyDownEvent, KeystrokeEvent, Subscription, Task, WeakFocusHandle,
    Window,
};

/// The number of controls on each side that can get the focus.
const NEAR: usize = 4;
/// The number of presses that the window remembers. A press can open a menu, and that one a dialog.
const PRESSES: usize = 4;
/// How long a control that was disabled can come back and get the focus again. Save is off while it saves.
const COMES_BACK: Duration = Duration::from_secs(5);
const LOOKS: Duration = Duration::from_millis(100);

/// Gives the focus to a near control when the focused element goes away.
pub(crate) struct Keeper {
    /// The focus of the last frame. An element that owns its handle takes it along when it goes away, and gpui then
    /// says the same as after a `blur`.
    now: Option<FocusHandle>,
    /// The controls near the one that had the focus at a press, for the last presses. The newest is last.
    pressed: Vec<Vec<WeakFocusHandle>>,
    /// The last key went to a text field. The person can still be typing, so no button gets the focus after it.
    typed: bool,
    /// The focus moved while a key was down. The repeats of that key are not for the control that has it now.
    moved: bool,
    back: Option<Task<()>>,
    _heard: [Subscription; 2],
}

impl Keeper {
    pub(crate) fn new(window: &mut Window, cx: &mut gpui::App) -> Entity<Self> {
        let own = window.window_handle();
        cx.new(|cx| {
            let keeper = cx.weak_entity();
            let pressed = cx.intercept_keystrokes(move |event, window, cx| {
                if window.window_handle() == own {
                    keeper
                        .update(cx, |keeper: &mut Self, cx| keeper.press(event, window, cx))
                        .ok();
                }
            });
            // registered before the page is made, so a part that knows a better place has its way
            let lost = cx.on_focus_lost(window, |_, window, cx| {
                let around = window.focus_lost_restore_target(cx);
                // without a lost element, the app itself took the focus away
                if let Some(lost) = window.focused(cx) {
                    cx.defer_in(window, move |keeper, window, cx| {
                        keeper.move_on(lost, around, window, cx);
                    });
                }
            });
            Self {
                now: None,
                pressed: Vec::new(),
                typed: false,
                moved: false,
                back: None,
                _heard: [pressed, lost],
            }
        })
    }

    /// Remembers what is near the focused control before a key that can remove it.
    fn press(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.back = None;
        let presses = matches!(event.keystroke.key.as_str(), "enter" | "space" | "backspace" | "delete");
        self.typed = crate::parts::in_text(window);
        if !presses || self.typed {
            return;
        }
        let Some(own) = window.focused(cx).filter(|own| own.is_rendered(window)) else {
            return;
        };
        let near = near(&own, window, cx);
        self.pressed.push(near.iter().map(FocusHandle::downgrade).collect());
        if self.pressed.len() > PRESSES {
            self.pressed.remove(0);
        }
    }

    /// Holds the focus of the frame that is drawn now.
    pub(crate) fn hold(&mut self, now: Option<FocusHandle>) {
        self.now = now;
    }

    /// Whether a key press is a repeat of the one that moved the focus. A held Delete removes one row.
    pub(crate) fn repeats(&mut self, event: &KeyDownEvent) -> bool {
        self.moved &= event.is_held;
        self.moved
    }

    fn move_on(&mut self, lost: FocusHandle, around: Option<FocusHandle>, window: &mut Window, cx: &mut Context<Self>) {
        if window.focused(cx).is_some_and(|now| now.is_rendered(window)) {
            return;
        }
        // after a press with a pointer the person looks at another place
        let near = (window.last_input_was_keyboard() && !self.typed).then(|| {
            let mut near = self.pressed.iter().rev().flatten().filter_map(WeakFocusHandle::upgrade);
            near.find(|to| {
                let inside = around.as_ref().is_none_or(|around| around.contains(to, window));
                to.is_rendered(window) && inside
            })
        });
        let Some(to) = near.flatten() else {
            match around {
                Some(around) => window.focus(&around, cx),
                None => window.blur(cx),
            }
            return;
        };
        window.focus(&to, cx);
        self.moved = true;
        self.back = Some(Self::come_back(lost, to, window, cx));
    }

    /// Gives the focus back to `lost` if it is drawn again soon and no key was pressed since.
    fn come_back(lost: FocusHandle, to: FocusHandle, window: &Window, cx: &Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |_, cx| {
            for _ in 0..COMES_BACK.as_millis() / LOOKS.as_millis() {
                cx.background_executor().timer(LOOKS).await;
                let done = cx.update(|window, cx| {
                    let stays = to.is_focused(window);
                    let back = stays && lost.is_rendered(window);
                    if back {
                        window.focus(&lost, cx);
                    }
                    back || !stays
                });
                if done.unwrap_or(true) {
                    return;
                }
            }
        })
    }
}

/// The next stops of Tab after `own`, then the ones before it. The nearest is first. They are in the
/// same dialog or menu as `own`, and none is at the other end of the window.
fn near(own: &FocusHandle, window: &mut Window, cx: &mut gpui::App) -> Vec<FocusHandle> {
    let layer = gpui_base::active_focus_trap(window, cx);
    let mut near = Vec::new();
    for step in [Window::focus_next, Window::focus_prev] {
        // gpui tells the order of the stops only through the focus. Without one, a step goes to the end of the window
        window.blur(cx);
        step(window, cx);
        let end = window.focused(cx);
        window.focus(own, cx);
        for _ in 0..NEAR {
            step(window, cx);
            let stop = window
                .focused(cx)
                .filter(|stop| stop != own && Some(stop) != end.as_ref());
            let Some(stop) = stop.filter(|stop| layer.as_ref().is_none_or(|layer| layer.contains(stop, window))) else {
                break;
            };
            near.push(stop);
        }
        window.focus(own, cx);
    }
    near
}
