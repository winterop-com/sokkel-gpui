//! Tests of the behavior of a part in a window. A list of tests runs one after another on the main
//! thread, each with a view of an app.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use gpui::{AnyElement, AnyView, App, AppContext as _, Context, IntoElement, Render, Window};
use sokkel_gpui::Appearance;

use crate::Stage;

/// The name of a test and its function.
pub type Test = (&'static str, fn());

/// Runs the tests of `tests` whose name contains a word of the command line, or all tests without a
/// word. If one fails, it ends the program with an error.
pub fn run(tests: &[Test]) {
    let only: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = Vec::new();
    let mut count = 0;
    for (name, test) in tests {
        if !only.is_empty() && !only.iter().any(|word| name.contains(word.as_str())) {
            continue;
        }
        count += 1;
        if catch_unwind(AssertUnwindSafe(test)).is_err() {
            failed.push(name);
        }
    }
    println!("{count} tests in a window, {} failed", failed.len());
    for name in &failed {
        println!("  {name}");
    }
    if !failed.is_empty() {
        std::process::exit(1);
    }
}

type Draw<S> = Box<dyn Fn(&S, &mut Window, &mut Context<Held<S>>) -> AnyElement>;

/// A view of an app with its own state, which a closure draws.
pub struct Held<S: 'static> {
    pub state: S,
    draw: Draw<S>,
}

impl<S: 'static> Render for Held<S> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.draw)(&self.state, window, cx)
    }
}

/// A desktop window of 600 by 500 with `state`, and the view through which a test reads or changes
/// it.
pub fn stage<S: 'static, E: IntoElement>(
    state: S,
    draw: impl Fn(&S, &mut Window, &mut Context<Held<S>>) -> E + 'static,
) -> (Stage, gpui::Entity<Held<S>>) {
    let held = Rc::new(RefCell::new(None));
    let out = held.clone();
    let mut stage = Stage::new(
        (600.0, 500.0),
        false,
        Appearance::default(),
        move |_: &mut Window, cx: &mut App| -> AnyView {
            let draw: Draw<S> = Box::new(move |state, window, cx| draw(state, window, cx).into_any_element());
            let view = cx.new(|_| Held { state, draw });
            *out.borrow_mut() = Some(view.clone());
            view.into()
        },
    );
    stage.activate();
    let view = held.borrow_mut().take().expect("the view is built");
    (stage, view)
}
