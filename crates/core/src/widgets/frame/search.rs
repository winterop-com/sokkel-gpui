//! The one search of a page (after sokkel-ui's `Search`, which has no spec). The typed text goes to the app, and the
//! results show in a list below the field, in groups by kind.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, Focusable as _, KeyDownEvent, MouseButton, Pixels, Role,
    ScrollHandle, SharedString, Stateful, Subscription, Task, Window, div, prelude::*, px,
};
use gpui_base::input::{MoveEnd, MoveHome};

use crate::widgets::values::Change;
use crate::{
    GroupLabel, InputEvent, InputState, PaintExt, Place, SearchField, SearchGroup, SearchHit, SearchResult, TextExt,
    TextRole, Tokens, Weight, attach, col, icons, marked_words, phrase, popup_surface, probe, row, scroll_area,
    scroll_state, spinner, spoken, tokens, word,
};

type Ask = Rc<dyn Fn(&SharedString, &mut App) -> Task<gpui::Result<Vec<SearchGroup>>>>;
type Preview = Rc<dyn Fn(&SearchHit, &mut Window, &mut App) -> Option<AnyElement>>;

/// The popover's width from which a preview stands beside the list.
const PREVIEWED: Pixels = px(576.0);

#[derive(IntoElement)]
pub struct Search {
    id: ElementId,
    ask: Ask,
    open: Option<Change<SearchHit>>,
    see_all: Option<Change<SharedString>>,
    preview: Option<Preview>,
    placeholder: Option<SharedString>,
    query: SharedString,
    default_open: bool,
    pause: Duration,
    least: usize,
    shortcut: bool,
}

impl Search {
    /// `ask` returns the results for a query, by kind. The search drops the task of an older query, which stops it.
    pub fn new(
        id: impl Into<ElementId>,
        ask: impl Fn(&SharedString, &mut App) -> Task<gpui::Result<Vec<SearchGroup>>> + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            ask: Rc::new(ask),
            open: None,
            see_all: None,
            preview: None,
            placeholder: None,
            query: SharedString::default(),
            default_open: false,
            pause: Duration::from_millis(150),
            least: 1,
            shortcut: true,
        }
    }

    /// Called with the chosen result, when the list closes.
    pub fn on_open(mut self, open: impl Fn(&SearchHit, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Adds a row at the end of the list that opens the app's page of results for the query.
    pub fn on_see_all(mut self, see_all: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.see_all = Some(Rc::new(see_all));
        self
    }

    /// The content beside the list for the highlighted result, if there is sufficient space.
    pub fn preview<E: IntoElement>(
        mut self,
        preview: impl Fn(&SearchHit, &mut Window, &mut App) -> Option<E> + 'static,
    ) -> Self {
        self.preview = Some(Rc::new(move |hit, window, cx| {
            preview(hit, window, cx).map(IntoElement::into_any_element)
        }));
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The text in the field at the start.
    pub fn default_query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    /// Starts with the focus and with an open list.
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// The time without typing before the search asks for a changed query. The default is 150 ms.
    pub fn pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    /// The minimum number of characters before the search asks the app. The default is 1.
    pub fn least(mut self, characters: usize) -> Self {
        self.least = characters;
        self
    }

    /// Whether `/` moves the focus here from any place in the window.
    pub fn shortcut(mut self, shortcut: bool) -> Self {
        self.shortcut = shortcut;
        self
    }
}

/// What a row of the list does.
#[derive(Clone)]
enum Choice {
    Open(SearchHit),
    Retry,
    SeeAll,
}

/// The search between frames; `ask`, `open` and `see_all` are the part's as it was last drawn.
struct Searching {
    input: Entity<InputState>,
    ask: Ask,
    open: Option<Change<SearchHit>>,
    see_all: Option<Change<SharedString>>,
    pause: Duration,
    least: usize,
    shown_after: Duration,
    query: SharedString,
    groups: Vec<SearchGroup>,
    /// The query the groups, or the failure, answer.
    answered: Option<SharedString>,
    failed: bool,
    /// The wait has run long enough to be shown.
    slow: bool,
    shown: bool,
    lit: usize,
    list: ScrollHandle,
    answer: Task<()>,
    wait: Task<()>,
    _typed: Subscription,
}

impl Searching {
    fn new(part: &Search, shown_after: Duration, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = part.query.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(query.clone()));
        if part.default_open {
            window.focus(&input.focus_handle(cx), cx);
        }
        let typed = cx.subscribe(&input, |this, input, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let query: SharedString = input.read(cx).value().trim().to_owned().into();
                this.shown = true;
                if query != this.query {
                    this.query = query;
                    this.find(cx);
                }
                cx.notify();
            }
            InputEvent::Blur => {
                this.shown = false;
                cx.notify();
            }
            _ => {}
        });
        let mut new = Self {
            input,
            ask: part.ask.clone(),
            open: None,
            see_all: None,
            pause: part.pause,
            least: part.least.max(1),
            shown_after,
            query: query.trim().to_owned().into(),
            groups: Vec::new(),
            answered: None,
            failed: false,
            slow: false,
            shown: part.default_open,
            lit: 0,
            list: ScrollHandle::new(),
            answer: Task::ready(()),
            wait: Task::ready(()),
            _typed: typed,
        };
        if new.shown {
            new.find(cx);
        }
        new
    }

    fn is_short(&self) -> bool {
        self.query.chars().count() < self.least
    }

    /// The results listed are an older query's, and out of reach.
    fn stale(&self) -> bool {
        self.answered.as_ref() != Some(&self.query)
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        if !self.shown {
            self.shown = true;
            self.find(cx);
            cx.notify();
        }
    }

    /// Asks for what is typed, unless it is answered: at once the first time, then after a rest.
    fn find(&mut self, cx: &mut Context<Self>) {
        if self.is_short() || !self.stale() {
            (self.answer, self.wait, self.slow) = (Task::ready(()), Task::ready(()), false);
            return;
        }
        let pause = if self.answered.is_some() {
            self.pause
        } else {
            Duration::ZERO
        };
        let (query, ask) = (self.query.clone(), self.ask.clone());
        self.answer = cx.spawn(async move |this, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let answer = cx.update(|cx| ask(&query, cx)).await;
            this.update(cx, |this, cx| {
                this.failed = answer.is_err();
                this.groups = answer.unwrap_or_default();
                this.groups.retain(|group| !group.results.is_empty());
                this.answered = Some(query);
                (this.lit, this.slow, this.wait) = (0, false, Task::ready(()));
                this.list.scroll_to_item(0);
                cx.notify();
            })
            .ok();
        });
        if !self.slow {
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
    }

    /// What can be chosen, in the order drawn.
    fn choices(&self) -> Vec<Choice> {
        let mut choices = Vec::new();
        if !self.stale() {
            if self.failed {
                choices.push(Choice::Retry);
            }
            for group in &self.groups {
                choices.extend(group.results.iter().map(|result| {
                    Choice::Open(SearchHit {
                        kind: group.kind.clone(),
                        result: result.clone(),
                    })
                }));
            }
        }
        if self.see_all.is_some() {
            choices.push(Choice::SeeAll);
        }
        choices
    }

    /// The place of a result among the list's children: each group's title stands before it.
    fn child_of(&self, nth: usize) -> usize {
        let mut left = nth;
        for (i, group) in self.groups.iter().enumerate() {
            if left < group.results.len() {
                // the first of a group brings the title with it
                return nth + i + usize::from(left > 0);
            }
            left -= group.results.len();
        }
        nth + self.groups.len()
    }

    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choice) = self.choices().get(at).cloned() else {
            return;
        };
        self.shown = matches!(choice, Choice::Retry);
        cx.notify();
        match choice {
            Choice::Retry => {
                (self.answered, self.failed) = (None, false);
                self.find(cx);
            }
            Choice::Open(hit) => {
                if let Some(open) = self.open.clone() {
                    window.defer(cx, move |window, cx| open(&hit, window, cx));
                }
            }
            Choice::SeeAll => {
                if let Some(see_all) = self.see_all.clone() {
                    let query = self.query.clone();
                    window.defer(cx, move |window, cx| see_all(&query, window, cx));
                }
            }
        }
    }

    /// What a key does while the field has the focus; false for one that is not the list's.
    fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.shown || self.query.is_empty() {
            if key == "down" && !self.shown {
                self.show(cx);
                return true;
            }
            return false;
        }
        let count = if self.is_short() { 0 } else { self.choices().len() };
        let last = count.saturating_sub(1);
        let to = match key {
            "escape" => {
                self.shown = false;
                cx.notify();
                return true;
            }
            _ if count == 0 => return false,
            "enter" => {
                self.choose(self.lit.min(last), window, cx);
                return true;
            }
            "down" => (self.lit + 1).min(last),
            "up" => self.lit.min(last).saturating_sub(1),
            "home" => 0,
            "end" => last,
            _ => return false,
        };
        self.lit = to;
        self.list.scroll_to_item(self.child_of(to));
        cx.notify();
        true
    }
}

impl RenderOnce for Search {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shown_after = t.duration("wait-shown");
        let state = window.use_keyed_state((self.id.clone(), "search"), cx, |window, cx| {
            Searching::new(&self, shown_after, window, cx)
        });
        state.update(cx, |state, _| {
            state.ask = self.ask;
            state.open = self.open;
            state.see_all = self.see_all;
            (state.pause, state.least) = (self.pause, self.least.max(1));
        });
        let input = state.read(cx).input.clone();
        let field = SearchField::new(&input).shortcut(self.shortcut);
        let field = match self.placeholder {
            Some(words) => field.placeholder(words),
            None => field.placeholder(word(cx, "search.placeholder")),
        };
        let place = Place::default().gap(px(6.0));
        let shown = {
            let now = state.read(cx);
            now.shown && !now.query.is_empty() && input.focus_handle(cx).is_focused(window)
        };
        let field = attach(field).place(place);
        let field = if shown {
            let (state, preview) = (state.clone(), self.preview);
            field.hangs().popup(move |room, window, cx| {
                let most = if preview.is_some() { px(736.0) } else { px(512.0) };
                let width = most.min(room.window.width - px(32.0)).max(room.trigger.size.width);
                let height = px(480.0).min(room.height(&place));
                listed(&state, preview.filter(|_| width >= PREVIEWED), &t, window, cx)
                    .occlude()
                    .w(width)
                    .max_h(height)
            })
        } else {
            field
        };
        let key = |state: &Entity<Searching>, key: &'static str| {
            let state = state.clone();
            move |window: &mut Window, cx: &mut App| {
                if state.update(cx, |state, cx| state.key(key, window, cx)) {
                    cx.stop_propagation();
                }
            }
        };
        let (home, end) = (key(&state, "home"), key(&state, "end"));
        let (keys, pressed) = (state.clone(), state);
        div()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .capture_action(move |_: &MoveHome, window, cx| home(window, cx))
            .capture_action(move |_: &MoveEnd, window, cx| end(window, cx))
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if !event.keystroke.modifiers.modified()
                    && !matches!(key, "home" | "end")
                    && keys.update(cx, |state, cx| state.key(key, window, cx))
                {
                    cx.stop_propagation();
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                pressed.update(cx, |state, cx| state.show(cx))
            })
            .child(field)
    }
}

fn listed(
    state: &Entity<Searching>,
    preview: Option<Preview>,
    t: &Rc<Tokens>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let now = state.read(cx);
    let quiet = t.color("muted-foreground");
    let query = now.query.clone();
    let surface = popup_surface(t).overflow_hidden();
    if now.is_short() {
        let words = phrase(cx, "search.tooShort", &[("minQuery", now.least.into())]);
        return surface.child(
            div()
                .px(px(12.0))
                .py(px(10.0))
                .text_role(t, TextRole::Body)
                .text_color(quiet)
                .child(spoken("short", words.clone()).around(words)),
        );
    }
    let (stale, slow, failed) = (now.stale(), now.slow, now.failed && !now.stale());
    let (groups, choices) = (now.groups.clone(), now.choices());
    let lit = now.lit.min(choices.len().saturating_sub(1));
    let sees_all = now.see_all.is_some();
    let mut nth = 0;
    let mut rows: Vec<AnyElement> = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        let title = group_heading(group, t)
            .px(px(8.0))
            .pt(px(if i == 0 { 6.0 } else { 10.0 }))
            .pb(px(4.0));
        rows.push(title.when(stale && slow, |title| title.opacity(0.5)).into_any_element());
        for result in &group.results {
            let on = !stale && nth == lit;
            let row = option(nth, result.title.clone(), on, !stale, state, t)
                .child(result_body(result, &query, false, on, t, window, cx))
                .when(stale && slow, |row| row.opacity(0.5));
            rows.push(row.into_any_element());
            nth += 1;
        }
    }
    if failed {
        let words = word(cx, "search.failed");
        rows.push(
            div()
                .px(px(8.0))
                .pt(px(8.0))
                .pb(px(4.0))
                .text_color(quiet)
                .child(spoken("failed", words.clone()).urgent(true).around(words))
                .into_any_element(),
        );
        let (words, on) = (word(cx, "search.retry"), lit == 0);
        rows.push(
            option(0, words.clone(), on, true, state, t)
                .gap(px(10.0))
                .child(icons::ROTATE_CW.size(px(16.0)).ink((!on).then_some(quiet)))
                .child(words)
                .into_any_element(),
        );
    } else if groups.is_empty() {
        let line = row()
            .justify_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(24.0))
            .text_color(quiet);
        rows.push(if stale {
            // until the wait is slow the line keeps its room unseen, so the list does not jump
            line.when(!slow, |line| line.opacity(0.0))
                .child(div().text_color(t.color("faint")).child(spinner("searching", px(16.0))))
                .child(spoken("line", word(cx, "search.searching")).around(word(cx, "search.searching")))
                .into_any_element()
        } else {
            let words = phrase(cx, "search.empty", &[("query", (&query).into())]);
            line.child(spoken("line", words.clone()).around(words))
                .into_any_element()
        });
    }
    let scroll = scroll_state("results", window, cx);
    state.update(cx, |state, _| state.list = scroll);
    let name = word(cx, "search.results");
    let list = scroll_area("results", window, cx, |area| {
        area.role(Role::ListBox)
            .aria_label(name)
            .p(px(6.0))
            .text_role(t, TextRole::Body)
            .children(rows)
    })
    .flex_1()
    .min_w_0()
    .min_h_0();
    let shown = choices.iter().find_map(|choice| match choice {
        Choice::Open(hit) => Some(hit),
        _ => None,
    });
    let shown = match choices.get(lit) {
        Some(Choice::Open(hit)) => Some(hit),
        _ => shown,
    };
    let aside = match (preview, shown) {
        (Some(preview), Some(hit)) => preview(hit, window, cx),
        _ => None,
    };
    let aside = aside.map(|aside| {
        scroll_area("preview", window, cx, |area| area.p(px(12.0)).child(aside))
            .flex_none()
            .w(gpui::relative(0.45))
            .min_h_0()
            .border_l_1()
            .border_color(t.color("border"))
    });
    surface
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_initial()
                .min_h_0()
                .w_full()
                .child(list)
                .children(aside),
        )
        .when(sees_all, |surface| {
            let at = choices.len() - 1;
            let on = lit == at;
            let words = phrase(cx, "search.seeAll", &[("query", (&query).into())]);
            surface.child(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(t.color("border"))
                    .p(px(6.0))
                    .text_role(t, TextRole::Body)
                    .child(
                        option(at, words.clone(), on, true, state, t)
                            .gap(px(8.0))
                            .when(!on, |row| row.text_color(quiet))
                            .child(div().flex_1().min_w_0().truncate().child(words))
                            .when(stale && slow && !groups.is_empty(), |row| {
                                row.child(spinner("waiting", px(16.0)))
                            })
                            .child(icons::ARROW_RIGHT.size(px(16.0))),
                    ),
            )
        })
}

/// A row of the list that can be chosen.
fn option(at: usize, name: SharedString, on: bool, live: bool, state: &Entity<Searching>, t: &Tokens) -> Stateful<Div> {
    let (over, chosen) = (state.clone(), state.clone());
    row()
        .id(("option", at))
        .role(Role::ListBoxOption)
        .aria_label(name.clone())
        .aria_selected(on)
        .relative()
        .flex_none()
        .min_h(t.target(px(0.0)))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(t.length("radius-md"))
        .when(on, |row| {
            row.bg(t.color("accent")).text_color(t.color("accent-foreground"))
        })
        .when(live, |row| {
            row.on_mouse_move(move |_, _, cx| {
                if over.read(cx).lit != at {
                    over.update(cx, |state, cx| {
                        state.lit = at;
                        cx.notify();
                    });
                }
            })
            .on_click(move |_, window, cx| chosen.update(cx, |state, cx| state.choose(at, window, cx)))
        })
        .child(probe(name))
}

/// A group's heading, with how many of its kind match when more do than are listed.
pub(super) fn group_heading(group: &SearchGroup, t: &Tokens) -> Div {
    let all = group.all();
    row()
        .flex_none()
        .justify_between()
        .gap(px(8.0))
        .child(div().min_w_0().child(GroupLabel::new(group.title.clone())))
        .when(all > group.results.len(), |head| {
            head.child(
                div()
                    .flex_none()
                    .text_role(t, TextRole::Xs)
                    .weight(t, Weight::Medium)
                    .tabular()
                    .paint(t.paint("group-label.base.rest.label"))
                    .child(all.to_string()),
            )
        })
}

/// What a row holds of a result: its picture or icon on a tile, its title over a line, with the
/// query's words marked, and a fact at its end. `large` is a page's row; `on` is the highlighted one.
pub(super) fn result_body(
    result: &SearchResult,
    query: &str,
    large: bool,
    on: bool,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let quiet = (!on).then(|| t.color("muted-foreground"));
    let tile = row()
        .flex_none()
        .justify_center()
        .size(px(if large { 40.0 } else { 32.0 }))
        .overflow_hidden()
        .bg(t.color("muted"))
        .map(|tile| {
            if result.round {
                tile.rounded_full()
            } else {
                tile.rounded(t.length("radius-md"))
            }
        });
    let tile = match (&result.artwork, result.icon) {
        (Some(draw), _) => Some(tile.child(draw(window, cx))),
        (None, Some(icon)) => Some(tile.child(icon.size(px(16.0)).ink(t.color("muted-foreground")))),
        (None, None) => None,
    };
    row()
        .flex_1()
        .min_w_0()
        .gap(px(10.0))
        .children(tile)
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .when(large, |title| title.weight(t, Weight::Medium))
                        .child(marked_words(result.title.clone(), query, t)),
                )
                .children(result.detail.clone().map(|detail| {
                    div()
                        .truncate()
                        .text_role(t, TextRole::Xs)
                        .when_some(quiet, |line, ink| line.text_color(ink))
                        .child(marked_words(detail, query, t))
                })),
        )
        .children(result.meta.clone().map(|meta| {
            div()
                .flex_none()
                .text_role(t, TextRole::Xs)
                .when_some(quiet, |fact, ink| fact.text_color(ink))
                .child(meta)
        }))
}
