//! One-time code field (sokkel-design `parts/one-time-code-field`): a short code that the user types, with one box for
//! each character.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Div, ElementId, KeyDownEvent, MouseButton, Role, SharedString, Window, div, prelude::*, px};

use super::entry::Change;
use crate::widgets::field::halo;
use crate::{
    Field, Fielded, IssuePlacement, IssueTone, PaintExt, TextExt, TextRole, clock, focus, icons, probe, row, tokens,
};

/// The places in the groups given, by their index; one group when the sizes do not add up.
fn code_groups(length: usize, groups: &[usize]) -> Vec<Vec<usize>> {
    let sizes = if groups.iter().sum::<usize>() == length {
        groups.to_vec()
    } else {
        vec![length]
    };
    let mut next = 0;
    sizes
        .into_iter()
        .map(|size| {
            let group = (next..next + size).collect();
            next += size;
            group
        })
        .collect()
}

/// A pasted code without the separators it is written with ("123 456", "123-456"): any space, the
/// hyphen, the dashes U+2010 to U+2015 and the minus sign U+2212.
fn code_from_paste(pasted: &str) -> String {
    let separates = |c: char| c.is_whitespace() || matches!(c, '-' | '\u{feff}' | '\u{2010}'..='\u{2015}' | '\u{2212}');
    pasted.chars().filter(|c| !separates(*c)).collect()
}

/// Where a code's next character goes without an arrow pressed: the empty place after it, or its last
/// one where every place is filled.
fn at_end(filled: usize, length: usize) -> Range<usize> {
    filled.min(length.saturating_sub(1))..filled
}

/// The places the next character takes with the caret put at `caret`, which was over `before`: never
/// between two characters, but over the one it came to, as the web's field has it.
fn settled(caret: usize, before: &Range<usize>, filled: usize, length: usize) -> Range<usize> {
    if caret >= filled {
        return at_end(filled, length);
    }
    // back from a character, over the one before it; back from the empty place, over the last
    let back = caret < before.end && !before.is_empty();
    let over = if back { caret.saturating_sub(1) } else { caret };
    over..over + 1
}

#[derive(IntoElement)]
pub struct OneTimeCodeField {
    field: Field,
    value: SharedString,
    length: usize,
    groups: Vec<usize>,
    letters: bool,
    autofocus: bool,
    change: Option<Change<SharedString>>,
    complete: Option<Change<SharedString>>,
}

impl OneTimeCodeField {
    /// A code of six digits in one group.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label),
            value: SharedString::default(),
            length: 6,
            groups: Vec::new(),
            letters: false,
            autofocus: false,
            change: None,
            complete: None,
        }
        .issue_placement(IssuePlacement::Below)
    }

    /// The part of the code that is typed.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }

    pub fn length(mut self, length: usize) -> Self {
        self.length = length;
        self
    }

    /// The number of characters in each group, with a dash between the groups: `[3, 3]`.
    pub fn groups(mut self, groups: impl IntoIterator<Item = usize>) -> Self {
        self.groups = groups.into_iter().collect();
        self
    }

    /// Also accepts letters.
    pub fn alphanumeric(mut self) -> Self {
        self.letters = true;
        self
    }

    /// Takes the focus when the field first shows.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Called with the code each time the user types, pastes or removes a character.
    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Called with the code when every box is full, such as to send it.
    pub fn on_complete(mut self, complete: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.complete = Some(Rc::new(complete));
        self
    }
}

impl Fielded for OneTimeCodeField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl RenderOnce for OneTimeCodeField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let field = self.field;
        let id = field.id.clone();
        let shut = field.shut();
        let own = focus(id.clone(), window, cx).handle;
        if self.autofocus {
            let own = own.clone();
            window.use_keyed_state((id.clone(), "first"), cx, move |window, cx| {
                window.defer(cx, move |window, cx| window.focus(&own, cx));
            });
        }
        let focused = own.is_focused(window) && !shut;
        let (length, letters) = (self.length, self.letters);
        let code: Vec<char> = self.value.chars().take(length).collect();

        // Where the arrows have put the caret, and in which code: one the app has changed since
        // starts at its end, and so does a new focus.
        let held = window.use_keyed_state(
            (id.clone(), "caret at"),
            cx,
            |_, _| None::<(SharedString, Range<usize>)>,
        );
        if !focused && held.read(cx).is_some() {
            held.update(cx, |held, _| *held = None);
        }
        let over = match held.read(cx) {
            Some((of, over)) if *of == self.value => over.clone(),
            _ => at_end(code.len(), length),
        };

        // The caret stands over a whole place, so the keys are read here and not by an input.
        let keys = {
            let (code, over, busy) = (code.clone(), over.clone(), field.busy);
            let (change, complete) = (self.change, self.complete);
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                // a code being checked stands until the answer is in
                if busy {
                    return;
                }
                let stroke = &event.keystroke;
                let takes = |c: &char| c.is_ascii_digit() || (letters && c.is_ascii_alphabetic());
                let put = |typed: Vec<char>| {
                    let caret = (over.start + typed.len()).min(length);
                    let mut next = code.clone();
                    next.splice(over.clone(), typed);
                    next.truncate(length);
                    (next, caret)
                };
                let mut anew = false;
                let all = stroke.modifiers.secondary(cx) && stroke.key == "a";
                let far = stroke.modifiers.platform || stroke.modifiers.control || stroke.modifiers.alt;
                let (next, caret) = if stroke.modifiers.secondary(cx) && stroke.key == "v" {
                    let pasted = cx.read_from_clipboard().and_then(|item| item.text());
                    let pasted = code_from_paste(&pasted.unwrap_or_default());
                    // one character the places do not take refuses the whole paste
                    if pasted.is_empty() || !pasted.chars().all(|c| takes(&c)) {
                        return;
                    }
                    let pasted: Vec<char> = pasted.chars().collect();
                    // a whole code over a whole one is a new code, wherever the caret is
                    anew = code.len() == length && pasted.len() >= length;
                    if anew {
                        (pasted[..length].to_vec(), length)
                    } else {
                        let (next, _) = put(pasted);
                        let end = next.len();
                        (next, end)
                    }
                } else {
                    match stroke.key.as_str() {
                        "a" if all => (code.clone(), 0),
                        "left" if far => (code.clone(), 0),
                        "left" if over.is_empty() => (code.clone(), over.start.saturating_sub(1)),
                        "left" => (code.clone(), over.start),
                        "right" if !far => (code.clone(), over.end),
                        "home" => (code.clone(), 0),
                        "right" | "end" => (code.clone(), code.len()),
                        "backspace" if over.is_empty() && far => (Vec::new(), 0),
                        "backspace" if over.is_empty() => {
                            let left = code.len().saturating_sub(1);
                            (code[..left].to_vec(), left)
                        }
                        "backspace" | "delete" => put(Vec::new()),
                        _ if stroke.modifiers.platform || stroke.modifiers.control => return,
                        _ => {
                            let typed = stroke.key_char.as_deref().unwrap_or_default().chars();
                            let typed: Vec<char> = typed.filter(takes).collect();
                            if typed.is_empty() {
                                return;
                            }
                            put(typed)
                        }
                    }
                };
                cx.stop_propagation();
                let over = if all {
                    0..next.len()
                } else {
                    settled(caret, &over, next.len(), length)
                };
                let same = next == code;
                let filled = next.len() == length && (anew || code.len() < length);
                let next = SharedString::from(next.into_iter().collect::<String>());
                held.update(cx, |held, cx| {
                    *held = Some((next.clone(), over));
                    cx.notify();
                });
                if same {
                    return;
                }
                if let Some(change) = &change {
                    change(&next, window, cx);
                }
                if let Some(complete) = complete.as_ref().filter(|_| filled) {
                    complete(&next, window, cx);
                }
            }
        };

        let critical = field.tone() == Some(IssueTone::Critical);
        let warned = field.tone() == Some(IssueTone::Warning);
        let paint = |state: &str| t.paint(&format!("one-time-code-field.base.{state}.places"));
        let mut rest = paint(match (shut, critical) {
            (true, _) => "disabled",
            (_, true) => "invalid",
            _ => "rest",
        });
        if warned && !shut {
            rest.edge = t.paint("text-field.base.warning.control").edge;
        }
        let active = paint(if critical { "invalid+active" } else { "active" });
        let side = t.target(t.density("control"));
        let radius = t.radius("control");
        // the caret itself shows in an empty place
        let waits = focused && over.is_empty();
        let blinks = waits && !cx.reduce_motion();
        let half = Duration::from_millis(500);
        let dark_half = blinks && clock((id.clone(), "caret"), half, window, cx) / 500 % 2 == 1;

        let place = |at: usize, first: bool, last: bool| -> Div {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .square(side)
                .border_1()
                .when(!first, |p| p.border_l_0())
                .when(first, |p| p.rounded_l(radius))
                .when(last, |p| p.rounded_r(radius))
                .paint(rest)
                .children(code.get(at).map(|c| c.to_string()))
                .when(waits && at == over.start && !dark_half, |p| {
                    p.child(div().w(px(1.0)).h(px(16.0)).bg(t.color("foreground")))
                })
        };
        let mut faces = Vec::new();
        for places in code_groups(length, &self.groups) {
            if !faces.is_empty() {
                faces.push(row().flex_none().child(icons::MINUS.size(px(16.0))));
            }
            let count = places.len();
            let boxes = places
                .iter()
                .enumerate()
                .map(|(at, of)| place(*of, at == 0, at + 1 == count));
            // over its neighbors, whose edges it shares
            let next = |of: &usize| over.contains(of) || (over.is_empty() && *of == over.start);
            let lit = places.iter().enumerate().filter(|(_, of)| focused && next(of));
            let lit = lit.map(|(at, _)| {
                let (first, last) = (at == 0, at + 1 == count);
                // it covers the edge it shares with the place before it
                let shared = px(if first { 0.0 } else { 1.0 });
                div()
                    .absolute()
                    .top_0()
                    .left(side * at as f32 - shared)
                    .w(side + shared)
                    .h(side)
                    .border_1()
                    .when(first, |p| p.rounded_l(radius))
                    .when(last, |p| p.rounded_r(radius))
                    .paint(active)
                    .when_some(active.ring, |p, (color, width)| {
                        p.child(
                            halo(color, width, px(0.0))
                                .when(first, |h| h.rounded_l(radius + width))
                                .when(last, |h| h.rounded_r(radius + width)),
                        )
                    })
            });
            faces.push(row().relative().flex_none().children(boxes).children(lit));
        }
        let press = own.clone();
        let size = t.role(TextRole::Base).size;
        let places = row()
            .id(id)
            .role(Role::TextInput)
            .aria_label(field.label.clone())
            .aria_value(self.value.clone())
            .relative()
            .flex_wrap()
            .gap(px(8.0))
            .code_role(&t, TextRole::Base)
            .text_size(px(size * t.mono_scale(size)))
            .when(!shut, |p| {
                p.track_focus(&own.clone().tab_stop(true))
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| window.focus(&press, cx))
                    .on_key_down(keys)
            })
            .when(shut, |p| p.cursor_not_allowed())
            .children(faces)
            .child(probe(field.label.clone()));
        let control = row()
            .relative()
            .w_full()
            .min_w_0()
            .pr(field.end_pad(px(0.0)))
            .child(places);
        let framed = field.clone().frame(control, Some(own), window, cx);
        field.explain(framed, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{at_end, code_from_paste, code_groups, settled};

    #[test]
    fn the_caret_stands_over_a_character_or_in_the_empty_place() {
        // four typed of six: back over the last, then each before it, and no farther
        assert_eq!(at_end(4, 6), 4..4);
        assert_eq!(settled(3, &(4..4), 4, 6), 3..4);
        assert_eq!(settled(3, &(3..4), 4, 6), 2..3);
        assert_eq!(settled(0, &(0..1), 4, 6), 0..1);
        // on again, to the empty place
        assert_eq!(settled(1, &(0..1), 4, 6), 1..2);
        assert_eq!(settled(4, &(3..4), 4, 6), 4..4);
        // a full code stays over its last
        assert_eq!(settled(6, &(5..6), 6, 6), 5..6);
        assert_eq!(settled(0, &(0..1), 0, 6), 0..0);
    }

    #[test]
    fn a_paste_leaves_out_the_separators_a_code_is_written_with() {
        assert_eq!(code_from_paste("123 456"), "123456");
        assert_eq!(code_from_paste(" 123-456\n"), "123456");
        assert_eq!(code_from_paste("123\u{2013}456\u{a0}"), "123456");
        assert_eq!(code_from_paste("123\u{2010}4\u{2015}5\u{2212}6"), "123456");
        // a character the places may refuse stays
        assert_eq!(code_from_paste("12a 456"), "12a456");
    }

    #[test]
    fn places_are_grouped_as_given_when_the_groups_add_up() {
        assert_eq!(code_groups(6, &[3, 3]), vec![vec![0, 1, 2], vec![3, 4, 5]]);
        assert_eq!(code_groups(6, &[3, 2]), vec![vec![0, 1, 2, 3, 4, 5]]);
        assert_eq!(code_groups(4, &[]), vec![vec![0, 1, 2, 3]]);
    }
}
