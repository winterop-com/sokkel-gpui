//! The pages, each drawn from the app's state and from what it holds while it is open.

mod count_grid;
mod fill;
mod forms;
mod health;
mod household;
mod households;
mod layout;
mod overview;
pub mod palette;
mod places;
mod playground;
mod receipt;
mod responses;
mod server;
pub mod settings;

pub use receipt::{Register, question};

use std::any::Any;

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Button, ControlSize, Icon, ShellPage, TextExt, TextRole, icons, tokens};

use crate::app::{Hand, Records};

/// What a page holds while it is open: a search, what is typed, what is asked.
pub struct Open(Box<dyn Any>);

impl Open {
    /// Nothing: a page that only shows.
    pub fn plain() -> Self {
        Self(Box::new(()))
    }

    /// The state the page at the app's address starts with.
    pub fn at(app: &mut Records, window: &mut Window, cx: &mut Context<Records>) -> Self {
        let path: Vec<String> = app.frame.path.clone();
        let words: Vec<&str> = path.iter().map(String::as_str).collect();
        match words[..] {
            ["forms", id, "layout"] => Self(Box::new(layout::Layout::new(id))),
            ["forms", id, "for", household] => Self::fill(app, id, Some(household), window, cx),
            ["forms", id, ..] => Self::fill(app, id, None, window, cx),
            ["responses", id] if id != "in" => Self(Box::new(receipt::Acts::default())),
            ["responses", ..] => Self(Box::new(responses::Listing::new(window, cx))),
            ["people", _] => Self(Box::new(household::Asked::default())),
            ["people"] => Self(Box::new(households::Listing::new(window, cx))),
            ["places", ..] => Self(Box::new(places::Places::new(window, cx))),
            ["playground"] => Self(Box::new(playground::start(app, window, cx))),
            ["health"] => Self(Box::new(health::Checked::new(app, window, cx))),
            _ => Self::plain(),
        }
    }

    fn fill(app: &Records, id: &str, household: Option<&str>, window: &mut Window, cx: &mut Context<Records>) -> Self {
        match fill::Fill::new(app, id, household, window, cx) {
            Some(fill) => Self(Box::new(fill)),
            None => Self::plain(),
        }
    }
}

impl Records {
    /// What the page shown holds, where it is the page that holds an `S`.
    pub fn held_by<S: 'static>(&self) -> Option<&S> {
        self.open.0.downcast_ref()
    }

    pub fn holds<S: 'static>(&mut self) -> Option<&mut S> {
        self.open.0.downcast_mut()
    }
}

/// Hears a value for what the page holds.
fn hear<S: 'static, T: ToOwned + ?Sized>(
    hand: &Hand,
    hear: impl Fn(&mut S, &T) + 'static,
) -> impl Fn(&T, &mut Window, &mut App) + 'static
where
    T::Owned: 'static,
{
    hand.hear(move |app, value: &T, _, _| {
        if let Some(state) = app.holds::<S>() {
            hear(state, value);
        }
    })
}

/// The page the address names.
pub fn draw(app: &Records, hand: &Hand, window: &mut Window, cx: &mut Context<Records>) -> AnyElement {
    let path: Vec<&str> = app.frame.path.iter().map(String::as_str).collect();
    if path.first() == Some(&"places") {
        return places::draw(app, &path[1..].join("/"), hand, window, cx).into_any_element();
    }
    let page = match path[..] {
        ["forms", id, "layout"] => layout::draw(app, id, hand),
        ["forms", id, ..] => fill::draw(app, id, hand, window, cx),
        ["forms"] => forms::draw(hand, window, cx),
        ["responses", id] if id != "in" => receipt::draw(app, id, hand, window, cx),
        ["responses", ..] => responses::draw(app, path.get(2).copied(), hand, window, cx),
        ["people", id, ..] => household::draw(app, id, hand, window, cx),
        ["people"] => households::draw(app, hand, cx),
        ["playground"] => playground::draw(app, hand, cx),
        ["server"] => server::draw(window, cx),
        ["health"] => health::draw(app, hand, window, cx),
        _ => overview::draw(app, hand, window, cx),
    };
    page.into_any_element()
}

/// What the foot says of the page; the pages that say nothing have none.
pub fn foot(app: &Records, cx: &App) -> Option<String> {
    let path: Vec<&str> = app.frame.path.iter().map(String::as_str).collect();
    match path[..] {
        ["forms", id, "layout"] => layout::foot(app, id),
        ["forms", _, ..] => fill::foot(app),
        ["responses", id] if id != "in" => receipt::foot(app, id, cx),
        ["people", id] => household::foot(app, id, cx),
        ["playground"] => Some(playground::foot(app)),
        _ => None,
    }
}

/// A line of quiet words where there is nothing to show.
fn quiet(words: impl Into<SharedString>, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    div()
        .text_role(&t, TextRole::Help)
        .text_color(t.color("muted-foreground"))
        .child(words.into())
}

/// A small button that goes to an address, an arrow at its end.
fn goes(id: &'static str, label: &'static str, icon: Icon, path: impl Into<String>, hand: &Hand) -> Button {
    let go = hand.go(path);
    Button::new(id, label)
        .size(ControlSize::Sm)
        .outline()
        .icon_end(icon)
        .on_click(move |_, window, cx| go(window, cx))
}

/// A page that shows nothing but why.
fn lost(title: &'static str, trail: [sokkel_gpui::Crumb; 2], why: String) -> ShellPage {
    ShellPage::new()
        .child(sokkel_gpui::PageHeader::new("header", title).trail(trail))
        .child(sokkel_gpui::PageState::failed("missing", why).outcome(sokkel_gpui::ReadOutcome::Status(404)))
}

/// The room between the sections of a column: a page's own.
const GAP: gpui::Pixels = px(24.0);

const ARROW: Icon = icons::ARROW_RIGHT;
