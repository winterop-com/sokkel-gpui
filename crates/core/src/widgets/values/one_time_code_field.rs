//! One-time code field (sokkel-design `parts/one-time-code-field`): a short code typed into its
//! places.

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
    /// Six digits in one group.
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

    /// The code typed so far.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }

    pub fn length(mut self, length: usize) -> Self {
        self.length = length;
        self
    }

    /// How the places are grouped, a dash between: `[3, 3]`.
    pub fn groups(mut self, groups: impl IntoIterator<Item = usize>) -> Self {
        self.groups = groups.into_iter().collect();
        self
    }

    /// Letters are taken too.
    pub fn alphanumeric(mut self) -> Self {
        self.letters = true;
        self
    }

    /// Takes the focus when it is first drawn.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Told the code each time a character is typed, pasted or taken away.
    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Told the code once every place is filled, such as to send it.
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

        // The places have no caret to move: what is typed goes in the next one and Backspace takes
        // the last away, so the keys are read here and not by an input.
        let keys = {
            let (code, busy) = (code.clone(), field.busy);
            let (change, complete) = (self.change, self.complete);
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                // a code being checked stands until the answer is in
                if busy {
                    return;
                }
                let stroke = &event.keystroke;
                let takes = |c: &char| c.is_ascii_digit() || (letters && c.is_ascii_alphabetic());
                let mut next = code.clone();
                if stroke.modifiers.secondary(cx) && stroke.key == "v" {
                    let pasted = cx.read_from_clipboard().and_then(|item| item.text());
                    let pasted = code_from_paste(&pasted.unwrap_or_default());
                    // one character the places do not take refuses the whole paste
                    if !pasted.is_empty() && pasted.chars().all(|c| takes(&c)) {
                        if next.len() == length {
                            next.clear();
                        }
                        next.extend(pasted.chars());
                    }
                } else if stroke.key == "backspace" {
                    if stroke.modifiers.platform {
                        next.clear();
                    } else {
                        next.pop();
                    }
                } else if !stroke.modifiers.platform && !stroke.modifiers.control {
                    let typed = stroke.key_char.as_deref().unwrap_or_default().chars();
                    next.extend(typed.filter(takes));
                }
                next.truncate(length);
                if next == code {
                    return;
                }
                cx.stop_propagation();
                let filled = next.len() == length;
                let next = SharedString::from(next.into_iter().collect::<String>());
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
        let next = code.len().min(length.saturating_sub(1));
        let blinks = focused && code.len() < length && !cx.reduce_motion();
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
                .when(focused && at == code.len() && !dark_half, |p| {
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
            let lit = places.iter().position(|of| *of == next).filter(|_| focused);
            let over = lit.map(|at| {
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
            faces.push(row().relative().flex_none().children(boxes).children(over));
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
    use super::{code_from_paste, code_groups};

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
