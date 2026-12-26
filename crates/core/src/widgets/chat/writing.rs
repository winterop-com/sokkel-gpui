//! The input that both composers use: the text that the app keeps, the people that it suggests at an `@`, and the
//! files. The files come from a drop or a paste.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, Context, Div, Entity, ExternalPaths, FocusHandle, Focusable, Global, MouseButton, Pixels, Role,
    ScrollHandle, SharedString, Stateful, Subscription, Window, div, prelude::*, px,
};
use gpui_base::input::{
    Enter, Escape, IndentInline, InputAccessibility, MoveDown, MoveEnd, MoveHome, MoveUp, Paste, Textarea,
};

use crate::files::{pasted_files, pick_files, sort_files};
use crate::mentions::{MentionPerson, insert_mention, match_people, mention_query, mentions_in};
use crate::{
    Align, AvatarSize, BroughtFile, InputEvent, PersonAvatar, Place, Side, TextExt, TextRole, TextareaState, Tokens,
    attach, col, popup_surface, probe, row, spinner, spoken, style_input, word,
};

pub(super) type Act = Rc<dyn Fn(&mut Window, &mut App)>;
pub(super) type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub(super) type Take = Rc<dyn Fn(Vec<BroughtFile>, &mut Window, &mut App)>;
pub(super) type Hear<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// The people that a composer suggests when the user types an `@`. The match uses the name and the handle.
#[derive(Clone)]
pub struct ComposerMentions {
    people: Vec<MentionPerson>,
    limit: usize,
    search: Option<(Option<SharedString>, Hear<SharedString>)>,
    hear: Option<Hear<[SharedString]>>,
}

impl ComposerMentions {
    pub fn new(people: impl IntoIterator<Item = MentionPerson>) -> Self {
        Self {
            people: people.into_iter().collect(),
            limit: 8,
            search: None,
            hear: None,
        }
    }

    /// The people come from the app's own search. `ask` is called with each query that the user types. `answered` is
    /// the query that the given people are the answer to. While it is different from the typed query, the user cannot
    /// pick a person.
    pub fn search(
        mut self,
        answered: Option<SharedString>,
        ask: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.search = Some((answered, Rc::new(ask)));
        self
    }

    /// The number of people that show at the same time. The default is 8.
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// Called with the ids of the people in the text, each one time, when they change.
    pub fn on_mentioned_change(mut self, hear: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.hear = Some(Rc::new(hear));
        self
    }
}

/// The text of a [`Composer`](crate::Composer) or a [`MessageComposer`](crate::MessageComposer). The app keeps this
/// state.
pub struct ComposerState {
    area: Entity<TextareaState>,
    /// Around the whole box, to tell whether the focus is within it.
    frame: FocusHandle,
    mentions: Option<ComposerMentions>,
    change: Option<Hear<SharedString>>,
    dressed: Option<(SharedString, usize)>,
    /// The mention being typed: where its `@` is, in characters, and what follows it.
    typed: Option<(usize, String)>,
    chosen: usize,
    /// The `@` whose suggestions Escape closed, until the next one.
    dismissed: Option<usize>,
    /// People picked, whose mentions are read after a search has moved on.
    known: Vec<MentionPerson>,
    mentioned: Vec<SharedString>,
    scroll: ScrollHandle,
    /// What a message composer holds to send.
    files: Vec<BroughtFile>,
    _hears: Subscription,
}

impl ComposerState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let area = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 9));
        let hears = cx.subscribe_in(&area, window, |this, area, event, window, cx| {
            if let (InputEvent::Change, Some(change)) = (event, this.change.clone()) {
                let text = area.read(cx).value();
                window.defer(cx, move |window, cx| change(&text, window, cx));
            }
        });
        Self {
            area,
            frame: cx.focus_handle(),
            mentions: None,
            change: None,
            dressed: None,
            typed: None,
            chosen: 0,
            dismissed: None,
            known: Vec::new(),
            mentioned: Vec::new(),
            scroll: ScrollHandle::new(),
            files: Vec::new(),
            _hears: hears,
        }
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.area.read(cx).value()
    }

    /// Replaces the text and puts the caret at its end. The app makes this change itself, so there is no change event.
    pub fn set_text(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.into();
        self.area.update(cx, |area, cx| {
            let end = text.len();
            area.set_value(text, window, cx);
            area.set_selected_range(end..end, cx);
        });
        cx.notify();
    }

    /// Empties the text and removes the files, as after a send.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.files.clear();
        self.set_text("", window, cx);
    }

    /// The files that a message composer has for the next send.
    pub fn files(&self) -> &[BroughtFile] {
        &self.files
    }

    /// Gives a message composer its files, as for a draft that opens again. The app makes this change itself, so there
    /// is no change event.
    pub fn set_files(&mut self, files: impl IntoIterator<Item = BroughtFile>, cx: &mut Context<Self>) {
        self.files = files.into_iter().collect();
        cx.notify();
    }

    /// Inserts `text` at the caret, in place of the selected text.
    pub fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.area
            .update(cx, |area, cx| area.replace(text.to_owned(), window, cx));
    }

    /// Inserts the text of a dictation at the caret, with a space between it and a word on each side.
    pub fn insert_transcript(&mut self, heard: &str, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.area.read(cx);
        let text = area.value();
        let words = spaced(&text, area.selected_range(), heard);
        if !words.is_empty() {
            self.insert(&words, window, cx);
        }
    }

    pub(super) fn area(&self) -> &Entity<TextareaState> {
        &self.area
    }

    pub(super) fn frame(&self) -> &FocusHandle {
        &self.frame
    }

    pub(super) fn typing(&self, window: &Window, cx: &App) -> bool {
        self.area.focus_handle(cx).is_focused(window)
    }

    /// Takes what the composer drawn now says, and reads the mention at the caret.
    pub(super) fn dress(
        &mut self,
        (placeholder, rows): (SharedString, usize),
        mentions: Option<ComposerMentions>,
        change: Option<Hear<SharedString>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change = change;
        self.mentions = mentions;
        if self
            .dressed
            .as_ref()
            .is_none_or(|dressed| *dressed != (placeholder.clone(), rows))
        {
            self.dressed = Some((placeholder.clone(), rows));
            self.area.update(cx, |area, cx| {
                area.set_accessibility(
                    InputAccessibility::new(Some(Role::MultilineTextInput)).with_label(Some(placeholder.clone())),
                );
                area.set_placeholder(placeholder, window, cx);
                area.set_auto_grow(1, rows, cx);
            });
        }
        let Some(mentions) = &self.mentions else {
            self.typed = None;
            return;
        };
        let area = self.area.read(cx);
        let text = area.value();
        let caret = text[..area.selected_range().start].chars().count();
        let next = mention_query(&text, caret);
        if next.as_ref().map(|(start, _)| *start) != self.dismissed {
            self.dismissed = None;
        }
        let next = next.filter(|_| self.dismissed.is_none());
        let query = |typed: &Option<(usize, String)>| typed.as_ref().map(|(_, query)| query.clone());
        if query(&next) != query(&self.typed) {
            self.chosen = 0;
            self.scroll.set_offset(gpui::Point::default());
            if let (Some(query), Some((_, ask))) = (query(&next), &mentions.search) {
                let ask = ask.clone();
                window.defer(cx, move |window, cx| ask(&query.into(), window, cx));
            }
        }
        self.typed = next;
        if let Some(hear) = &mentions.hear {
            let everyone: Vec<MentionPerson> = mentions.people.iter().chain(&self.known).cloned().collect();
            let ids = mentions_in(&text, &everyone);
            if ids != self.mentioned {
                self.mentioned = ids.clone();
                let hear = hear.clone();
                window.defer(cx, move |window, cx| hear(&ids, window, cx));
            }
        }
    }

    /// Who is suggested now, and whether the app's search still answers.
    fn suggested(&self) -> (Vec<MentionPerson>, bool) {
        let (Some(mentions), Some((_, query))) = (&self.mentions, &self.typed) else {
            return (Vec::new(), false);
        };
        match &mentions.search {
            Some((answered, _)) => {
                let people = mentions.people.iter().take(mentions.limit).cloned().collect();
                (
                    people,
                    answered.as_ref().is_none_or(|answered| answered.as_ref() != query),
                )
            }
            None => (match_people(&mentions.people, query, mentions.limit), false),
        }
    }

    /// A key while the suggestions show; whether they took it.
    fn key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.typed.is_none() || !self.typing(window, cx) || self.area.read(cx).is_composing() {
            return false;
        }
        let (people, searching) = self.suggested();
        let last = people.len().saturating_sub(1);
        let chosen = self.chosen.min(last);
        match key {
            Key::Close => {
                self.dismissed = self.typed.take().map(|(start, _)| start);
                cx.notify();
                return true;
            }
            Key::Pick if searching => return true,
            _ if people.is_empty() => return false,
            Key::Pick => {
                self.pick(&people[chosen], window, cx);
                return true;
            }
            Key::Up => self.chosen = chosen.saturating_sub(1),
            Key::Down => self.chosen = (chosen + 1).min(last),
            Key::First => self.chosen = 0,
            Key::Last => self.chosen = last,
        }
        self.scroll.scroll_to_item(self.chosen);
        cx.notify();
        true
    }

    fn pick(&mut self, person: &MentionPerson, window: &mut Window, cx: &mut Context<Self>) {
        let Some((start, _)) = self.typed.take() else {
            return;
        };
        self.known.retain(|known| known.id != person.id);
        self.known.push(person.clone());
        let area = self.area.read(cx);
        let text = area.value();
        let caret = text[..area.selected_range().end].chars().count();
        let (next, caret) = insert_mention(&text, start, caret, person.handle_of());
        let caret = next.char_indices().nth(caret).map_or(next.len(), |(at, _)| at);
        let (range, put) = changed(&text, &next);
        self.replace(range, put, caret..caret, window, cx);
    }

    /// Puts `text` in place of `range`, then selects `after`, both in bytes, and goes back to
    /// typing.
    pub(super) fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        after: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.area.update(cx, |area, cx| {
            area.set_selected_range(range, cx);
            area.replace(text.to_owned(), window, cx);
            area.set_selected_range(after, cx);
            area.focus(window, cx);
        });
        cx.notify();
    }

    /// Starts a mention at the caret, as an `@` typed there does.
    pub(super) fn start_mention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.area.read(cx);
        let (text, range) = (area.value(), area.selected_range());
        let lead = if text[..range.start].is_empty() || text[..range.start].ends_with(char::is_whitespace) {
            "@"
        } else {
            " @"
        };
        let caret = range.start + lead.len();
        self.dismissed = None;
        self.replace(range, lead, caret..caret, window, cx);
    }
}

impl Focusable for ComposerState {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.area.focus_handle(cx)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Key {
    Up,
    Down,
    First,
    Last,
    Pick,
    Close,
}

/// `heard` as it goes in for `range` of `text`: trimmed, with a space where it would touch a word.
fn spaced(text: &str, range: Range<usize>, heard: &str) -> String {
    let heard = heard.trim();
    if heard.is_empty() {
        return String::new();
    }
    let (before, after) = (&text[..range.start], &text[range.end..]);
    let touches = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
    let lead = if touches(before.chars().next_back()) { " " } else { "" };
    let tail = if touches(after.chars().next()) { " " } else { "" };
    format!("{lead}{heard}{tail}")
}

/// The one piece of `old` that differs in `next`, in bytes, and what stands there now.
fn changed<'a>(old: &str, next: &'a str) -> (Range<usize>, &'a str) {
    let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| -> usize {
        a.zip(b).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum()
    };
    let start = same(&mut old.chars(), &mut next.chars());
    let end = same(&mut old[start..].chars().rev(), &mut next[start..].chars().rev());
    (start..old.len() - end, &next[start..next.len() - end])
}

/// Set by the first touch, for as long as the app runs.
struct TouchScreen;

impl Global for TouchScreen {}

pub(crate) fn touch_typing(window: &Window, cx: &mut App) -> bool {
    if window.last_input_was_touch() {
        cx.set_global(TouchScreen);
    }
    cfg!(any(target_os = "android", target_os = "ios")) || cx.has_global::<TouchScreen>()
}

/// The text's own element in `el`, with its keys: the suggestions' first, then Enter for `enter`.
/// Shift+Enter breaks the line, and so does Enter on a touch screen.
pub(super) fn writing(
    el: Div,
    state: &Entity<ComposerState>,
    enter: Act,
    t: &Tokens,
    window: &Window,
    cx: &mut App,
) -> Div {
    let touch = touch_typing(window, cx);
    let this = state.read(cx);
    let area = this.area.clone();
    let ink = crate::Paint {
        placeholder: Some(t.color("muted-foreground")),
        ..Default::default()
    };
    style_input(&area, ink, t, cx);
    let take = |key: Key| {
        let state = state.clone();
        move |window: &mut Window, cx: &mut App| {
            if state.update(cx, |state, cx| state.key(key, window, cx)) {
                cx.stop_propagation();
            }
        }
    };
    let (up, down, first, last) = (take(Key::Up), take(Key::Down), take(Key::First), take(Key::Last));
    let (tab, close) = (take(Key::Pick), take(Key::Close));
    el.capture_action(move |_: &MoveUp, window, cx| up(window, cx))
        .capture_action(move |_: &MoveDown, window, cx| down(window, cx))
        .capture_action(move |_: &MoveHome, window, cx| first(window, cx))
        .capture_action(move |_: &MoveEnd, window, cx| last(window, cx))
        .capture_action(move |_: &IndentInline, window, cx| tab(window, cx))
        .capture_action(move |_: &Escape, window, cx| close(window, cx))
        .capture_action({
            let state = state.clone();
            move |key: &Enter, window, cx| {
                if state.update(cx, |state, cx| state.key(Key::Pick, window, cx)) {
                    cx.stop_propagation();
                } else if !key.shift && !touch && !state.read(cx).area.read(cx).is_composing() {
                    cx.stop_propagation();
                    enter(window, cx);
                }
            }
        })
        .child(Textarea::new(&area))
}

/// The people suggested, over the caret's line or under it where the window has no room above. It
/// goes in the text's own box, which stands `lead` inside a composer `wide`.
pub(super) fn suggestions(
    state: &Entity<ComposerState>,
    (lead, wide): (Pixels, Pixels),
    t: &Tokens,
    window: &Window,
    cx: &mut App,
) -> Option<impl IntoElement + use<>> {
    let this = state.read(cx);
    if !this.typing(window, cx) {
        return None;
    }
    let (start, _) = this.typed.as_ref()?;
    let area = this.area.read(cx);
    let text = area.value();
    let at = text.char_indices().nth(*start).map_or(text.len(), |(at, _)| at);
    let caret = area.range_to_bounds(&(at..at))?;
    let here = caret.origin - area.input_bounds().origin;
    let width = px(256.0).min(wide - px(8.0));
    // the list's edge and padding stand before its words
    let left = (lead + here.x - px(8.0)).min(wide - width - px(4.0)).max(px(4.0)) - lead;
    let anchor = div().absolute().left(left).top(here.y).w(px(1.0)).h(caret.size.height);
    let list = list(state, width, t, cx);
    Some(
        attach(anchor)
            .place(Place::new(Side::Top, Align::Start).gap(px(4.0)))
            .hangs()
            .popup(move |_, _, _| list),
    )
}

fn list(state: &Entity<ComposerState>, width: Pixels, t: &Tokens, cx: &mut App) -> Div {
    let this = state.read(cx);
    let (people, searching) = this.suggested();
    let chosen = this.chosen.min(people.len().saturating_sub(1));
    let scroll = this.scroll.clone();
    let list = popup_surface(t).occlude().w(width).text_role(t, TextRole::Body);
    if people.is_empty() {
        let words = word(
            cx,
            if searching {
                "mention.searching"
            } else {
                "mention.empty"
            },
        );
        return list.p(px(4.0)).child(
            row()
                .gap(px(8.0))
                .px(px(8.0))
                .py(px(6.0))
                .text_color(t.color("muted-foreground"))
                .when(searching, |el| el.child(spinner("searching", px(16.0))))
                .child(spoken("status", words.clone()).around(words)),
        );
    }
    let rows: Vec<_> = people
        .into_iter()
        .enumerate()
        .map(|(at, person)| suggestion(state, person, at, at == chosen, t))
        .collect();
    list.child(
        col()
            .id("people")
            .role(Role::ListBox)
            .aria_label(word(cx, "mention.label"))
            .max_h(px(254.0))
            .p(px(4.0))
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .children(rows),
    )
    .child(crate::scrollbar("people-bar", &scroll, t))
}

fn suggestion(
    state: &Entity<ComposerState>,
    person: MentionPerson,
    at: usize,
    chosen: bool,
    t: &Tokens,
) -> Stateful<Div> {
    let quiet = t.color(if chosen {
        "accent-foreground"
    } else {
        "muted-foreground"
    });
    let name = person.name.clone();
    let handle = format!("@{}", person.handle_of());
    let xs = t.role(TextRole::Xs).size;
    row()
        .id(at)
        .role(Role::ListBoxOption)
        .aria_label(name.clone())
        .aria_selected(chosen)
        .relative()
        .flex_none()
        .gap(px(8.0))
        .px(px(6.0))
        .py(px(4.0))
        .rounded(t.length("radius-md"))
        .when(chosen, |el| {
            el.bg(t.color("accent")).text_color(t.color("accent-foreground"))
        })
        .child(PersonAvatar::new(name.clone()).size(AvatarSize::Sm))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(name.clone()))
                .children(person.detail.clone().map(|detail| {
                    div()
                        .truncate()
                        .text_role(t, TextRole::Xs)
                        .text_color(quiet)
                        .child(detail)
                })),
        )
        .child(
            div()
                .flex_none()
                .font_family(t.mono(400.0))
                .text_size(px(xs * t.mono_scale(xs)))
                .text_color(quiet)
                .child(handle),
        )
        .child(probe(name))
        .on_mouse_move({
            let state = state.clone();
            move |_, _, cx| {
                state.update(cx, |state, cx| {
                    if state.chosen != at {
                        state.chosen = at;
                        cx.notify();
                    }
                })
            }
        })
        .on_mouse_down(MouseButton::Left, {
            let state = state.clone();
            // the text keeps the focus
            move |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                state.update(cx, |state, cx| {
                    // while the app's search has not answered, these people are of the last one
                    if !state.suggested().1 {
                        state.pick(&person, window, cx);
                    }
                });
            }
        })
}

/// What a composer does with the files brought to it: those `accept` takes go to `take`, the others
/// to `refuse`.
pub(super) fn sorted(accept: Vec<SharedString>, refuse: Option<Hear<[BroughtFile]>>, take: Take) -> Take {
    Rc::new(move |files, window, cx| {
        let (taken, refused) = sort_files(files, &accept);
        if let Some(refuse) = refuse.as_ref().filter(|_| !refused.is_empty()) {
            refuse(&refused, window, cx);
        }
        if !taken.is_empty() {
            take(taken, window, cx);
        }
    })
}

/// Opens the system's file picker for a composer.
pub(super) fn picks(take: Take, failed: Option<Hear<SharedString>>, window: &mut Window, cx: &mut App) {
    pick_files(true, window, cx, move |brought, window, cx| match (brought, failed) {
        (Ok(files), _) => take(files, window, cx),
        (Err(problem), Some(failed)) => failed(&problem, window, cx),
        (Err(_), None) => {}
    });
}

/// `el`, a composer's whole box, hearing the files dropped on it or pasted into it. A paste with
/// text of its own beside the files stays a paste of text when `text_wins`.
pub(super) fn bringing(el: Stateful<Div>, text_wins: bool, take: Option<Take>) -> Stateful<Div> {
    let Some(take) = take else {
        return el;
    };
    let drop = take.clone();
    el.can_drop(|dragged, _, _| dragged.is::<ExternalPaths>())
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            let files = paths.paths().iter().map(|path| BroughtFile::read(path)).collect();
            drop(files, window, cx);
        })
        .capture_action(move |_: &Paste, window, cx| {
            let Some(item) = cx.read_from_clipboard() else {
                return;
            };
            let (files, text) = pasted_files(&item);
            if files.is_empty() || (text_wins && text.is_some()) {
                return;
            }
            if text.is_none() {
                cx.stop_propagation();
            }
            take(files, window, cx);
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_heard_never_touches_a_word() {
        assert_eq!(spaced("", 0..0, " run the export "), "run the export");
        assert_eq!(spaced("Please", 6..6, "run it"), " run it");
        assert_eq!(spaced("ab", 1..1, "x"), " x ");
        assert_eq!(spaced("a  b", 2..2, "x"), "x");
        assert_eq!(spaced("a", 1..1, "  "), "");
    }

    #[test]
    fn only_what_differs_is_replaced() {
        assert_eq!(changed("ask @gr now", "ask @grace.l now"), (7..7, "ace.l"));
        assert_eq!(changed("@a", "@ada "), (2..2, "da "));
        assert_eq!(changed("blå @x", "blå @linus "), (6..7, "linus "));
        assert_eq!(changed("same", "same"), (4..4, ""));
    }
}
