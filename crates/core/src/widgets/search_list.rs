//! The list with a search (after sokkel-ui's `AsyncSelect`, which has no spec). The options are all here, and the
//! search filters them, or the app gives them one page at a time. The search field is above the rows. A line below the
//! rows tells what the list waits for.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Div, ElementId, Entity, Focusable, KeyDownEvent, Pixels, Role, SharedString, Stateful, Subscription,
    Task, Window, div, prelude::*, px,
};
use gpui_base::input::{Input, InputEvent, InputState};

use super::menu::Highlight;
use super::select::{RowLook, letters, list_rows, option_row};
use crate::{
    Button, ControlSize, SelectOption, TextExt, TextRole, Tokens, col, icons, name_input, phrase, row, scroll_area,
    scroll_state, spinner, spoken, style_input, tokens, word,
};

/// Typing rests this long before the app is asked.
const PAUSE: Duration = Duration::from_millis(250);

/// How near its end a list is scrolled when its next page is asked for.
const NEAR: f32 = 48.0;

/// A type for the items of a list with a search.
pub trait Searched: Clone + 'static {
    fn option(&self) -> SelectOption;
}

impl Searched for SelectOption {
    fn option(&self) -> SelectOption {
        self.clone()
    }
}

/// The request to the app: the typed text, and the end of the page before (its `next`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchAsk {
    pub query: SharedString,
    pub from: Option<SharedString>,
}

/// One page of matches, and the start of the next page if there is one.
#[derive(Clone, Debug)]
pub struct SearchPage<T> {
    pub items: Vec<T>,
    pub next: Option<SharedString>,
}

pub(super) type Make<T> = Rc<dyn Fn(&SharedString, &mut App) -> Task<gpui::Result<T>>>;
type Load<T> = Rc<dyn Fn(SearchAsk, &mut App) -> Task<gpui::Result<SearchPage<T>>>>;

pub enum SearchSource<T> {
    Held(Rc<Vec<T>>),
    Asked(Load<T>),
}

impl<T> Clone for SearchSource<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Held(items) => Self::Held(items.clone()),
            Self::Asked(load) => Self::Asked(load.clone()),
        }
    }
}

impl<T: Searched> SearchSource<T> {
    /// Every item. The list shows those whose label or detail contains every typed word.
    pub fn held(items: impl IntoIterator<Item = T>) -> Self {
        Self::Held(Rc::new(items.into_iter().collect()))
    }

    /// The app answers each search. The list drops the task of an older search, and its answer with it.
    pub fn asked(load: impl Fn(SearchAsk, &mut App) -> Task<gpui::Result<SearchPage<T>>> + 'static) -> Self {
        Self::Asked(Rc::new(load))
    }
}

/// The items whose label or detail holds every word typed, in any case.
fn narrowed<T: Searched>(items: &[T], query: &str) -> Vec<T> {
    let query = query.to_lowercase();
    let holds = |item: &&T| {
        let option = item.option();
        let text = format!("{} {}", option.label, option.detail.unwrap_or_default()).to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    };
    items.iter().filter(holds).cloned().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    First,
    More,
}

/// What the app has answered so far.
struct Answer<T> {
    items: Vec<T>,
    next: Option<SharedString>,
    loading: Option<At>,
    failed: Option<At>,
    answered: bool,
}

impl<T> Default for Answer<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next: None,
            loading: None,
            failed: None,
            answered: false,
        }
    }
}

/// What the line under the list says; `Waiting` keeps the searching line's room, unseen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    NotMade,
    TypeMore,
    Failed,
    LoadingMore,
    Searching,
    Waiting,
    Empty,
}

impl<T: Searched> Answer<T> {
    /// The first page takes the items' place, a later one adds those not listed yet.
    fn land(&mut self, page: SearchPage<T>, at: At) {
        if at == At::First {
            self.items.clear();
        }
        for item in page.items {
            let id = item.option().value;
            if !self.items.iter().any(|known| known.option().value == id) {
                self.items.push(item);
            }
        }
        *self = Self {
            items: std::mem::take(&mut self.items),
            next: page.next,
            answered: true,
            ..Self::default()
        };
    }

    fn wants_more(&self) -> bool {
        self.answered && self.next.is_some() && self.loading.is_none() && self.failed.is_none()
    }

    /// Whether the list waits for the first page of what is typed.
    fn waits(&self) -> bool {
        self.loading == Some(At::First) || !self.answered
    }

    fn note(&self, slow: bool) -> Option<Note> {
        if self.failed.is_some() {
            return Some(Note::Failed);
        }
        if self.loading == Some(At::More) {
            return Some(Note::LoadingMore);
        }
        if !self.items.is_empty() {
            return None;
        }
        Some(match (slow && self.waits(), self.answered) {
            (true, _) => Note::Searching,
            (_, true) => Note::Empty,
            _ => Note::Waiting,
        })
    }
}

/// The search typed and what is known of its answer.
struct Search<T> {
    input: Entity<InputState>,
    query: SharedString,
    /// The values ticked as the list opened.
    leading: Vec<SharedString>,
    least: usize,
    load: Option<Load<T>>,
    answer: Answer<T>,
    /// The wait for a first page has run long enough to be shown.
    slow: bool,
    shown_after: Duration,
    /// The row Enter picks; none until it is first drawn over the chosen one.
    highlight: Option<Highlight>,
    page: Task<()>,
    wait: Task<()>,
    /// An option being made, and that the last could not be.
    making: Option<Task<()>>,
    not_made: bool,
    _typed: Subscription,
}

impl<T: Searched> Search<T> {
    fn new(
        source: &SearchSource<T>,
        least: usize,
        words: SharedString,
        leading: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(words));
        window.focus(&input.focus_handle(cx), cx);
        let typed = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            let query: SharedString = input.read(cx).value().trim().to_owned().into();
            if matches!(event, InputEvent::Change) && query != this.query {
                this.query = query;
                this.not_made = false;
                this.highlight = Some(Highlight::standing(Some(0)));
                this.ask(PAUSE, cx);
                cx.notify();
            }
        });
        let mut search = Self {
            input,
            query: SharedString::default(),
            leading,
            least,
            load: match source {
                SearchSource::Held(_) => None,
                SearchSource::Asked(load) => Some(load.clone()),
            },
            answer: Answer::default(),
            slow: false,
            shown_after: tokens(window, cx).duration("wait-shown"),
            highlight: None,
            page: Task::ready(()),
            wait: Task::ready(()),
            making: None,
            not_made: false,
            _typed: typed,
        };
        search.ask(Duration::ZERO, cx);
        search
    }

    fn short(&self) -> bool {
        self.query.chars().count() < self.least
    }

    fn ask(&mut self, pause: Duration, cx: &mut Context<Self>) {
        let Some(load) = self.load.clone() else { return };
        self.answer.failed = None;
        if self.short() {
            self.page = Task::ready(());
            self.settle();
            return;
        }
        // the wait counts from the first moment without an answer, over keys typed meanwhile
        if self.answer.loading != Some(At::First) {
            let shown_after = self.shown_after;
            self.wait = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(shown_after).await;
                this.update(cx, |this, cx| {
                    this.slow = true;
                    cx.notify();
                })
                .ok();
            });
        }
        self.answer.loading = Some(At::First);
        let query = self.query.clone();
        self.page = cx.spawn(async move |this, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let answer = cx.update(|cx| load(SearchAsk { query, from: None }, cx));
            let page = answer.await;
            this.update(cx, |this, cx| this.landed(At::First, page, cx)).ok();
        });
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        let Some(load) = self.load.clone().filter(|_| self.answer.wants_more()) else {
            return;
        };
        self.answer.loading = Some(At::More);
        let ask = SearchAsk {
            query: self.query.clone(),
            from: self.answer.next.clone(),
        };
        let answer = load(ask, cx);
        self.page = cx.spawn(async move |this, cx| {
            let page = answer.await;
            this.update(cx, |this, cx| this.landed(At::More, page, cx)).ok();
        });
        cx.notify();
    }

    fn again(&mut self, cx: &mut Context<Self>) {
        match self.answer.failed.take() {
            Some(At::More) => self.more(cx),
            _ => self.ask(Duration::ZERO, cx),
        }
        cx.notify();
    }

    fn landed(&mut self, at: At, page: gpui::Result<SearchPage<T>>, cx: &mut Context<Self>) {
        match page {
            Ok(page) => self.answer.land(page, at),
            Err(_) => {
                self.answer.loading = None;
                self.answer.failed = Some(at);
            }
        }
        self.settle();
        cx.notify();
    }

    /// Has the app make an option of what is typed; the search starts over once it is made.
    fn make(&mut self, make: Make<T>, pick: Pick<T>, window: &mut Window, cx: &mut Context<Self>) {
        if self.making.is_some() {
            return;
        }
        self.not_made = false;
        let made = make(&self.query, cx);
        self.making = Some(cx.spawn_in(window, async move |this, cx| {
            let made = made.await;
            this.update_in(cx, |this, window, cx| {
                this.making = None;
                match made {
                    Ok(made) => {
                        this.input.update(cx, |input, cx| input.set_value("", window, cx));
                        this.query = SharedString::default();
                        this.ask(Duration::ZERO, cx);
                        window.defer(cx, move |window, cx| pick(&made, window, cx));
                    }
                    Err(_) => this.not_made = true,
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn settle(&mut self) {
        self.answer.loading = None;
        self.wait = Task::ready(());
        self.slow = false;
    }
}

type Pick<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// The search in a popover. It gets the focus when it appears. The arrows move between the rows, and Enter or a press
/// picks one.
#[derive(IntoElement)]
pub struct SearchList<T: Searched> {
    id: ElementId,
    source: SearchSource<T>,
    chosen: Vec<SharedString>,
    look: RowLook,
    least: usize,
    height: Pixels,
    words: Option<(SharedString, SharedString)>,
    make: Option<Make<T>>,
    pick: Pick<T>,
}

impl<T: Searched> SearchList<T> {
    pub fn new(
        id: impl Into<ElementId>,
        source: SearchSource<T>,
        pick: impl Fn(&T, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            source,
            chosen: Vec::new(),
            look: RowLook::default(),
            least: 0,
            height: px(320.0),
            words: None,
            make: None,
            pick: Rc::new(pick),
        }
    }

    pub fn chosen(mut self, value: Option<SharedString>) -> Self {
        self.chosen = value.into_iter().collect();
        self
    }

    /// The rows with a check, for a list where the user picks more than one. They are first when the list opens, and
    /// keep their places while it stays open.
    pub fn ticked(mut self, values: impl IntoIterator<Item = SharedString>) -> Self {
        self.chosen = values.into_iter().collect();
        self.look.ticks = true;
        self
    }

    /// The words of the search field, and the text when nothing matches.
    pub fn words(mut self, search: impl Into<SharedString>, empty: impl Into<SharedString>) -> Self {
        self.words = Some((search.into(), empty.into()));
        self
    }

    /// Adds a row that creates an option from the typed text, if no option has that name. The list then picks the new
    /// option.
    pub fn on_create(mut self, make: impl Fn(&SharedString, &mut App) -> Task<gpui::Result<T>> + 'static) -> Self {
        self.make = Some(Rc::new(make));
        self
    }

    pub(crate) fn look(mut self, look: RowLook) -> Self {
        self.look = look;
        self
    }

    /// The minimum number of characters before the list asks the app.
    pub fn least(mut self, characters: usize) -> Self {
        self.least = characters;
        self
    }

    /// The maximum height of all of it, with the search field and the line included.
    pub fn max_height(mut self, height: Pixels) -> Self {
        self.height = height;
        self
    }
}

/// The bar with the search field of a popover.
pub fn search_bar(input: &Entity<InputState>, t: &Tokens, cx: &mut App) -> Div {
    style_input(input, t.paint("tree-select.base.rest.search"), t, cx);
    let name = input.read(cx).presentation().placeholder().clone();
    name_input(input, Role::SearchInput, name, cx);
    row()
        .flex_none()
        .h(t.target(px(36.0)))
        .px(px(10.0))
        .gap(px(8.0))
        .border_b_1()
        .when_some(t.paint("tree-select.base.rest.searchBar").rule, |bar, rule| {
            bar.border_color(rule)
        })
        .text_role(t, TextRole::Body)
        .text_size(px(t.typed(TextRole::Body).size))
        .child(
            icons::SEARCH
                .size(px(16.0))
                .ink(t.paint("tree-select.base.rest.searchIcon").ink),
        )
        .child(div().flex_1().min_w_0().child(Input::new(input)))
}

impl<T: Searched> RenderOnce for SearchList<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id;
        let search = {
            let (source, least) = (self.source.clone(), self.least);
            let leading = if self.look.ticks {
                self.chosen.clone()
            } else {
                Vec::new()
            };
            let words = self.words.as_ref().map(|(search, _)| search.clone());
            let words = words.unwrap_or_else(|| word(cx, "asyncSelect.search"));
            window.use_keyed_state((id.clone(), "search"), cx, move |window, cx| {
                Search::new(&source, least, words, leading, window, cx)
            })
        };
        // what the app's closure holds is this render's
        if let SearchSource::Asked(load) = &self.source {
            search.update(cx, |search, _| search.load = Some(load.clone()));
        }
        let scroll = scroll_state((id.clone(), "rows"), window, cx);
        let now = search.read(cx);
        let short = now.short();
        let (items, note): (Vec<T>, Option<Note>) = match &self.source {
            _ if short => (Vec::new(), Some(Note::TypeMore)),
            SearchSource::Held(items) => {
                let mut items = narrowed(items, &now.query);
                items.sort_by_key(|item| !now.leading.contains(&item.option().value));
                let note = items.is_empty().then_some(Note::Empty);
                (items, note)
            }
            SearchSource::Asked(_) => (now.answer.items.clone(), now.answer.note(now.slow)),
        };
        let (slow, input) = (now.slow || now.making.is_some(), now.input.clone());
        let mut options: Vec<SelectOption> = items.iter().map(Searched::option).collect();
        let known = matches!(self.source, SearchSource::Held(_)) || !now.answer.waits();
        let named = |option: &SelectOption| option.label.to_lowercase() == now.query.to_lowercase();
        let make = self
            .make
            .filter(|_| known && !short && !now.query.is_empty() && !options.iter().any(named));
        if make.is_some() {
            let words = phrase(cx, "asyncSelect.create", &[("text", now.query.clone().into())]);
            options.push(SelectOption::new("\u{0}make", words).icon(icons::PLUS));
        }
        let note = match note {
            _ if now.not_made => Some(Note::NotMade),
            Some(Note::Empty) if make.is_some() => None,
            note => note,
        };
        let is_chosen = |option: &SelectOption| self.chosen.contains(&option.value);
        let start = options.iter().position(is_chosen).filter(|_| !self.look.ticks);
        let at = match &now.highlight {
            Some(highlight) => highlight.at,
            None => start.or(Some(0)),
        };
        if now.highlight.is_none() && !options.is_empty() {
            search.update(cx, |search, _| search.highlight = Some(Highlight::standing(at)));
        }
        let moved = search.update(cx, |search, _| {
            search
                .highlight
                .as_mut()
                .is_some_and(|highlight| std::mem::take(&mut highlight.moved))
        });
        // a page too short to scroll, or scrolled near its end, asks for the next once it is laid out
        if search.read(cx).answer.wants_more() {
            let (search, scroll) = (search.clone(), scroll.clone());
            window.defer(cx, move |_, cx| {
                if px(NEAR) - scroll.offset().y >= scroll.max_offset().y {
                    search.update(cx, |search, cx| search.more(cx));
                }
            });
        }

        // the row past the items makes one
        let choose = {
            let (search, pick) = (search.clone(), self.pick);
            Rc::new(
                move |at: usize, window: &mut Window, cx: &mut App| match (items.get(at), &make) {
                    (Some(item), _) => pick(item, window, cx),
                    (None, Some(make)) => {
                        let (make, pick) = (make.clone(), pick.clone());
                        search.update(cx, |search, cx| search.make(make, pick, window, cx))
                    }
                    (None, None) => {}
                },
            )
        };
        let keys = {
            let (search, choose) = (search.clone(), choose.clone());
            let takes: Vec<bool> = options.iter().map(|option| !option.disabled).collect();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                match event.keystroke.key.as_str() {
                    "enter" => {
                        let at = search.read(cx).highlight.as_ref().and_then(|highlight| highlight.at);
                        if let Some(at) = at.filter(|at| takes.get(*at) == Some(&true)) {
                            choose(at, window, cx);
                        }
                    }
                    key @ ("down" | "up") => search.update(cx, |search, cx| {
                        let highlight = search.highlight.get_or_insert_default();
                        highlight.step(key == "down", &takes);
                        cx.notify();
                    }),
                    _ => return,
                }
                cx.stop_propagation();
            }
        };
        let rows = {
            let widest = options.iter().max_by_key(|option| letters(option)).cloned();
            let (count, reveal) = (options.len(), at.filter(|at| moved && *at < options.len()));
            let (search, look, chosen, t) = (search.clone(), self.look, self.chosen.clone(), t.clone());
            let plain = RowLook { ticks: false, ..look };
            let draw = move |i: usize| {
                let option = &options[i];
                let lit = at == Some(i) && !option.disabled;
                let look = if option.value.starts_with('\0') { plain } else { look };
                let line = option_row(i, option, lit, chosen.contains(&option.value), look, &t);
                let (search, choose) = (search.clone(), choose.clone());
                line.when(!option.disabled, |line| {
                    line.on_hover(move |on, _, cx| {
                        search.update(cx, |search, cx| {
                            let highlight = search.highlight.get_or_insert_default();
                            if *on && highlight.at != Some(i) {
                                highlight.at = Some(i);
                                cx.notify();
                            }
                        })
                    })
                    .on_click(move |_, window, cx| choose(i, window, cx))
                })
                .into_any_element()
            };
            list_rows(&id, count, widest.as_ref(), reveal, &scroll, draw, window, cx)
        };
        let line = note.map(|note| {
            let empty = self.words.as_ref().map(|(_, empty)| empty.clone());
            let line = self::line(&id, note, empty, self.least, &search, &t, cx);
            line.when(!rows.is_empty(), |line| {
                line.border_t_1().border_color(t.color("border"))
            })
        });
        let muted = t.color("muted-foreground");
        col()
            .id(id.clone())
            .min_h_0()
            .max_h(self.height)
            .on_key_down(keys)
            .child(search_bar(&input, &t, cx).when(slow, |bar| {
                bar.child(
                    div()
                        .flex_none()
                        .text_color(muted)
                        .child(spinner((id.clone(), "slow"), px(14.0))),
                )
            }))
            .when(!rows.is_empty(), |list| {
                list.child(
                    scroll_area((id.clone(), "rows"), window, cx, |area| {
                        area.role(Role::ListBox).p(px(4.0)).children(rows)
                    })
                    .flex_shrink(1.0),
                )
            })
            .children(line)
    }
}

/// What the list has to say under its rows.
fn line<T: Searched>(
    id: &ElementId,
    note: Note,
    empty: Option<SharedString>,
    least: usize,
    search: &Entity<Search<T>>,
    t: &Tokens,
    cx: &App,
) -> Stateful<Div> {
    let words = match note {
        Note::NotMade => word(cx, "asyncSelect.createFailed"),
        Note::TypeMore => phrase(cx, "asyncSelect.typeMore", &[("characters", least.into())]),
        Note::Failed => word(cx, "asyncSelect.failed"),
        Note::LoadingMore => word(cx, "asyncSelect.loadingMore"),
        Note::Searching | Note::Waiting => word(cx, "asyncSelect.loading"),
        Note::Empty => empty.unwrap_or_else(|| word(cx, "asyncSelect.empty")),
    };
    let failed = note == Note::Failed;
    let critical = failed || note == Note::NotMade;
    let search = search.clone();
    row()
        .id((id.clone(), "line"))
        .flex_none()
        .min_h(px(36.0))
        .px(px(12.0))
        .py(px(8.0))
        .gap(px(8.0))
        .text_role(t, TextRole::Body)
        .text_color(t.color(if critical { "critical" } else { "muted-foreground" }))
        .when(note == Note::Waiting, |line| line.invisible())
        .when(note == Note::LoadingMore, |line| {
            line.child(spinner((id.clone(), "more"), px(14.0)))
        })
        .child(
            div()
                .when(failed, |words| words.flex_1())
                .min_w_0()
                .child(spoken("said", words.clone()).around(words)),
        )
        .when(failed, |line| {
            line.child(
                Button::new((id.clone(), "again"), word(cx, "asyncSelect.retry"))
                    .ghost()
                    .ink(t.color("foreground"))
                    .size(ControlSize::Xs)
                    .icon(icons::ROTATE_CW)
                    .on_click(move |_, _, cx| search.update(cx, |search, cx| search.again(cx))),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(ids: &[&'static str], next: Option<&'static str>) -> SearchPage<SelectOption> {
        SearchPage {
            items: ids.iter().map(|id| SelectOption::from(*id)).collect(),
            next: next.map(Into::into),
        }
    }

    fn listed(answer: &Answer<SelectOption>) -> Vec<&str> {
        answer.items.iter().map(|item| item.value.as_ref()).collect()
    }

    #[test]
    fn a_page_replaces_or_adds_what_is_not_listed() {
        let mut answer = Answer::default();
        assert!(answer.waits() && !answer.wants_more());
        answer.land(page(&["ada", "grace"], Some("2")), At::First);
        assert!(answer.wants_more() && !answer.waits());
        answer.land(page(&["grace", "linus"], None), At::More);
        assert_eq!(listed(&answer), ["ada", "grace", "linus"]);
        assert!(!answer.wants_more(), "that was the last page");
        answer.land(page(&["margaret"], None), At::First);
        assert_eq!(listed(&answer), ["margaret"]);
    }

    #[test]
    fn the_line_says_what_is_waited_for() {
        let mut answer = Answer::<SelectOption>::default();
        assert_eq!(answer.note(false), Some(Note::Waiting), "room, until the wait is slow");
        assert_eq!(answer.note(true), Some(Note::Searching));
        answer.land(page(&[], None), At::First);
        assert_eq!(answer.note(false), Some(Note::Empty));
        answer.loading = Some(At::First);
        assert_eq!(answer.note(false), Some(Note::Empty), "the last answer stays");
        answer.land(page(&["ada"], Some("2")), At::First);
        assert_eq!(answer.note(false), None);
        answer.loading = Some(At::More);
        assert_eq!(answer.note(false), Some(Note::LoadingMore));
        answer.failed = Some(At::More);
        assert_eq!(answer.note(false), Some(Note::Failed));
        assert!(!answer.wants_more());
    }

    #[test]
    fn held_items_are_narrowed_by_every_word() {
        let items = [
            SelectOption::new("nightly-export", "Nightly export").detail("harbor"),
            SelectOption::new("sync-inventory", "Sync inventory").detail("juniper"),
        ];
        let found = |query: &str| narrowed(&items, query).len();
        assert_eq!((found(""), found("HARBOR night"), found("harbor sync")), (2, 1, 0));
    }
}
