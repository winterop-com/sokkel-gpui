//! Keeps the screen awake (sokkel-ui `useWakeLock`), for example for a wall display that nobody
//! touches.

use std::any::Any;

use gpui::{App, Context, ElementId, SharedString, Subscription, Task, Window};

/// The result of [`keep_awake`]: what the system keeps awake.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Awake {
    /// Nothing stays awake, because the app did not ask for it or the window is not in view.
    #[default]
    Off,
    /// The screen stays on, and the computer stays awake.
    Screen,
    /// The computer stays awake, but its screen can still go dark.
    Computer,
    /// The system refused the request.
    Refused,
}

/// Keeps the screen awake while `active` is true. Call it each time the view is drawn.
///
/// The lock stops while no part of the window is in view, and when the window closes. `reason` is
/// the text that the system shows for the lock, such as the title of the wall display.
///
/// Only macOS can keep the screen on. On other systems, gpui can keep the computer awake but not
/// its screen, and the result shows this. For a wall display on such a system, turn off the sleep
/// of the screen in the system.
pub fn keep_awake(
    id: impl Into<ElementId>,
    reason: impl Into<SharedString>,
    active: bool,
    window: &mut Window,
    cx: &mut App,
) -> Awake {
    let lock = window.use_keyed_state(id, cx, |window, cx| Lock {
        reason: None,
        now: Awake::Off,
        held: None,
        asked: None,
        _sight: cx.observe_window_visibility(window, |lock: &mut Lock, _, window, cx| {
            lock.hold(window.is_visible(), cx);
        }),
    });
    let reason = active.then(|| reason.into());
    lock.update(cx, |lock, cx| {
        if lock.reason != reason {
            lock.let_go();
            lock.reason = reason;
        }
        lock.hold(window.is_visible(), cx);
        lock.now
    })
}

struct Lock {
    /// Why, while it is wanted.
    reason: Option<SharedString>,
    now: Awake,
    /// Lets the system sleep again when dropped.
    held: Option<Box<dyn Any>>,
    asked: Option<Task<()>>,
    _sight: Subscription,
}

impl Lock {
    fn let_go(&mut self) {
        (self.now, self.held, self.asked) = (Awake::Off, None, None);
    }

    fn hold(&mut self, in_sight: bool, cx: &mut Context<Self>) {
        let Some(reason) = self.reason.clone().filter(|_| in_sight) else {
            return self.let_go();
        };
        if self.held.is_none() && self.asked.is_none() {
            self.take(&reason, cx);
        }
    }

    #[cfg(target_os = "macos")]
    fn take(&mut self, reason: &str, _: &mut Context<Self>) {
        self.held = Some(Box::new(screen::Activity::begin(reason)));
        self.now = Awake::Screen;
    }

    #[cfg(not(target_os = "macos"))]
    fn take(&mut self, reason: &str, cx: &mut Context<Self>) {
        let guard = cx.prevent_idle_sleep(reason);
        self.asked = Some(cx.spawn(async move |lock, cx| {
            let guard = guard.await;
            lock.update(cx, |lock, cx| {
                lock.now = if guard.is_ok() { Awake::Computer } else { Awake::Refused };
                lock.held = guard.ok().map(|guard| Box::new(guard) as Box<dyn Any>);
                cx.notify();
            })
            .ok();
        }));
    }
}

/// gpui's own guard leaves out the flag that keeps the display on.
#[cfg(target_os = "macos")]
mod screen {
    use objc2::rc::Retained;
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

    pub struct Activity(Retained<ProtocolObject<dyn NSObjectProtocol>>);

    impl Activity {
        pub fn begin(reason: &str) -> Self {
            let options = NSActivityOptions::UserInitiated | NSActivityOptions::IdleDisplaySleepDisabled;
            let reason = NSString::from_str(reason);
            Self(NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &reason))
        }
    }

    impl Drop for Activity {
        fn drop(&mut self) {
            // SAFETY: the token is the one `begin` was given, and it is ended once.
            unsafe { NSProcessInfo::processInfo().endActivity(&self.0) }
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use gpui::{IntoElement, Render, TestAppContext, WindowVisibility, div};

    use super::*;

    const REASON: &str = "a wall of sokkel-gpui's own test";

    struct Wall {
        shown: bool,
        active: bool,
        now: Awake,
    }

    impl Render for Wall {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            if self.shown {
                self.now = keep_awake("wall", REASON, self.active, window, cx);
            }
            div()
        }
    }

    /// Whether macOS itself lists this program as keeping the display on.
    fn listed() -> bool {
        let said = std::process::Command::new("pmset").args(["-g", "assertions"]).output();
        let said = String::from_utf8_lossy(&said.expect("pmset runs").stdout).into_owned();
        let own = format!("pid {}(", std::process::id());
        said.lines()
            .any(|line| line.contains(&own) && line.contains("PreventUserIdleDisplaySleep") && line.contains(REASON))
    }

    #[gpui::test]
    fn the_screen_is_held_while_the_wall_is_in_sight(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Wall {
            shown: true,
            active: false,
            now: Awake::Refused,
        });
        let set = |cx: &mut TestAppContext, act: fn(&mut Wall)| {
            let now = |wall: &mut Wall, _: &mut Window, cx: &mut Context<Wall>| {
                act(wall);
                cx.notify();
            };
            window.update(cx, now).expect("the window is open");
            cx.run_until_parked();
            window.update(cx, |wall, _, _| wall.now).expect("the window is open")
        };
        assert_eq!(set(cx, |_| ()), Awake::Off);
        assert!(!listed());

        assert_eq!(set(cx, |wall| wall.active = true), Awake::Screen);
        assert!(listed());
        assert_eq!(set(cx, |wall| wall.active = false), Awake::Off);
        assert!(!listed());

        set(cx, |wall| wall.active = true);
        cx.simulate_window_visibility_change(window.into(), WindowVisibility::Hidden);
        assert!(!listed(), "a window nobody sees");
        cx.simulate_window_visibility_change(window.into(), WindowVisibility::Visible);
        assert!(listed());

        set(cx, |wall| wall.shown = false);
        assert!(!listed(), "a wall no longer drawn");
        set(cx, |wall| wall.shown = true);
        assert!(listed());
        window
            .update(cx, |_, window, _| window.remove_window())
            .expect("the window is open");
        cx.run_until_parked();
        assert!(!listed(), "a window closed");
    }
}
