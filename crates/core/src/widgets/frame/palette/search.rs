//! The app's own search in the palette: what it finds stands under the commands.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, SharedString, Task, Window};

use super::PaletteState;
use super::commands::PaletteGroup;

type Ask = Rc<dyn Fn(&SharedString, &mut App) -> Task<gpui::Result<Vec<PaletteGroup>>>>;
pub(super) type SeeAll = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// What there is, found by the same query as what there is to do.
#[derive(Clone)]
pub struct PaletteSearch {
    ask: Ask,
    pub(super) see_all: Option<SeeAll>,
    least: usize,
    pause: Duration,
}

impl PaletteSearch {
    /// `ask` answers a query with a group for each kind found: a command with a `detail` or an
    /// `artwork` stands as a search result does, and running it opens what was found. An older
    /// query's task is dropped, which stops it.
    pub fn new(ask: impl Fn(&SharedString, &mut App) -> Task<gpui::Result<Vec<PaletteGroup>>> + 'static) -> Self {
        Self {
            ask: Rc::new(ask),
            see_all: None,
            least: 1,
            pause: Duration::from_millis(150),
        }
    }

    /// Ends the results with a row that takes the query to the app's page of results.
    pub fn on_see_all(mut self, see_all: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.see_all = Some(Rc::new(see_all));
        self
    }

    /// The fewest characters the app is asked with, 1 without it.
    pub fn least(mut self, characters: usize) -> Self {
        self.least = characters;
        self
    }

    /// The rest in typing before a changed query is asked, 150 ms without it; none asks each at once.
    pub fn pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }
}

/// Where the search stands with what is typed.
#[derive(Default)]
pub(super) struct Found {
    pub search: Option<PaletteSearch>,
    query: SharedString,
    /// The groups of the query answered last, which may be an older one.
    pub groups: Vec<PaletteGroup>,
    waits: bool,
    /// The wait has run long enough to be shown.
    pub slow: bool,
    pub failed: bool,
    page: Option<Task<()>>,
    wait: Option<Task<()>>,
}

impl Found {
    /// The results are an older query's, and out of reach.
    pub fn stale(&self) -> bool {
        self.waits
    }

    /// Nothing is known yet to say that nothing was found.
    pub fn searching(&self) -> bool {
        self.waits && self.slow && self.groups.is_empty()
    }
}

impl PaletteState {
    /// Asks for `query`, at once where nothing was asked before it.
    pub(super) fn find(&mut self, query: &str, shown_after: Duration, cx: &mut Context<Self>) {
        let found = &mut self.found;
        let Some(search) = found.search.clone() else { return };
        let query = SharedString::from(query.trim().to_owned());
        if query == found.query {
            return;
        }
        let first = found.query.is_empty();
        if query.chars().count() < search.least.max(1) {
            *found = Found {
                search: Some(search),
                ..Found::default()
            };
            return;
        }
        found.query = query;
        self.ask(if first { Duration::ZERO } else { search.pause }, shown_after, cx);
    }

    pub(super) fn ask(&mut self, pause: Duration, shown_after: Duration, cx: &mut Context<Self>) {
        let found = &mut self.found;
        let Some(ask) = found.search.as_ref().map(|search| search.ask.clone()) else {
            return;
        };
        found.failed = false;
        // the wait counts from the first moment without an answer, over keys typed meanwhile
        if !found.waits {
            found.wait = Some(cx.spawn(async move |state, cx| {
                cx.background_executor().timer(shown_after).await;
                state
                    .update(cx, |state, cx| {
                        state.found.slow = true;
                        cx.notify();
                    })
                    .ok();
            }));
        }
        found.waits = true;
        let query = found.query.clone();
        found.page = Some(cx.spawn(async move |state, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let answer = cx.update(|cx| ask(&query, cx)).await;
            state
                .update(cx, |state, cx| {
                    let found = &mut state.found;
                    (found.waits, found.slow, found.wait) = (false, false, None);
                    found.failed = answer.is_err();
                    found.groups = answer.unwrap_or_default();
                    for command in found.groups.iter_mut().flat_map(|group| &mut group.commands) {
                        // known apart from a command of the same name
                        command.id = format!("search {}", command.id).into();
                        command.found_by = Some(found.query.clone());
                    }
                    found.groups.retain(|group| !group.commands.is_empty());
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
    }
}
