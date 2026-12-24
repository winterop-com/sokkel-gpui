//! Where a press on a link goes: to the app's own opener, or without one to the system's browser.

use std::rc::Rc;

use gpui::{App, Global, Window};

type Open = Rc<dyn Fn(&str, &mut Window, &mut App)>;

struct Links(Open);

impl Global for Links {}

/// Hears every link the library's parts follow, for an app that has pages of its own.
pub fn set_link_opener(cx: &mut App, open: impl Fn(&str, &mut Window, &mut App) + 'static) {
    cx.set_global(Links(Rc::new(open)));
}

/// Follows a link as every part does.
pub fn open_link(href: &str, window: &mut Window, cx: &mut App) {
    match cx.try_global::<Links>().map(|links| links.0.clone()) {
        Some(open) => open(href, window, cx),
        None => cx.open_url(href),
    }
}
