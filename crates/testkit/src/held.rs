//! Tests of what a part does in a window: a list of them run one after another on the main thread,
//! each over an app's view.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use gpui::{AnyElement, AnyView, App, AppContext as _, Context, IntoElement, Render, Window};
use sokkel_gpui::Appearance;

use crate::Stage;

/// A test's name and what it does.
pub type Test = (&'static str, fn());

/// Runs those of `tests` whose name holds a word of the command line, all without one, and ends
/// the program with an error where one failed.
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

/// An app's view over a state of its own, drawn by a closure.
pub struct Held<S: 'static> {
    pub state: S,
    draw: Draw<S>,
}

impl<S: 'static> Render for Held<S> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.draw)(&self.state, window, cx)
    }
}

/// A desktop's window of 600 by 500 over `state`, and the view to read or change it by.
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
