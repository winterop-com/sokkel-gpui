//! What each page holds while it is open, made anew when the address leads to another.

pub mod board;
pub mod boards;
pub mod builder;
pub mod charts;
pub mod dataset;
pub mod datasets;
pub mod shared;

use gpui::{App, Context, Entity, Window};
use sokkel_gpui::{InputState, SearchField};
use tidevann_shared::Frame;

use crate::app::Visualizer;

pub enum Page {
    /// The address leads elsewhere, and what it shows is not made yet.
    Unmade,
    Missing,
    Datasets(Listing),
    Dataset(Box<dataset::Desk>),
    Builder(Box<builder::Builder>),
    Charts(Listing),
    Boards,
    Board(board::Desk),
    Shared(Box<shared::Opened>),
}

/// A table searched by its rows' words.
pub struct Listing(Entity<InputState>);

impl Listing {
    fn new(window: &mut Window, cx: &mut Context<Visualizer>) -> Self {
        Self(Frame::input(window, cx))
    }

    fn wanted(&self, cx: &App) -> String {
        self.0.read(cx).value().trim().to_lowercase()
    }

    fn field(&self) -> SearchField {
        SearchField::new(&self.0).placeholder("Search")
    }
}

impl Visualizer {
    pub fn make_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Page {
        let shown = self.shown().map(str::to_owned);
        match (self.frame.page(), shown) {
            ("datasets", None) => Page::Datasets(Listing::new(window, cx)),
            ("datasets", Some(_)) => Page::Dataset(Box::new(dataset::Desk::new(window, cx))),
            ("build", from) => Page::Builder(Box::new(self.new_chart(from.as_deref(), window, cx))),
            ("charts", None) => Page::Charts(Listing::new(window, cx)),
            ("charts", Some(id)) => match self.charts.get(&id).cloned() {
                Some(chart) => Page::Builder(Box::new(self.saved_chart(chart, window, cx))),
                None => Page::Missing,
            },
            ("boards", None) => Page::Boards,
            ("boards", Some(_)) => Page::Board(self.open_board()),
            ("shared", Some(_)) => Page::Shared(Box::new(self.read_link(cx))),
            _ => Page::Missing,
        }
    }
}
