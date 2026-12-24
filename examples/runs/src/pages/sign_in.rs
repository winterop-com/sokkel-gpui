//! The console's door after signing out: ada, grace, linus or margaret sign in with the password
//! "tide".

use std::time::Duration;

use gpui::{AnyElement, Context, Entity, Pixels, SharedString, Window, prelude::*};
use sokkel_gpui::{FlowLines, SignIn, SignInState, SignInValues, Toaster};
use tidevann_shared::MARK;

use crate::console::{Console, Hand};
use crate::model::Person;

/// What is typed at the door, and how the last try went.
pub struct Door {
    state: Entity<SignInState>,
    busy: bool,
    error: Option<&'static str>,
}

impl Door {
    /// The door with the username `kept` from the last visit in its field.
    pub fn new(kept: Option<SharedString>, window: &mut Window, cx: &mut Context<Console>) -> Self {
        let state = cx.new(|cx| {
            let mut state = SignInState::new(window, cx);
            if let Some(user) = kept {
                state.recall(user, window, cx);
            }
            state
        });
        Self {
            state,
            busy: false,
            error: None,
        }
    }
}

fn knock(console: &mut Console, values: &SignInValues, window: &mut Window, cx: &mut Context<Console>) {
    let person = Person::from_word(&values.user.trim().to_lowercase()).filter(|_| values.password == "tide");
    let kept = values.kept_user();
    console.door.busy = true;
    console.door.error = None;
    cx.spawn_in(window, async move |console, cx| {
        cx.background_executor().timer(Duration::from_millis(600)).await;
        let told = console.update_in(cx, |console, window, cx| {
            console.door.busy = false;
            if person.is_some() {
                console.set_prefs(|prefs| prefs.user = person);
                console.kept_user = kept.clone();
                console.door = Door::new(kept, window, cx);
            } else {
                console.door.error = Some("That username and password do not match.");
            }
            cx.notify();
        });
        told.ok();
    })
    .detach();
}

pub fn draw(console: &Console, hand: &Hand) -> AnyElement {
    let door = &console.door;
    let page = SignIn::new("sign-in", "Tidevann", &door.state)
        .mark(MARK)
        .art(FlowLines::new())
        .eyebrow("Welcome to Tidevann")
        .description("Sign in as ada, grace, linus or margaret, with the password tide.")
        .facts([("instance", "tidevann.example.org"), ("console", "jobs and runs")])
        .remember()
        .resizable()
        .default_brand_width(console.brand_width)
        .on_brand_width(hand.hear(|console, width: &Option<Pixels>, _, _| console.brand_width = *width))
        .busy(door.busy)
        .error(door.error)
        .on_submit(hand.hear(|console, values: &SignInValues, window, cx| knock(console, values, window, cx)));
    gpui::div()
        .size_full()
        .child(page)
        .child(Toaster::new())
        .into_any_element()
}
