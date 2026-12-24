mod call;
mod find;
mod lists;
mod people;
mod talk;

use gpui::{AnyElement, Context, IntoElement, Window, div, prelude::*};
use sokkel_gpui::{NotFound, ShellPage, col, tokens};
use tidevann_shared::Demo as _;

pub use find::searched;

use crate::app::{Chat, Hand, Place};

/// The page the address names.
pub fn draw(app: &mut Chat, hand: &Hand, window: &mut Window, cx: &mut Context<Chat>) -> AnyElement {
    let page = match app.place() {
        Place::Talk { id, view, .. } => {
            return div()
                .size_full()
                .children(talk::draw(app, &id, view, hand, window, cx))
                .into_any_element();
        }
        Place::Threads => lists::threads(app, hand, cx),
        Place::Saved => lists::saved(app, hand, cx),
        Place::People => people::everyone(app, hand),
        Place::Profile(person) => people::profile(app, person, hand, cx),
        Place::Search => find::draw(app, hand, cx),
        Place::Call => call::draw(app, hand, cx),
        Place::Missing => {
            let home = hand.press(|app, _, _| app.go(""));
            let missing = NotFound::new("missing", app.frame.path.join("/")).on_home(home);
            vec![missing.into_any_element()]
        }
    };
    let gap = tokens(window, cx).density("section-gap");
    ShellPage::new()
        .child(col().w_full().gap(gap).children(page))
        .into_any_element()
}

/// A page's head over what it holds.
fn page(head: impl IntoElement, rest: impl IntoElement) -> Vec<AnyElement> {
    vec![head.into_any_element(), rest.into_any_element()]
}
