//! The popups on top of the editor's text: the suggested words while the user types, and the text for a place on hover.

use std::rc::Rc;

use gpui::{
    Div, Entity, ListSizingBehavior, Role, SharedString, Stateful, UniformListScrollHandle, div, prelude::*, px,
    uniform_list,
};

use super::super::code::MarkTone;
use super::CodeEditorState;
use super::offers::{CompletionKind, Item, matched};
use crate::{Icon, PaintExt, TextExt, TextRole, Tokens, col, icons, probe, row, scrollbar, tokens};

/// The popover's frame here: `border` and `radius-control`, its text in `text.xs`.
fn surface(t: &Tokens) -> Div {
    col()
        .paint(t.paint("code-editor.base.rest.tooltip"))
        .border_1()
        .corner(t, "control")
        .elevation(t, "pop")
        .text_role(t, TextRole::Xs)
        .overflow_hidden()
}

/// One part of what a place says.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Tip {
    /// A problem's message, after a 3 wide rule in its tone.
    Problem(MarkTone, SharedString),
    /// A schema key's type, muted in the code face.
    Detail(SharedString),
    /// What a word is, a key's description.
    Text(SharedString),
}

pub(super) fn tip(parts: &[Tip], t: &Tokens) -> Div {
    let words = || div().px(px(10.0)).py(px(6.0));
    surface(t).max_w(px(448.0)).children(parts.iter().map(|part| {
        match part {
            Tip::Problem(tone, message) => {
                let rule = t.paint(&format!("code-editor.base.{}.tooltip", tone.key())).rule;
                words()
                    .border_l(px(3.0))
                    .when_some(rule, |el, rule| el.border_color(rule))
                    .child(message.clone())
            }
            Tip::Detail(kind) => words()
                .pb(px(0.0))
                .font_family(t.mono(400.0))
                .text_color(t.color("muted-foreground"))
                .child(kind.clone()),
            Tip::Text(text) => words().child(text.clone()),
        }
    }))
}

fn icon_of(kind: CompletionKind) -> Icon {
    match kind {
        CompletionKind::Function => icons::SQUARE_FUNCTION,
        CompletionKind::Keyword => icons::KEY,
        CompletionKind::Variable => icons::VARIABLE,
        CompletionKind::Property => icons::BOX,
        CompletionKind::Constant => icons::PI,
        CompletionKind::Type => icons::TYPE,
        CompletionKind::Enum => icons::LIST,
        CompletionKind::Link => icons::LINK,
        CompletionKind::Text => icons::LETTER_TEXT,
    }
}

/// The words offered, the chosen one's own words beside them.
pub(super) fn list(
    state: &Entity<CodeEditorState>,
    items: &Rc<[Item]>,
    typed: String,
    chosen: usize,
    scroll: &UniformListScrollHandle,
    t: &Tokens,
) -> Div {
    // the list is as wide as its longest word and draws the ones in sight
    let length = |item: &Item| {
        let detail = item.word.detail.as_ref();
        item.word.label.chars().count() + detail.map_or(0, |detail| detail.chars().count() + 2)
    };
    let widest = (0..items.len()).max_by_key(|at| length(&items[*at])).unwrap_or(0);
    let rows = {
        let (state, items) = (state.clone(), items.clone());
        uniform_list("offers", items.len(), move |seen, window, cx| {
            let t = tokens(window, cx);
            seen.map(|i| option(&state, &items[i], &typed, i, i == chosen, &t))
                .collect()
        })
    };
    let info = items.get(chosen).and_then(|item| item.word.info.clone());
    row()
        .items_start()
        .gap(px(4.0))
        .occlude()
        .child(
            surface(t)
                .relative()
                .min_w(px(160.0))
                .font_family(t.mono(400.0))
                .child(
                    div().id("offered").role(Role::ListBox).child(
                        rows.max_h(px(256.0))
                            .with_sizing_behavior(ListSizingBehavior::Infer)
                            .with_width_from_item(Some(widest))
                            .track_scroll(scroll),
                    ),
                )
                .child(scrollbar("offers-bar", &scroll.0.borrow().base_handle, t)),
        )
        .when_some(info, |el, info| {
            el.child(surface(t).max_w(px(384.0)).px(px(10.0)).py(px(6.0)).child(info))
        })
}

fn option(
    state: &Entity<CodeEditorState>,
    item: &Item,
    typed: &str,
    at: usize,
    chosen: bool,
    t: &Tokens,
) -> Stateful<Div> {
    let muted = t.color("muted-foreground");
    let paint = t.paint(if chosen {
        "code-editor.base.selected.completion"
    } else {
        "code-editor.base.rest.completion"
    });
    let label = &item.word.label;
    let mut pieces = Vec::new();
    let mut last = 0;
    for (from, to) in matched(label, typed).unwrap_or_default() {
        pieces.push((&label[last..from], 400.0));
        pieces.push((&label[from..to], 600.0));
        last = to;
    }
    pieces.push((&label[last..], 400.0));
    let words = pieces
        .into_iter()
        .filter(|(piece, _)| !piece.is_empty())
        .map(|(piece, weight)| div().font_family(t.mono(weight)).child(piece.to_owned()));
    row()
        .id(at)
        .role(Role::ListBoxOption)
        .aria_label(label.clone())
        .aria_selected(chosen)
        .relative()
        .w_full()
        .flex_none()
        .px(px(8.0))
        .py(px(2.0))
        .whitespace_nowrap()
        .cursor_pointer()
        .paint(paint)
        .child(
            icon_of(item.word.kind)
                .size(px(12.0))
                .ink(if chosen { paint.ink.unwrap_or(muted) } else { muted })
                .into_any_element(),
        )
        .child(
            row()
                .ml(px(6.0))
                .when(item.deprecated, |el| el.line_through().text_color(muted))
                .children(words),
        )
        .children(item.word.detail.clone().map(|detail| {
            div()
                .ml(px(12.0))
                .when(!chosen, |el| el.text_color(muted))
                .child(detail)
        }))
        .child(probe(label.clone()))
        .on_mouse_down(gpui::MouseButton::Left, {
            let state = state.clone();
            // the text keeps the focus
            move |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                state.update(cx, |state, cx| state.accept(at, window, cx));
            }
        })
}
