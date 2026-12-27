//! Command palette (sokkel-design `parts/command-palette`): one search for all the actions of an app. Draw it only
//! while it is open, as for a [`Dialog`](crate::Dialog). You can also draw it in the page itself, as the full window of
//! a launcher.

mod commands;
mod launcher;
mod score;
mod search;

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, Focusable as _, Hsla, KeyDownEvent, Pixels, Role, ScrollHandle,
    SharedString, Subscription, Task, Window, div, prelude::*, px,
};
use gpui_base::input::{Backspace, IndentInline, Input, MoveEnd, MoveHome};

pub use commands::{PaletteCommand, PaletteFilter, PaletteGroup, appearance_commands, place_commands};
use commands::{Run, merge, narrow};
pub use launcher::PaletteStep;
use launcher::{Launcher, measure};
use search::Found;
pub use search::PaletteSearch;

use super::{Breakpoint, key_caps, scroll_fade, shortcut_caps};
use crate::{
    Button, ControlSize, DialogClose, DialogWidth, Icon, InputEvent, InputState, Layer, PaintExt, ProblemLine,
    StatusColor, TextExt, TextRole, Tokens, col, icons, marked_words, name_input, over_window, phrase, probe, row,
    scroll_area, scroll_state, spinner, spoken, style_input, tokens,
    widgets::dialog::{Act, Close, DialogState, backdrop, closing},
    word,
};

/// The strip along the bottom of the palette, with the app at its start and the palette's keys at its end.
#[derive(Clone, Default)]
pub struct PaletteFoot {
    mark: Option<Icon>,
    name: Option<SharedString>,
    keys: Option<SharedString>,
    words: Option<SharedString>,
    hints: Vec<(SharedString, SharedString)>,
}

impl PaletteFoot {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark(mut self, mark: Icon) -> Self {
        self.mark = Some(mark);
        self
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The keys that open this palette, in the form of a [`crate::Shortcut`], in place of `mod-k`.
    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys = Some(keys.into());
        self
    }

    /// The words beside those keys in place of "Command palette", for a palette with another purpose: "Files", "Runs".
    pub fn words(mut self, words: impl Into<SharedString>) -> Self {
        self.words = Some(words.into());
        self
    }

    /// Another key of the app and its action, before the palette's own keys: "Save", `mod-s`.
    pub fn hint(mut self, words: impl Into<SharedString>, keys: impl Into<SharedString>) -> Self {
        self.hints.push((words.into(), keys.into()));
        self
    }
}

#[derive(IntoElement)]
pub struct CommandPalette {
    id: ElementId,
    groups: Vec<PaletteGroup>,
    query: SharedString,
    filter: PaletteFilter,
    foot: Option<PaletteFoot>,
    width: DialogWidth,
    description: Option<SharedString>,
    placeholder: Option<SharedString>,
    title: Option<SharedString>,
    empty: Option<SharedString>,
    wrap: bool,
    release: Option<Duration>,
    search: Option<PaletteSearch>,
    close: Close,
    launcher: Launcher,
}

impl CommandPalette {
    pub fn new(id: impl Into<ElementId>, groups: impl IntoIterator<Item = PaletteGroup>) -> Self {
        Self {
            id: id.into(),
            groups: groups.into_iter().collect(),
            query: SharedString::default(),
            filter: PaletteFilter::default(),
            foot: None,
            width: DialogWidth::Sm,
            description: None,
            placeholder: None,
            title: None,
            empty: None,
            wrap: false,
            release: None,
            search: None,
            close: Rc::new(|_, _, _| {}),
            launcher: Launcher::default(),
        }
    }

    /// Called when the palette asks to close, also after the user chooses a command. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Rc::new(close);
        self
    }

    /// The app's own search. Its results show below the commands.
    pub fn search(mut self, search: impl Into<Option<PaletteSearch>>) -> Self {
        self.search = search.into();
        self
    }

    /// The text in the search field at the start.
    pub fn default_query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    pub fn filter(mut self, filter: PaletteFilter) -> Self {
        self.filter = filter;
        self
    }

    pub fn foot(mut self, foot: PaletteFoot) -> Self {
        self.foot = Some(foot);
        self
    }

    /// The width of the palette. The default is `Sm`. Use `Md` or `Lg` for rows with more text.
    pub fn width(mut self, width: DialogWidth) -> Self {
        self.width = width;
        self
    }

    /// A line above the search field that tells what the user chooses.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The name for a screen reader, if the palette is not the command palette of the app.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text when nothing matches.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }

    /// Lets labels and hints use more lines. Without it, long ones are cut.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// The time that a command in progress keeps the palette open. The default is `busy-release`.
    pub fn busy_release(mut self, release: Duration) -> Self {
        self.release = Some(release);
        self
    }
}

struct PaletteState {
    input: Entity<InputState>,
    /// The scroll of what is listed.
    list: ScrollHandle,
    /// The active row, by its command's value.
    chosen: Option<SharedString>,
    /// The row whose command is running.
    busy: Option<SharedString>,
    released: bool,
    refusal: Option<SharedString>,
    /// What was last typed or put in the search.
    query: SharedString,
    /// The row the app was last told of.
    told: Option<Option<SharedString>>,
    height: Option<Pixels>,
    /// Dropped as the palette closes, which lets the command go.
    run: Option<Task<()>>,
    found: Found,
    _typed: Subscription,
}

impl PaletteState {
    fn new(
        held: Option<Entity<InputState>>,
        query: SharedString,
        words: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input =
            held.unwrap_or_else(|| cx.new(|cx| InputState::new(window, cx).default_value(query).placeholder(words)));
        window.focus(&input.focus_handle(cx), cx);
        let typed = cx.subscribe(&input, |state, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                state.begin();
                cx.notify();
            }
        });
        let query = input.read(cx).value();
        Self {
            input,
            list: ScrollHandle::new(),
            chosen: None,
            busy: None,
            released: false,
            refusal: None,
            query,
            told: None,
            height: None,
            run: None,
            found: Found::default(),
            _typed: typed,
        }
    }

    /// At the list's start, as each query is.
    fn begin(&mut self) {
        self.refusal = None;
        // the best match stands first
        self.chosen = None;
        self.list.scroll_to_item(0);
    }

    /// Lets the running command go.
    fn let_go(&mut self) {
        (self.busy, self.released, self.run) = (None, false, None);
    }
}

const STOP: &str = "stop-waiting";
const RETRY: &str = "search retry";
const SEE_ALL: &str = "search see-all";

/// What choosing a row does, by the value it is known by.
type Choice = (SharedString, Act);

impl RenderOnce for CommandPalette {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let words = self
            .placeholder
            .clone()
            .unwrap_or_else(|| word(cx, "commandPalette.placeholder"));
        let query = self.query.clone();
        let input = self.launcher.input.clone();
        // another search of the app's is another palette
        let known = input.as_ref().map(|input| input.entity_id());
        let own = ElementId::from((self.id.clone(), format!("palette-{known:?}")));
        if self.launcher.in_page {
            let state =
                window.use_keyed_state(own, cx, |window, cx| PaletteState::new(input, query, words, window, cx));
            let room = window.viewport_size();
            return self.sheet(None, state, room, window, cx);
        }
        let held = window.use_keyed_state((self.id.clone(), "dialog"), cx, DialogState::new);
        let state = window.use_keyed_state(own, cx, |window, cx| PaletteState::new(input, query, words, window, cx));
        over_window(Layer::Dialog, move |room, window, cx| {
            self.sheet(Some(held), state, room, window, cx)
        })
        .into_any_element()
    }
}

impl CommandPalette {
    fn sheet(
        self,
        held: Option<Entity<DialogState>>,
        state: Entity<PaletteState>,
        room: gpui::Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let mut launcher = self.launcher;
        let in_page = launcher.in_page;
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("command-palette.base.{state}.{piece}"));
        let inset = if in_page { px(8.0) } else { t.length("palette-inset") };
        let (across, down) = (t.length("palette-row-inset-x"), t.length("palette-row-inset-y"));
        let input = state.read(cx).input.clone();
        let query = input.read(cx).value();
        // the app put these words there itself, which the search says nothing of
        if state.read(cx).query != query {
            state.update(cx, |state, _| {
                state.begin();
                state.query = query.clone();
            });
            if let Some(hear) = launcher.on_query.clone() {
                let query = query.clone();
                window.defer(cx, move |window, cx| hear(&query, window, cx));
            }
        }
        let release = self.release.unwrap_or(t.duration("busy-release"));
        let mut groups = narrow(merge(self.groups), &query, &self.filter);
        let shown_after = t.duration("wait-shown");
        state.update(cx, |state, cx| {
            state.found.search = self.search;
            state.find(&query, shown_after, cx);
        });
        // what the app found follows what there is to do
        let own = groups.len();
        groups.extend(state.read(cx).found.groups.iter().cloned());
        let found = &state.read(cx).found;
        let (stale, searching, failed) = (found.stale(), found.searching(), found.failed);
        let dimmed = stale && found.slow;
        let see_all = found.search.as_ref().and_then(|search| search.see_all.clone());
        let see_all = see_all.filter(|_| !query.trim().is_empty());

        // what may be chosen, in the order drawn, and each one's place among the drawn elements
        let (busy, released) = {
            let state = state.read(cx);
            (state.busy.clone(), state.released)
        };
        let close = self.close;
        let (done, stop): (Act, Act) = if in_page {
            // the page stays: what was chosen says itself whether the window goes
            let state = state.clone();
            let stop = move |_: &mut Window, cx: &mut App| {
                state.update(cx, |state, cx| {
                    state.let_go();
                    cx.notify();
                })
            };
            (Rc::new(|_, _| {}), Rc::new(stop))
        } else {
            (
                closing(&close, DialogClose::Done),
                closing(&close, DialogClose::StopWaiting),
            )
        };
        let mut choices: Vec<Choice> = Vec::new();
        let mut places: Vec<usize> = Vec::new();
        let mut drawn = 0;
        if released {
            choices.push((STOP.into(), stop.clone()));
            places.push(0);
            drawn = 1;
        }
        for (i, group) in groups.iter().enumerate() {
            drawn += usize::from(!group.title.is_empty()) + usize::from(i > 0);
            for command in &group.commands {
                if !command.shut() && (i < own || !stale) {
                    let run = act(command, &state, done.clone(), release);
                    choices.push((command.value(), run));
                    places.push(drawn);
                }
                drawn += 1;
            }
        }
        if searching || failed {
            drawn += usize::from(drawn > 0) + 1;
        }
        if failed {
            let state = state.clone();
            let retry: Act = Rc::new(move |_, cx| {
                state.update(cx, |state, cx| state.ask(Duration::ZERO, shown_after, cx));
            });
            choices.push((RETRY.into(), retry));
            places.push(drawn);
            drawn += 1;
        }
        if let Some(see_all) = &see_all {
            drawn += usize::from(drawn > 0);
            let (see_all, done) = (see_all.clone(), done.clone());
            let all: SharedString = query.trim().to_owned().into();
            let open: Act = Rc::new(move |window, cx| {
                done(window, cx);
                see_all(&all, window, cx);
            });
            choices.push((SEE_ALL.into(), open));
            places.push(drawn);
            drawn += 1;
        }
        let active = {
            let chosen = &state.read(cx).chosen;
            let at = choices.iter().position(|(value, _)| Some(value) == chosen.as_ref());
            let start = || {
                let start = launcher.start_at.as_ref()?;
                let mut all = groups.iter().flat_map(|group| &group.commands);
                let value = all.find(|command| command.id == *start)?.value();
                choices.iter().position(|(known, _)| *known == value)
            };
            at.or_else(start).unwrap_or(0)
        };
        let lit = choices.get(active).map(|(value, _)| value.clone());
        let on = groups
            .iter()
            .enumerate()
            .flat_map(|(i, group)| group.commands.iter().map(move |command| (i, command)))
            .find(|(_, command)| Some(command.value()) == lit);
        let verb = on
            .and_then(|(_, command)| command.verb.clone())
            .unwrap_or_else(|| word(cx, "commandPalette.open"));
        let tab = on.and_then(|(_, command)| command.tab.clone());
        // a result is told by the id the app's search gave it
        let on = on.map(|(i, command)| match command.id.strip_prefix("search ") {
            Some(id) if i >= own => id.to_owned().into(),
            _ => command.id.clone(),
        });
        if state.read(cx).told.as_ref() != Some(&on) {
            state.update(cx, |state, _| state.told = Some(on.clone()));
            if state.read(cx).chosen.is_none() && active > 0 {
                state.read(cx).list.scroll_to_item(places[active]);
            }
            if let Some(hear) = launcher.on_active.clone() {
                window.defer(cx, move |window, cx| hear(&on, window, cx));
            }
        }

        let then = word(cx, "commandPalette.sequence");
        let running = word(cx, "commandPalette.running");
        let narrow_window = room.width < Breakpoint::Sm.width(&t);
        let rows = Rows {
            t: &t,
            inset,
            across,
            down,
            wrap: self.wrap,
            narrow: narrow_window,
        };
        let mut list: Vec<AnyElement> = Vec::with_capacity(drawn);
        let choice = |value: &SharedString| choices.iter().find(|(known, _)| known == value).map(|c| c.1.clone());
        if released {
            let on = lit.as_deref() == Some(STOP);
            let words = word(cx, "commandPalette.stopWaiting");
            let ink = paint(if on { "active" } else { "rest" }, "hint").ink;
            let row = rows
                .frame(STOP.into(), words.clone(), on, false, &state, stop.clone())
                .child(div().flex_1().when_some(ink, |w, ink| w.text_color(ink)).child(words));
            list.push(row.into_any_element());
        }
        let rule = || {
            let rule = div().flex_none().h(px(1.0)).my(px(4.0));
            rule.paint(paint("rest", "separator")).into_any_element()
        };
        for (i, group) in groups.iter().enumerate() {
            if i > 0 {
                list.push(rule());
            }
            let dim = dimmed && i >= own;
            list.extend((!group.title.is_empty()).then(|| {
                row()
                    .flex_none()
                    .h(px(28.0))
                    .px(inset + across)
                    .text_role(&t, TextRole::Badge)
                    .paint(paint("rest", "groupTitle"))
                    .when(dim, |title| title.opacity(0.5))
                    .child(div().truncate().child(group.title.clone()))
                    .into_any_element()
            }));
            for command in &group.commands {
                let value = command.value();
                let on = lit.as_ref() == Some(&value);
                let run = choice(&value).unwrap_or_else(|| Rc::new(|_, _| {}));
                let ends = if busy.as_ref() == Some(&value) {
                    let ink = if on {
                        paint("active", "icon")
                    } else {
                        paint("busy", "spinner")
                    };
                    Some(
                        row()
                            .when_some(ink.ink, |s, ink| s.text_color(ink))
                            .child(spoken("running", running.clone()).around(spinner("spin", px(16.0))))
                            .into_any_element(),
                    )
                } else {
                    let kind = command.kind.clone().filter(|kind| Some(kind) != group.kind.as_ref());
                    (kind.is_some() || command.keys.is_some()).then(|| {
                        row()
                            .flex_none()
                            .gap(px(8.0))
                            .text_role(&t, TextRole::Help)
                            .children(kind.map(|kind| {
                                div()
                                    .paint(paint(if on { "active" } else { "rest" }, "kind"))
                                    .child(kind)
                            }))
                            .children(
                                command
                                    .keys
                                    .as_ref()
                                    .map(|keys| key_caps(shortcut_caps(keys, cx), &then, paint("rest", "keys"), &t)),
                            )
                            .into_any_element()
                    })
                };
                let frame = rows.frame(value, command.label.clone(), on, command.shut(), &state, run);
                let frame = if command.two_lines() {
                    rows.two_lines(frame, command, on, window, cx)
                } else {
                    rows.one_line(frame, command, on)
                };
                let frame = frame.when(dim, |row| row.opacity(0.5));
                list.push(frame.children(ends).into_any_element());
            }
        }
        if searching || failed {
            if !list.is_empty() {
                list.push(rule());
            }
            let line = row()
                .flex_none()
                .gap(px(8.0))
                .px(inset + across)
                .py(down)
                .text_role(&t, TextRole::Body);
            list.push(if failed {
                let words = word(cx, "paletteSearch.failed");
                line.child(spoken("searching", words.clone()).around(ProblemLine::new(words)))
                    .into_any_element()
            } else {
                line.text_color(t.color("faint"))
                    .child(spinner("search", px(16.0)))
                    .child(
                        spoken("searching", word(cx, "paletteSearch.searching"))
                            .around(word(cx, "paletteSearch.searching")),
                    )
                    .into_any_element()
            });
        }
        let last = |id: &'static str, words: SharedString, icon: Icon| {
            let on = lit.as_deref() == Some(id);
            let run = choice(&id.into()).unwrap_or_else(|| Rc::new(|_, _| {}));
            let ink = paint(if on { "active" } else { "rest" }, "icon").ink;
            rows.frame(id.into(), words.clone(), on, false, &state, run)
                .child(icon.size(px(16.0)).ink(ink))
                .child(div().flex_1().min_w_0().truncate().child(words))
                .into_any_element()
        };
        if failed {
            list.push(last(RETRY, word(cx, "paletteSearch.retry"), icons::SEARCH));
        }
        if see_all.is_some() {
            if !list.is_empty() {
                list.push(rule());
            }
            let words = phrase(cx, "paletteSearch.seeAll", &[("query", query.trim().to_owned().into())]);
            list.push(last(SEE_ALL, words, icons::ARROW_RIGHT));
        }

        let sized = px(if in_page { 20.0 } else { 16.0 });
        let lead = if launcher.working {
            spinner("working", sized).into_any_element()
        } else {
            let ink = paint("rest", "searchIcon").ink;
            let icon = launcher.mark.unwrap_or(icons::SEARCH).size(sized);
            let faint = launcher.mark.is_none();
            icon.ink(ink.map(|ink| if faint { ink.opacity(0.5) } else { ink }))
                .into_any_element()
        };
        let field = row()
            .flex_none()
            .map(|field| {
                if in_page {
                    // the search is the page's head: on the page's own ground, level with the rows
                    field
                        .h(launcher::SEARCH)
                        .px(inset + across)
                        .gap(px(12.0))
                        .text_role(&t, TextRole::Title)
                } else {
                    field
                        .h(t.target(t.density("control")))
                        .m(px(4.0))
                        .px(px(8.0))
                        .gap(px(8.0))
                        .border_1()
                        .rounded(t.radius("control"))
                        .text_role(&t, TextRole::Body)
                        .paint(paint("rest", "search"))
                }
            })
            .child(lead)
            .child(div().flex_1().min_w_0().child(Input::new(&input)));
        let ink = crate::Paint {
            ink: Some(t.color("foreground")),
            ..Default::default()
        };
        style_input(&input, ink, &t, cx);
        let name = input.read(cx).presentation().placeholder().clone();
        name_input(&input, Role::SearchInput, name, cx);

        let scroll = scroll_state((self.id.clone(), "list"), window, cx);
        state.update(cx, |state, _| state.list = scroll.clone());
        let below = scroll.max_offset().y + scroll.offset().y;
        let keys = {
            let (state, scroll) = (state.clone(), scroll.clone());
            let values: Vec<SharedString> = choices.iter().map(|(value, _)| value.clone()).collect();
            let run = choices.get(active).map(|(_, run)| run.clone());
            let unfold = launcher.folded.clone();
            move |key: &str, window: &mut Window, cx: &mut App| {
                if let Some(unfold) = unfold.as_ref().filter(|_| matches!(key, "enter" | "down" | "up")) {
                    unfold(window, cx);
                    return true;
                }
                let last = values.len().saturating_sub(1);
                let to = match key {
                    "enter" => {
                        if let Some(run) = &run {
                            run(window, cx);
                        }
                        return true;
                    }
                    "down" => (active + 1).min(last),
                    "up" => active.saturating_sub(1),
                    "home" => 0,
                    "end" => last,
                    _ => return false,
                };
                if let Some(value) = values.get(to) {
                    // the first row brings its group's title with it
                    scroll.scroll_to_item(if to == 0 { 0 } else { places[to] });
                    state.update(cx, |state, cx| {
                        state.chosen = Some(value.clone());
                        cx.notify();
                    });
                }
                true
            }
        };
        let keys = Rc::new(keys);
        let (runs, again) = (busy.is_some(), closing(&close, DialogClose::Cancel));
        let (first, last) = (keys.clone(), keys.clone());
        // one step back a press: the words, then the trail, then the page
        let escape = {
            let (state, input, close) = (state.clone(), input.clone(), closing(&close, DialogClose::Escape));
            let back = launcher.on_back.clone().filter(|_| !launcher.steps.is_empty());
            let stop = stop.clone();
            move |window: &mut Window, cx: &mut App| {
                if state.read(cx).busy.is_some() {
                    if state.read(cx).released {
                        stop(window, cx);
                    }
                } else if !input.read(cx).value().is_empty() {
                    input.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                        cx.emit(InputEvent::Change);
                    });
                } else if let Some(back) = &back {
                    back(window, cx);
                } else {
                    close(window, cx);
                }
            }
        };

        // no word that nothing matches while the app has yet to say so
        let empty = (groups.is_empty() && !searching && !failed).then(|| {
            row()
                .justify_center()
                .py(px(24.0))
                .text_role(&t, TextRole::Body)
                .paint(paint("rest", "empty"))
                .child(self.empty.unwrap_or_else(|| word(cx, "commandPalette.empty")))
        });
        let most = px(384.0).min(room.height * 0.6);
        let list = scroll_area((self.id.clone(), "list"), window, cx, |area| {
            area.role(Role::ListBox)
                .when(in_page, |area| area.pt(inset))
                .pb(if in_page { inset } else { px(6.0) })
                .children(list)
        })
        .when(!in_page, |list| list.max_h(most));
        let list = col().relative().min_h_0().child(list).when(below > px(0.5), |l| {
            l.child(scroll_fade(&scroll, below, 0.0, t.color("popover")).bottom_0())
        });

        let refusal = state.read(cx).refusal.clone().map(|why| {
            div()
                .flex_none()
                .px(inset + across)
                .py(px(8.0))
                .border_t_1()
                .when_some(paint("refused", "refusal").rule, |r, rule| r.border_color(rule))
                .child(ProblemLine::new(why))
        });
        let holds = busy.is_some() && !released;
        let foot = (self.foot.is_some() || (t.phone && !in_page)).then(|| {
            let look = paint("rest", "foot");
            let foot = self.foot.unwrap_or_default();
            let cap = |keys: &str, cx: &App| key_caps(shortcut_caps(keys, cx), &then, paint("rest", "keys"), &t);
            let shut = closing(&close, DialogClose::Cancel);
            row()
                .flex_none()
                .gap(px(12.0))
                .map(|foot| {
                    if in_page {
                        foot.h(px(40.0)).px(inset + across)
                    } else {
                        foot.px(px(12.0)).py(px(6.0))
                    }
                })
                .border_t_1()
                .text_role(&t, TextRole::Help)
                .paint(look)
                .when_some(look.rule, |f, rule| f.border_color(rule))
                .children(foot.mark.map(|mark| mark.size(px(16.0))))
                .children(foot.name.map(|name| div().min_w_0().truncate().child(name)))
                .map(|f| {
                    if t.phone && !in_page {
                        let close = Button::new("close", word(cx, "commandPalette.close"))
                            .ghost()
                            .size(ControlSize::Sm)
                            .disabled(holds)
                            .on_click(move |_, window, cx| shut(window, cx));
                        f.child(div().flex_none().ml_auto().child(close))
                    } else {
                        let said = |words: SharedString, keys: &str, cx: &App| {
                            row().flex_none().gap(px(6.0)).child(words).child(cap(keys, cx))
                        };
                        // in the page nothing opens it, unless the app says what does
                        let opens = !in_page || foot.keys.is_some();
                        let mut keys = Vec::new();
                        if !narrow_window {
                            keys.extend(foot.hints.into_iter().map(|(words, keys)| said(words, &keys, cx)));
                        }
                        keys.extend(tab.as_ref().map(|(verb, _)| said(verb.clone(), "tab", cx)));
                        if !in_page || !choices.is_empty() {
                            keys.push(said(verb, "enter", cx));
                        }
                        if opens && !narrow_window {
                            keys.push(said(
                                foot.words.unwrap_or_else(|| word(cx, "commandPalette.palette")),
                                foot.keys.as_deref().unwrap_or("mod-k"),
                                cx,
                            ));
                        }
                        // one group at the end, so that nothing but its own gap is taken from the name
                        f.when(!keys.is_empty(), |f| {
                            f.child(row().flex_none().ml_auto().gap(px(12.0)).children(keys))
                        })
                    }
                })
        });

        let wide = match self.width {
            DialogWidth::Md => px(512.0),
            DialogWidth::Lg => px(672.0),
            _ => px(384.0),
        };
        let most = room.width - px(32.0);
        let radius = t.radius("surface");
        let folded = launcher.folded.is_some();
        let trail = launcher.trail(inset + across, &t);
        let on_tab = {
            let (state, unfold) = (state.clone(), launcher.folded.clone());
            move |_: &IndentInline, window: &mut Window, cx: &mut App| {
                let act = match (&unfold, &tab) {
                    (Some(unfold), _) => unfold,
                    (None, Some((_, act))) => act,
                    (None, None) => return,
                };
                cx.stop_propagation();
                if state.read(cx).busy.is_none() {
                    act(window, cx);
                }
            }
        };
        let sheet = col()
            .id("box")
            .role(if in_page { Role::Search } else { Role::Dialog })
            .aria_label(self.title.unwrap_or_else(|| word(cx, "commandPalette.title")))
            .paint(paint("rest", "box"))
            .map(|sheet| {
                if in_page {
                    return sheet.size_full().overflow_hidden();
                }
                sheet
                    .occlude()
                    .w(if room.width < Breakpoint::Md.width(&t) {
                        most
                    } else {
                        wide.min(most)
                    })
                    .border_1()
                    .rounded(radius)
                    .overflow_hidden()
                    .elevation(&t, "dialog")
                    .on_click(|_, _, cx| cx.stop_propagation())
            })
            .capture_action(on_tab)
            .when_some(launcher.on_back.clone(), |sheet, back| {
                let input = input.clone();
                sheet.on_action(move |_: &Backspace, window, cx| {
                    if input.read(cx).value().is_empty() {
                        back(window, cx);
                    } else {
                        cx.propagate();
                    }
                })
            })
            .capture_action(move |_: &MoveHome, window, cx| {
                cx.stop_propagation();
                first("home", window, cx);
            })
            .capture_action(move |_: &MoveEnd, window, cx| {
                cx.stop_propagation();
                last("end", window, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                // the keys that open it close it too
                if !in_page && event.keystroke.key == "k" && event.keystroke.modifiers.secondary(cx) {
                    cx.stop_propagation();
                    if !runs {
                        again(window, cx);
                    }
                } else if in_page && event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                    cx.stop_propagation();
                    escape(window, cx);
                } else if (!event.keystroke.modifiers.modified() && keys(&event.keystroke.key, window, cx))
                    || (in_page && launcher::arrow(&event.keystroke).is_some_and(|key| keys(key, window, cx)))
                {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            })
            .children(self.description.map(|words| {
                div()
                    .flex_none()
                    .px(inset + across)
                    .pt(inset + px(4.0))
                    .pb(px(8.0))
                    .text_role(&t, TextRole::Body)
                    .paint(paint("rest", "description"))
                    .child(words)
            }))
            .map(|sheet| {
                if in_page {
                    let ends = launcher::ends(sheet.child(field), folded, paint("rest", "separator"), trail);
                    return if folded { ends } else { ends.children(empty).child(list) };
                }
                sheet
                    .child(div().flex_none().px(inset).pt(inset).child(field))
                    .children(trail)
                    .children(empty)
                    .child(list)
            });
        let Some(held) = held else {
            let rest = (!folded).then(|| {
                [
                    refusal.map(IntoElement::into_any_element),
                    foot.map(IntoElement::into_any_element),
                ]
            });
            let scroll = (!folded).then_some(scroll);
            return measure(
                sheet,
                rest.into_iter().flatten().flatten(),
                scroll,
                state,
                launcher.on_height,
            );
        };
        let sheet = sheet.children(refusal).children(foot);

        held.update(cx, |held, _| held.settled = true);
        let focus = held.read(cx).focus.clone();
        backdrop(
            self.id,
            &focus,
            room,
            &t,
            true,
            busy.is_none().then(|| closing(&close, DialogClose::Outside)),
            (!holds).then(|| {
                closing(
                    &close,
                    if released {
                        DialogClose::StopWaiting
                    } else {
                        DialogClose::Escape
                    },
                )
            }),
            // a third of the way down
            col()
                .size_full()
                .items_center()
                .pt(room.height / 3.0)
                .child(sheet)
                .into_any_element(),
        )
        .into_any_element()
    }
}

/// Runs a command as the palette does: it closes at once, or once the command's task is done.
fn act(command: &PaletteCommand, state: &Entity<PaletteState>, close: Act, release: Duration) -> Act {
    let (run, value, state) = (command.run.clone(), command.value(), state.clone());
    Rc::new(move |window, cx| {
        if state.read(cx).busy.is_some() {
            return;
        }
        state.update(cx, |state, _| state.refusal = None);
        let act = match &run {
            Run::Now(act) => {
                // closed first, so what the command opens is not under it
                close(window, cx);
                act(window, cx);
                return;
            }
            Run::Later(act) => act.clone(),
        };
        let task = act(window, cx);
        let close = close.clone();
        let value = value.clone();
        state.update(cx, |state, cx| {
            state.busy = Some(value);
            state.released = false;
            state.run = Some(cx.spawn_in(window, async move |state, cx| {
                let wait = cx.background_executor().timer(release);
                let late = state.clone();
                let release = cx.spawn(async move |cx| {
                    wait.await;
                    late.update(cx, |state: &mut PaletteState, cx| {
                        state.released = true;
                        cx.notify();
                    })
                    .ok();
                });
                let answer = task.await;
                drop(release);
                state
                    .update_in(cx, |state, window, cx| {
                        state.busy = None;
                        state.released = false;
                        cx.notify();
                        match answer {
                            Ok(()) => window.defer(cx, move |window, cx| close(window, cx)),
                            Err(why) if why.trim().is_empty() => {
                                state.refusal = Some(word(cx, "commandPalette.refused"));
                            }
                            Err(why) => state.refusal = Some(why),
                        }
                    })
                    .ok();
            }));
            cx.notify();
        });
    })
}

struct Rows<'a> {
    t: &'a Rc<Tokens>,
    /// Around the rows.
    inset: Pixels,
    across: Pixels,
    down: Pixels,
    wrap: bool,
    /// Under 640, where a summary folds under its label.
    narrow: bool,
}

impl Rows<'_> {
    fn ink(&self, state: &str, piece: &str) -> Option<Hsla> {
        self.t.paint(&format!("command-palette.base.{state}.{piece}")).ink
    }

    /// The ink of a quiet word: its tone's, which stays, or the row's.
    fn quiet(&self, tone: Option<StatusColor>, on: bool, piece: &str) -> Option<Hsla> {
        match tone {
            Some(tone) => Some(tone.ink(self.t)),
            None => self.ink(if on { "active" } else { "rest" }, piece),
        }
    }

    /// Words of a command, what it was found by marked in them.
    fn marked(&self, command: &PaletteCommand, words: &SharedString) -> AnyElement {
        match &command.found_by {
            Some(query) => marked_words(words.clone(), query, self.t).into_any_element(),
            None => words.clone().into_any_element(),
        }
    }

    fn frame(
        &self,
        value: SharedString,
        name: SharedString,
        on: bool,
        disabled: bool,
        state: &Entity<PaletteState>,
        run: Act,
    ) -> gpui::Stateful<gpui::Div> {
        let t = self.t;
        let look = if disabled {
            "disabled"
        } else if on {
            "active"
        } else {
            "rest"
        };
        let over = state.clone();
        let key = value.clone();
        row()
            .id(ElementId::from(value))
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(on)
            .relative()
            .flex_none()
            .min_h(t.target(px(0.0)))
            .gap(px(8.0))
            .mx(self.inset)
            .px(self.across)
            .py(self.down)
            .rounded(t.length("radius-lg"))
            .text_role(t, TextRole::Body)
            .paint(t.paint(&format!("command-palette.base.{look}.row")))
            .when(!disabled, |r| {
                r.cursor_pointer()
                    .on_mouse_move(move |_, _, cx| {
                        if over.read(cx).chosen.as_ref() != Some(&key) {
                            over.update(cx, |state, cx| {
                                state.chosen = Some(key.clone());
                                cx.notify();
                            });
                        }
                    })
                    .on_click(move |_, window, cx| run(window, cx))
            })
            .child(probe(name))
    }

    fn one_line(
        &self,
        frame: gpui::Stateful<gpui::Div>,
        command: &PaletteCommand,
        on: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let t = self.t;
        let state = if on { "active" } else { "rest" };
        // the hint gives way first, then the code, and the label last
        let quiet = |words: &SharedString, code: bool, ink: Option<Hsla>, yields: f32| {
            div()
                .min_w_0()
                .when(!self.wrap, |w| w.truncate())
                .map(|mut w| {
                    w.style().flex_shrink = Some(yields);
                    w
                })
                .text_role(t, TextRole::Help)
                .when(code, |w| w.code_role(t, TextRole::Help))
                .when_some(ink, |w, ink| w.text_color(ink))
                .child(words.clone())
        };
        let hint = if command.shut() {
            command.reason.as_ref().or(command.hint.as_ref())
        } else {
            command.hint.as_ref()
        };
        let label = row()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .when(self.wrap, |l| l.flex_wrap().gap_y(px(0.0)))
            .child(
                div()
                    .min_w_0()
                    .when(!self.wrap, |w| w.truncate())
                    .when(command.mono, |w| w.code_role(t, TextRole::Help))
                    .child(self.marked(command, &command.label)),
            )
            .children(hint.map(|hint| quiet(hint, false, self.quiet(command.tone, on, "hint"), 4.0)))
            .children(
                command
                    .code
                    .as_ref()
                    .map(|code| quiet(code, true, self.ink(state, "code"), 2.0)),
            );
        let meta = command
            .meta
            .as_ref()
            .map(|meta| quiet(meta, true, self.quiet(command.meta_tone, on, "meta"), 0.0).tabular());
        frame
            .children(
                command
                    .icon
                    .map(|icon| icon.size(px(16.0)).ink(self.ink(state, "icon"))),
            )
            .child(if self.narrow {
                col().flex_1().min_w_0().child(label).children(meta)
            } else {
                row().flex_1().min_w_0().gap(px(12.0)).child(label).children(meta)
            })
    }

    /// A row drawn as a search result: a tile, the label over its second line, a fact at its end.
    fn two_lines(
        &self,
        frame: gpui::Stateful<gpui::Div>,
        command: &PaletteCommand,
        on: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let t = self.t;
        let tile = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(32.0))
            .overflow_hidden()
            .bg(t.color("muted"))
            .map(|tile| {
                if command.round {
                    tile.rounded_full()
                } else {
                    tile.rounded(t.length("radius-md"))
                }
            });
        let tile = match (&command.artwork, command.icon) {
            (Some(draw), _) => Some(tile.child(draw(window, cx))),
            (None, Some(icon)) => Some(tile.child(icon.size(px(16.0)).ink(self.ink("rest", "icon")))),
            (None, None) => None,
        };
        let (end, tone) = match (&command.reason, &command.meta) {
            (Some(reason), _) if command.shut() => (Some(reason), None),
            (_, Some(meta)) => (Some(meta), command.meta_tone),
            _ => (command.hint.as_ref().or(command.code.as_ref()), None),
        };
        let line = |words: &SharedString| {
            let line = div().min_w_0().when(!self.wrap, |w| w.truncate());
            line.child(self.marked(command, words))
        };
        frame
            .gap(px(10.0))
            .children(tile)
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(line(&command.label).when(command.mono, |w| w.code_role(t, TextRole::Help)))
                    .children(command.detail.as_ref().map(|detail| {
                        line(detail)
                            .text_role(t, TextRole::Help)
                            .when_some(self.quiet(command.tone, on, "hint"), |w, ink| w.text_color(ink))
                    })),
            )
            .children(end.map(|end| {
                div()
                    .flex_none()
                    .text_role(t, TextRole::Help)
                    .when_some(self.quiet(tone, on, "meta"), |w, ink| w.text_color(ink))
                    .child(end.clone())
            }))
    }
}
