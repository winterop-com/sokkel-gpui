//! The find and replace bar on top of the text of an editor.

use gpui::{App, Context, Div, Entity, Focusable as _, Role, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{Input, InputEvent, InputState};

use super::super::code::edit::{self, Query};
use super::CodeEditorState;
use crate::{
    Checkbox, ControlSize, IconButton, PaintExt, TextExt, TextRole, Tokens, icons, name_input, probe, row, style_input,
};

pub(super) struct Find {
    /// The bar is drawn; shut, it keeps what it looked for.
    pub shown: bool,
    pub search: Entity<InputState>,
    replace: Entity<InputState>,
    pub query: Query,
    /// Every match of the query in the text of that version.
    pub matches: Vec<(usize, usize)>,
    pub counted: Option<(usize, Query)>,
    _heard: [Subscription; 2],
}

impl CodeEditorState {
    /// Opens the find bar, with the words selected in it, and puts the focus there.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.editor.read(cx).selected_value();
        let words = (!selected.contains('\n') && !selected.is_empty()).then_some(selected);
        if let Some(find) = &mut self.find {
            find.shown = true;
            let search = find.search.clone();
            search.update(cx, |input, cx| {
                if let Some(words) = words {
                    input.set_value(words, window, cx);
                }
                input.select_all(window, cx);
                input.focus(window, cx);
            });
            cx.notify();
            return;
        }
        let [find, put] = ["Find", "Replace"].map(|words| self.phrase(words));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(find));
        let replace = cx.new(|cx| InputState::new(window, cx).placeholder(put));
        search.update(cx, |input, cx| {
            input.set_value(words.clone().unwrap_or_default(), window, cx);
            input.focus(window, cx);
        });
        let heard = [
            cx.subscribe_in(&search, window, |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => this.looked(cx),
                InputEvent::PressEnter { shift, .. } => this.go(!shift, cx),
                _ => {}
            }),
            cx.subscribe_in(&replace, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.replace_one(window, cx);
                }
            }),
        ];
        self.find = Some(Find {
            shown: true,
            search,
            replace,
            query: Query::default(),
            matches: Vec::new(),
            counted: None,
            _heard: heard,
        });
        self.looked(cx);
    }

    pub fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.finding() {
            self.find.iter_mut().for_each(|find| find.shown = false);
            self.editor.update(cx, |editor, cx| editor.focus(window, cx));
            cx.notify();
        }
    }

    /// Whether the bar is open.
    pub(super) fn finding(&self) -> bool {
        self.find.as_ref().is_some_and(|find| find.shown)
    }

    /// What the bar looks for has changed.
    fn looked(&mut self, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.query.search = find.search.read(cx).value().to_string();
        }
        self.count_matches();
        cx.notify();
    }

    pub(super) fn count_matches(&mut self) {
        let reading = self.reading.borrow();
        if let Some(find) = &mut self.find {
            let wanted = (reading.version, find.query.clone());
            if find.counted.as_ref() != Some(&wanted) {
                find.matches = edit::matches(&reading.text, &find.query);
                find.counted = Some(wanted);
            }
        }
    }

    /// Selects the next match, or the one before, going round at the ends.
    pub(super) fn go(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.count_matches();
        let Some(find) = &self.find else { return };
        let selected = self.editor.read(cx).selected_range();
        let next = if forward {
            let after = find.matches.iter().find(|(from, _)| *from >= selected.end);
            after.or(find.matches.first())
        } else {
            let before = find.matches.iter().rev().find(|(_, to)| *to <= selected.start);
            before.or(find.matches.last())
        };
        if let Some(&(from, to)) = next {
            self.editor
                .update(cx, |editor, cx| editor.set_selected_range(from..to, cx));
            cx.notify();
        }
    }

    fn select_all_matches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.count_matches();
        let matches = self.find.as_ref().map(|find| find.matches.clone()).unwrap_or_default();
        if let Some((first, _)) = matches.first() {
            self.select_each(&matches, *first, cx);
            self.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
    }

    /// Replaces the match that is selected, then selects the next one.
    fn replace_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.count_matches();
        let Some(find) = &self.find else { return };
        let selected = self.editor.read(cx).selected_range();
        let found = (selected.start, selected.end);
        if !self.config.read_only && find.matches.contains(&found) {
            let words = find.replace.read(cx).value();
            let words = find.query.replacement(&words)(&self.reading.borrow().text, found);
            self.quiet(cx);
            self.editor.update(cx, |editor, cx| editor.replace(words, window, cx));
        }
        self.go(true, cx);
    }

    fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.count_matches();
        let Some(find) = &self.find else { return };
        if self.config.read_only || find.matches.is_empty() {
            return;
        }
        let replacement = find.query.replacement(&find.replace.read(cx).value());
        // in one edit from the first match to the last: one for each would color the text as often
        let (range, text) = {
            let text = &self.reading.borrow().text;
            let (start, end) = (find.matches[0].0, find.matches[find.matches.len() - 1].1);
            let mut out = String::new();
            let mut at = start;
            for &(from, to) in &find.matches {
                out.push_str(&text[at..from]);
                out.push_str(&replacement(text, (from, to)));
                at = to;
            }
            (start..end, out)
        };
        self.quiet(cx);
        self.editor.update(cx, |editor, cx| {
            editor.set_selected_range(range, cx);
            editor.replace(text, window, cx);
        });
        cx.notify();
    }
}

pub(super) fn field(input: &Entity<InputState>, name: SharedString, t: &Tokens, window: &Window, cx: &mut App) -> Div {
    let focused = input.focus_handle(cx).is_focused(window);
    let paint = t.paint(if focused {
        "code-editor.base.focus.searchField"
    } else {
        "code-editor.base.rest.searchField"
    });
    style_input(input, paint, t, cx);
    name_input(input, Role::TextInput, name.clone(), cx);
    div()
        .relative()
        .w(px(160.0))
        .px(px(8.0))
        .py(px(2.0))
        .border_1()
        .corner(t, "control")
        .paint(paint)
        .child(Input::new(input))
        .child(probe(name))
}

/// A small button of the editor's bars, `words` on it.
pub(super) fn press_button(
    id: &'static str,
    words: SharedString,
    t: &Tokens,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let paint = t.paint("code-editor.base.rest.searchButton");
    let hover = t.paint("code-editor.base.hover.searchButton");
    let outline = t.color("ring");
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(words.clone())
        .relative()
        .px(px(8.0))
        .py(px(2.0))
        .border_1()
        .corner(t, "control")
        .paint(paint)
        .when_some(hover.ground, |el, ground| el.hover(|el| el.bg(ground)))
        .tab_index(0)
        .focus_visible(|el| el.border_color(outline))
        .cursor_pointer()
        .child(words.clone())
        .child(probe(words))
        .on_click(move |_, window, cx| press(window, cx))
}

/// Finding, with replacing under it unless the text is only read.
pub(super) fn bar(state: &Entity<CodeEditorState>, t: &Tokens, window: &Window, cx: &mut App) -> Option<Div> {
    let this = state.read(cx);
    let read_only = this.config.read_only;
    let find = this.find.as_ref().filter(|find| find.shown)?;
    let (search, replace, query) = (find.search.clone(), find.replace.clone(), find.query.clone());
    let phrases = this.config.phrases.clone();
    let said = move |words: &'static str| phrases.get(words).cloned().unwrap_or(words.into());
    type Press = fn(&mut CodeEditorState, &mut Window, &mut Context<CodeEditorState>);
    let button = |name: &'static str, press: Press| {
        let state = state.clone();
        press_button(name, said(name), t, move |window, cx| {
            state.update(cx, |state, cx| press(state, window, cx))
        })
    };
    type Turn = fn(&mut Query);
    let check = |name: &'static str, on: bool, turn: Turn| {
        let state = state.clone();
        row()
            .gap(px(4.0))
            .child(Checkbox::new(name, said(name)).checked(on).on_change(move |_, _, cx| {
                state.update(cx, |state, cx| {
                    if let Some(find) = &mut state.find {
                        turn(&mut find.query);
                    }
                    state.looked(cx);
                })
            }))
            .child(said(name))
    };
    let paint = t.paint("code-editor.base.rest.searchPanel");
    let line = || row().flex_wrap().gap_x(px(8.0)).gap_y(px(4.0));
    Some(
        crate::col()
            .relative()
            .flex_none()
            .gap(px(4.0))
            .pl(px(8.0))
            .pr(px(32.0))
            .py(px(6.0))
            .paint(paint)
            .rounded_t((t.radius("control") - px(1.0)).max(px(0.0)))
            .border_b_1()
            .when_some(paint.rule, |el, rule| el.border_color(rule))
            .text_role(t, TextRole::Xs)
            .child(
                line()
                    .child(field(&search, said("Find"), t, window, cx))
                    .child(button("next", |state, _, cx| state.go(true, cx)))
                    .child(button("previous", |state, _, cx| state.go(false, cx)))
                    .child(button("all", CodeEditorState::select_all_matches))
                    .child(check("match case", query.case, |query| query.case = !query.case))
                    .child(check("regexp", query.regexp, |query| query.regexp = !query.regexp))
                    .child(check("by word", query.word, |query| query.word = !query.word)),
            )
            .when(!read_only, |el| {
                el.child(
                    line()
                        .child(field(&replace, said("Replace"), t, window, cx))
                        .child(button("replace", CodeEditorState::replace_one))
                        .child(button("replace all", CodeEditorState::replace_all)),
                )
            })
            .child(
                div().absolute().top(px(6.0)).right(px(8.0)).child(
                    IconButton::new("close", icons::X, said("close"))
                        .size(ControlSize::Xs)
                        .no_tooltip()
                        .on_click({
                            let state = state.clone();
                            move |_, window, cx| state.update(cx, |state, cx| state.close_search(window, cx))
                        }),
                ),
            ),
    )
}
