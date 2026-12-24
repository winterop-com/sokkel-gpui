//! The pages, and what each remembers while it is open.

pub mod capture;
pub mod cases;
pub mod entities;
pub mod entity;
pub mod evidence;
mod graph;
pub mod map;
pub mod notes;
mod overview;
mod report;
pub mod search;
mod sources;
mod timeline;

use std::rc::Rc;

use gpui::{AnyElement, Context, Div, ImageSource, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Icon, TextExt, TextRole, Tokens, Weight, col};

use crate::app::{Casework, Hand, Place};
use crate::desk::CaseView;
use crate::model::EntityKind;

/// The state of the page shown.
#[derive(Default)]
pub struct Open {
    /// The kind of entity the list, or the graph, is narrowed to.
    pub kind: Option<EntityKind>,
    pub evidence: evidence::Shown,
    pub timeline: timeline::Shown,
    pub map: Option<map::Map>,
    /// The name and the size of the report last exported.
    pub exported: Option<SharedString>,
}

impl Open {
    pub fn at(place: &Place, cx: &mut Context<Casework>) -> Self {
        let map = match place {
            Place::Case(view, "map") => Some(map::Map::new(&view.row, cx)),
            _ => None,
        };
        Self { map, ..Self::default() }
    }
}

/// The state of the panel beside the page, for the one row it shows.
#[derive(Default)]
pub struct Beside {
    /// The capture's picture, once it is drawn.
    pub picture: Option<ImageSource>,
    /// Whether the content still hashed to what was kept, once checked.
    pub checked: Option<bool>,
    /// The mark chosen on the picture, and the one just drawn, whose name is typed.
    pub mark: Option<SharedString>,
    pub naming: Option<SharedString>,
}

/// A name with a line about it in the muted ink, as a cell of a table has them.
pub fn two_lines(name: impl IntoElement, about: impl Into<SharedString>, t: &Tokens) -> Div {
    let about = div()
        .truncate()
        .text_color(t.color("muted-foreground"))
        .child(about.into());
    col().min_w_0().child(div().truncate().child(name)).child(about)
}

pub fn strong(name: &SharedString, t: &Tokens) -> Div {
    div().truncate().weight(t, Weight::Medium).child(name.clone())
}

pub fn muted(words: impl Into<SharedString>, t: &Tokens) -> Div {
    let words = div().text_color(t.color("muted-foreground")).child(words.into());
    words.text_role(t, TextRole::Body)
}

/// What a row is, before its name.
pub fn quiet_icon(icon: Icon, t: &Tokens) -> Div {
    div()
        .flex_none()
        .text_color(t.color("muted-foreground"))
        .child(icon.size(px(16.0)))
}

/// A section of a case.
pub fn draw(
    app: &mut Casework,
    view: &Rc<CaseView>,
    section: &str,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Casework>,
) -> AnyElement {
    let item = app.item();
    match section {
        "entities" => entities::draw(app, view, item, hand).into_any_element(),
        "evidence" => evidence::draw(app, view, item, hand, cx).into_any_element(),
        "graph" => graph::draw(app, view, hand).into_any_element(),
        "timeline" => timeline::draw(app, view, hand, cx).into_any_element(),
        "map" => map::draw(app, view, item, hand, window, cx).into_any_element(),
        "notes" => match item {
            Some(note) => notes::note(app, view, &note, hand, window, cx).into_any_element(),
            None => notes::list(view, hand, cx).into_any_element(),
        },
        "sources" => sources::draw(app, view, hand, cx).into_any_element(),
        "report" => report::draw(app, view, hand, cx).into_any_element(),
        _ => overview::draw(app, view, hand, window, cx).into_any_element(),
    }
}
