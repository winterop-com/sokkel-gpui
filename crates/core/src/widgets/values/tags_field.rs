//! Tags field (sokkel-design `parts/tags-field`): more than one short value in one field, each as a chip.

use std::rc::Rc;

use gpui::{
    App, ElementId, Entity, Focusable as _, KeyDownEvent, MouseButton, Role, SharedString, Window, div, prelude::*, px,
};
use gpui_base::input::{Backspace, Escape, InputAccessibility, InputEvent, InputState, MoveEnd, MoveHome};

use super::{
    entry::Change,
    line::{input_or_text, line, write},
};
use crate::parts::keep_focus;
use crate::widgets::{field::halo, menu::Highlight};
use crate::{
    Align, Chip, Field, Fielded, Issue, IssueTone, PaintExt, Place, Side, attach, focus, phrase, popup_surface, probe,
    row, style_input, tokens, word,
};

/// How many suggestions the list shows at most.
const SHOWN: usize = 6;

/// What adding tags left out: the last one already in, or the first one past the most it takes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Refusal {
    Duplicate(SharedString),
    Full(usize),
}

/// Adds each of `raws` in turn to `tags`, normalized, skipping an empty one, one already in and any
/// past `max`, each checked against the tags added before it.
fn add_tags(
    tags: &[SharedString],
    raws: &[&str],
    normalize: &dyn Fn(&str) -> String,
    max: Option<usize>,
) -> (Vec<SharedString>, Option<Refusal>) {
    let mut next = tags.to_vec();
    let mut refused = None;
    for raw in raws {
        let tag = SharedString::from(normalize(raw));
        if tag.is_empty() {
            continue;
        }
        if next.contains(&tag) {
            refused = Some(Refusal::Duplicate(tag));
        } else if let Some(max) = max.filter(|max| next.len() >= *max) {
            refused = Some(Refusal::Full(max));
            break;
        } else {
            next.push(tag);
        }
    }
    (next, refused)
}

#[derive(IntoElement)]
pub struct TagsField {
    field: Field,
    tags: Vec<SharedString>,
    suggestions: Vec<SharedString>,
    max: Option<usize>,
    normalize: Rc<dyn Fn(&str) -> String>,
    placeholder: SharedString,
    change: Option<Change<[SharedString]>>,
}

#[derive(Default)]
struct Typing {
    refused: Option<SharedString>,
    marked: Highlight,
}

impl TagsField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label),
            tags: Vec::new(),
            suggestions: Vec::new(),
            max: None,
            normalize: Rc::new(|text| text.trim().to_owned()),
            placeholder: SharedString::default(),
            change: None,
        }
    }

    /// The tags in the field, in order.
    pub fn value<S: Into<SharedString>>(mut self, tags: impl IntoIterator<Item = S>) -> Self {
        self.tags = tags.into_iter().map(Into::into).collect();
        self
    }

    /// Tags to suggest below the field while the user types. The list shows those that contain the text and are not in
    /// the field.
    pub fn suggestions<S: Into<SharedString>>(mut self, suggestions: impl IntoIterator<Item = S>) -> Self {
        self.suggestions = suggestions.into_iter().map(Into::into).collect();
        self
    }

    /// The maximum number of tags.
    pub fn max(mut self, max: impl Into<Option<usize>>) -> Self {
        self.max = max.into();
        self
    }

    /// Makes a tag from the typed text, such as in lower case. The default removes the spaces at its ends.
    pub fn normalize(mut self, normalize: impl Fn(&str) -> String + 'static) -> Self {
        self.normalize = Rc::new(normalize);
        self
    }

    /// The text while there are no tags.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// Called with the tags after each addition or removal.
    pub fn on_change(mut self, change: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl Fielded for TagsField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl RenderOnce for TagsField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let mut field = self.field;
        let id = field.id.clone();
        let takes = !(field.shut() || field.busy);
        let tags = Rc::new(self.tags);
        let typing = window.use_keyed_state((id.clone(), "typing"), cx, |_, _| Typing::default());

        // Adds what was typed and leaves `rest` in the input.
        let add = {
            let (tags, typing, normalize, change) = (
                tags.clone(),
                typing.clone(),
                self.normalize.clone(),
                self.change.clone(),
            );
            let max = self.max;
            Rc::new(
                move |input: &Entity<InputState>, raws: &[&str], rest: &str, window: &mut Window, cx: &mut App| {
                    let (next, refused) = add_tags(&tags, raws, &*normalize, max);
                    let refused = refused.map(|refused| match refused {
                        Refusal::Duplicate(tag) => phrase(cx, "tagsField.duplicate", &[("tag", (&tag).into())]),
                        Refusal::Full(max) => phrase(cx, "tagsField.full", &[("count", max.into())]),
                    });
                    typing.update(cx, |typing, cx| {
                        *typing = Typing {
                            refused,
                            marked: Highlight::default(),
                        };
                        cx.notify();
                    });
                    write(input, rest.to_owned(), window, cx);
                    if let Some(change) = change.as_ref().filter(|_| next.len() > tags.len()) {
                        change(&next, window, cx);
                    }
                },
            )
        };
        let input = {
            let (add, typing) = (add.clone(), typing.clone());
            line(
                (id.clone(), "input"),
                move |event, input, window, cx| {
                    let text = input.read(cx).value();
                    match event {
                        InputEvent::Change => match text.rsplit_once(',') {
                            Some((whole, rest)) => {
                                add(input, &whole.split(',').collect::<Vec<_>>(), rest, window, cx);
                            }
                            None => typing.update(cx, |typing, cx| {
                                *typing = Typing::default();
                                cx.notify();
                            }),
                        },
                        InputEvent::Blur if takes && !text.trim().is_empty() => add(input, &[&text], "", window, cx),
                        _ => {}
                    }
                },
                window,
                cx,
            )
        };
        let text = input.read(cx).value();
        let typed = (self.normalize)(&text).to_lowercase();
        let offered: Rc<Vec<SharedString>> = Rc::new(if takes && !typed.is_empty() {
            let fits = |one: &&SharedString| one.to_lowercase().contains(&typed) && !tags.contains(one);
            self.suggestions.iter().filter(fits).take(SHOWN).cloned().collect()
        } else {
            Vec::new()
        });
        let marked = typing.read(cx).marked.at.filter(|at| *at < offered.len());
        if let Some(refused) = typing.read(cx).refused.clone().filter(|_| field.issues.is_empty()) {
            field.issues.push(Issue::critical(refused));
        }

        let handle = input.focus_handle(cx);
        let within = focus((id.clone(), "frame"), window, cx).handle;
        keep_focus((id.clone(), "kept"), &within, &handle, window, cx);
        let focused = within.contains_focused(window, cx);
        let ink = t.paint("text-field.base.rest.control");
        style_input(&input, ink, &t, cx);
        let placeholder = if tags.is_empty() {
            self.placeholder
        } else {
            SharedString::default()
        };
        input.update(cx, |input, cx| {
            input.set_disabled(field.shut(), cx);
            input.set_readonly(!takes, cx);
            if input.presentation().placeholder() != &placeholder {
                input.set_placeholder(placeholder, window, cx);
            }
            input
                .set_accessibility(InputAccessibility::new(Some(Role::ComboBox)).with_label(Some(field.label.clone())));
        });

        let keys = {
            let (add, offered, typing, input) = (add.clone(), offered.clone(), typing.clone(), input.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                match event.keystroke.key.as_str() {
                    way @ ("down" | "up") if !offered.is_empty() => typing.update(cx, |typing, cx| {
                        typing.marked.step(way == "down", &vec![true; offered.len()]);
                        cx.notify();
                    }),
                    "enter" if !event.keystroke.modifiers.modified() => {
                        let text = input.read(cx).value();
                        let tag = marked.map_or(text, |at| offered[at].clone());
                        if tag.trim().is_empty() {
                            return;
                        }
                        add(&input, &[&tag], "", window, cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }
        };
        let to_end = |last: bool| {
            let (typing, count) = (typing.clone(), offered.len());
            move |cx: &mut App| {
                if count > 0 {
                    cx.stop_propagation();
                    typing.update(cx, |typing, cx| {
                        typing.marked = Highlight::standing(Some(if last { count - 1 } else { 0 }));
                        cx.notify();
                    });
                }
            }
        };
        let (home, end) = (to_end(false), to_end(true));
        let back = {
            let (tags, change, input) = (tags.clone(), self.change.clone(), input.clone());
            move |_: &Backspace, window: &mut Window, cx: &mut App| match &change {
                Some(change) if input.read(cx).value().is_empty() && !tags.is_empty() => {
                    change(&tags[..tags.len() - 1], window, cx);
                }
                _ => cx.propagate(),
            }
        };
        let escape = {
            let (input, typing, open) = (input.clone(), typing.clone(), !offered.is_empty());
            move |_: &Escape, window: &mut Window, cx: &mut App| {
                if !open {
                    cx.propagate();
                    return;
                }
                write(&input, "", window, cx);
                typing.update(cx, |typing, cx| {
                    *typing = Typing::default();
                    cx.notify();
                });
            }
        };

        let critical = field.tone() == Some(IssueTone::Critical);
        let warned = field.tone() == Some(IssueTone::Warning);
        let look = t.paint(&format!(
            "tags-field.base.{}.frame",
            match (field.shut(), focused, critical) {
                (true, ..) => "disabled",
                (_, true, _) => "focus",
                (_, _, true) => "refused",
                _ => "rest",
            }
        ));
        let chips = tags.iter().enumerate().map(|(at, tag)| {
            let remove = {
                let (tags, typing, change, handle) =
                    (tags.clone(), typing.clone(), self.change.clone(), handle.clone());
                move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    typing.update(cx, |typing, cx| {
                        typing.refused = None;
                        cx.notify();
                    });
                    if let Some(change) = &change {
                        let mut rest = tags.to_vec();
                        rest.remove(at);
                        change(&rest, window, cx);
                    }
                    window.focus(&handle, cx);
                }
            };
            Chip::new((id.clone(), format!("tag-{tag}")), tag.clone()).when(takes, |chip| {
                chip.on_remove(remove)
                    .remove_label(phrase(cx, "tagsField.remove", &[("tag", tag.into())]))
            })
        });
        let chips = chips.collect::<Vec<_>>();
        let press = handle.clone();
        let frame = field
            .control(false, &t)
            .h_auto()
            .min_h(t.target(t.density("control")))
            .flex_wrap()
            .gap(px(4.0))
            .pl(px(6.0))
            .pr(field.end_pad(px(6.0)))
            .py(px(4.0))
            .when(!warned || focused, |f| f.paint(look))
            .when_some(look.ring, |f, (color, width)| {
                f.child(halo(color, width, t.radius("control")))
            })
            .track_focus(&within)
            .when(takes, |f| {
                f.on_key_down(keys)
                    .capture_action(move |_: &MoveHome, _, cx| home(cx))
                    .capture_action(move |_: &MoveEnd, _, cx| end(cx))
                    .on_action(back)
                    .on_action(escape)
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&press, cx);
                        window.prevent_default();
                    })
            })
            .children(chips)
            .child(
                row()
                    .flex_1()
                    .min_w(px(96.0))
                    .h(px(24.0))
                    .px(px(4.0))
                    .relative()
                    .child(input_or_text(&input, &field.label, field.shut(), ink, &t, cx))
                    .child(probe(field.label.clone())),
            );

        let list = (!offered.is_empty()).then(|| {
            let t = t.clone();
            move |width| {
                let rows = offered.iter().enumerate().map(|(at, one)| {
                    let state = if marked == Some(at) { "marked" } else { "rest" };
                    let (add, input, tag, typing) = (add.clone(), input.clone(), one.clone(), typing.clone());
                    row()
                        .id(("option", at))
                        .role(Role::ListBoxOption)
                        .aria_label(one.clone())
                        .aria_selected(marked == Some(at))
                        .relative()
                        .min_h(t.target(t.density("control")))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(t.length("radius-md"))
                        .cursor_default()
                        .paint(t.paint(&format!("tags-field.base.{state}.option")))
                        .on_mouse_move(move |_, _, cx| {
                            if marked != Some(at) {
                                typing.update(cx, |typing, cx| {
                                    typing.marked = Highlight::standing(Some(at));
                                    cx.notify();
                                });
                            }
                        })
                        // at the press, before the input is left and adds what was typed
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            add(&input, &[&tag], "", window, cx);
                        })
                        .child(one.clone())
                        .child(probe(one.clone()))
                });
                (
                    popup_surface(&t).w(width).p(px(4.0)).occlude(),
                    rows.collect::<Vec<_>>(),
                )
            }
        });
        let label = word(cx, "tagsField.suggestions");
        let list_id = ElementId::from((id, "list"));
        let mut control = attach(frame).place(Place::new(Side::Bottom, Align::Start).gap(px(4.0)));
        if let Some(list) = list {
            control = control.hangs().popup(move |room, _, _| {
                let (surface, rows) = list(room.trigger.size.width);
                surface.id(list_id).role(Role::ListBox).aria_label(label).children(rows)
            });
        }
        let control = div().relative().w_full().min_w_0().child(control);
        let framed = field.clone().frame(control, Some(handle), window, cx);
        field.explain(framed, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trimmed(text: &str) -> String {
        text.trim().to_owned()
    }

    #[test]
    fn a_paste_adds_every_tag_that_fits() {
        let tags = ["harbor".into()];
        let (next, refused) = add_tags(&tags, &[" tide ", "", "wind"], &trimmed, None);
        assert_eq!(next, ["harbor", "tide", "wind"]);
        assert_eq!(refused, None);
    }

    #[test]
    fn a_tag_in_already_or_past_the_most_is_refused() {
        let tags = ["harbor".into()];
        let (next, refused) = add_tags(&tags, &["harbor", "tide", "tide"], &trimmed, None);
        assert_eq!(next, ["harbor", "tide"]);
        assert_eq!(refused, Some(Refusal::Duplicate("tide".into())));
        let (next, refused) = add_tags(&tags, &["tide", "wind", "harbor"], &trimmed, Some(2));
        assert_eq!(next, ["harbor", "tide"]);
        assert_eq!(refused, Some(Refusal::Full(2)));
    }
}
