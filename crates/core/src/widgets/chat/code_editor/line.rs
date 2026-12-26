//! The bar that goes to a line, after CodeMirror's bar.

use gpui::{App, Context, Div, Entity, Role, Stateful, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{InputEvent, InputState};

use super::super::code::edit::Offsets;
use super::CodeEditorState;
use super::find::{field, press_button};
use crate::{ControlSize, IconButton, PaintExt, TextExt, TextRole, Tokens, icons, row};

pub(super) struct GoTo {
    input: Entity<InputState>,
    _heard: Subscription,
}

/// The line and the place in it that `typed` asks for, both from 0: `12`, `12:4`, `+3` and `-3`
/// from the line at hand, `50%` of the way down.
fn place(typed: &str, line: usize, lines: usize) -> Option<(usize, usize)> {
    let typed = typed.trim();
    let (rest, share) = match typed.strip_suffix('%') {
        Some(rest) => (rest, true),
        None => (typed, false),
    };
    let (sign, rest) = match rest.strip_prefix(['+', '-']) {
        Some(after) => (if rest.starts_with('-') { -1.0 } else { 1.0 }, after),
        None => (0.0, rest),
    };
    let (asked, column) = rest.split_once(':').unwrap_or((rest, "0"));
    let whole = |digits: &str| digits.parse::<u32>().ok().filter(|_| !digits.starts_with('+'));
    let column = whole(column)? as usize;
    let (now, all) = (line as f64 + 1.0, lines as f64);
    let to = match asked {
        "" => now,
        _ => {
            let asked = f64::from(whole(asked)?);
            match (share, sign != 0.0) {
                (true, true) => (all * (asked / 100.0 * sign + now / all)).round(),
                (true, false) => (all * asked / 100.0).round(),
                (false, true) => now + asked * sign,
                (false, false) => asked,
            }
        }
    };
    Some((to.clamp(1.0, all) as usize - 1, column))
}

impl CodeEditorState {
    /// Opens the bar that goes to a line, with the caret's in it, and puts the focus there.
    pub fn open_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = {
            let reading = self.reading.borrow();
            Offsets::new(&reading.text).line_of(self.editor.read(cx).cursor()) + 1
        };
        let input = match &self.line {
            Some(open) => open.input.clone(),
            None => {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(line.to_string()));
                let heard = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.go_to_line(window, cx);
                    }
                });
                self.line = Some(GoTo {
                    input: input.clone(),
                    _heard: heard,
                });
                input
            }
        };
        input.update(cx, |input, cx| {
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn close_line(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let open = self.line.take().is_some();
        if open {
            self.editor.update(cx, |editor, cx| editor.focus(window, cx));
            cx.notify();
        }
        open
    }

    fn go_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.line else { return };
        let typed = open.input.read(cx).value();
        let at = {
            let reading = self.reading.borrow();
            let offsets = Offsets::new(&reading.text);
            let line = offsets.line_of(self.editor.read(cx).cursor());
            place(&typed, line, offsets.lines()).map(|(line, column)| {
                let start = offsets.line_start(line);
                let words = reading.text[start..].lines().next().unwrap_or_default();
                let cut = words.char_indices().nth(column).map_or(words.len(), |(at, _)| at);
                start + cut
            })
        };
        if let Some(at) = at {
            self.select_in_middle(at..at, cx);
        }
        self.close_line(window, cx);
    }
}

pub(super) fn bar(state: &Entity<CodeEditorState>, t: &Tokens, window: &Window, cx: &mut App) -> Option<Stateful<Div>> {
    let this = state.read(cx);
    let input = this.line.as_ref()?.input.clone();
    let [label, go, close] = ["Go to line", "go", "close"].map(|words| this.phrase(words));
    let paint = t.paint("code-editor.base.rest.searchPanel");
    let (goes, closes) = (state.clone(), state.clone());
    Some(
        row()
            .id("line-bar")
            .role(Role::Dialog)
            .aria_label(label.clone())
            .relative()
            .flex_none()
            .gap(px(8.0))
            .pl(px(8.0))
            .pr(px(32.0))
            .py(px(6.0))
            .paint(paint)
            .rounded_b((t.radius("control") - px(1.0)).max(px(0.0)))
            .border_t_1()
            .when_some(paint.rule, |el, rule| el.border_color(rule))
            .text_role(t, TextRole::Xs)
            .child(format!("{label}:"))
            .child(field(&input, label, t, window, cx))
            .child(press_button("go", go, t, move |window, cx| {
                goes.update(cx, |state, cx| state.go_to_line(window, cx))
            }))
            .child(
                div().absolute().top(px(6.0)).right(px(8.0)).child(
                    IconButton::new("close-line", icons::X, close)
                        .size(ControlSize::Xs)
                        .no_tooltip()
                        .on_click(move |_, window, cx| {
                            closes.update(cx, |state, cx| {
                                state.close_line(window, cx);
                            })
                        }),
                ),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_line_is_asked_for_as_in_codemirror() {
        let from_the_tenth = |typed| place(typed, 9, 200);
        assert_eq!(from_the_tenth("12"), Some((11, 0)));
        assert_eq!(from_the_tenth("12:4"), Some((11, 4)));
        assert_eq!(from_the_tenth(":4"), Some((9, 4)));
        assert_eq!(from_the_tenth("+3"), Some((12, 0)));
        assert_eq!(from_the_tenth("-30"), Some((0, 0)));
        assert_eq!(from_the_tenth("50%"), Some((99, 0)));
        assert_eq!(from_the_tenth("+10%"), Some((29, 0)));
        assert_eq!(from_the_tenth("900"), Some((199, 0)));
        assert_eq!(from_the_tenth("harbor"), None);
        assert_eq!(from_the_tenth("++3"), None);
    }
}
