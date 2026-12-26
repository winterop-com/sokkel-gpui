//! A row of tags as chips (after sokkel-ui's `TagChips`, which has no spec). It shows as many as fit in its container,
//! and a +N chip for the others.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::values::Change;
use crate::{
    Align, Chip, ChipTone, MenuItem, TextRole, Tokens, Tooltip, code_width, fitted, focus, focus_outline, phrase, ring,
    row, text_width, tokens,
};

const GAP: f32 = 4.0;
const HEIGHT: Pixels = px(20.0);

/// The row of tags. It uses the width that is left in its row. In a table, give the column of tags a width.
#[derive(IntoElement)]
pub struct TagChips {
    id: ElementId,
    tags: Vec<SharedString>,
    most: Option<usize>,
    outline: bool,
    plain: bool,
    wrap: bool,
    select: Option<Change<SharedString>>,
}

impl TagChips {
    pub fn new<S: Into<SharedString>>(id: impl Into<ElementId>, tags: impl IntoIterator<Item = S>) -> Self {
        Self {
            id: id.into(),
            tags: tags.into_iter().map(Into::into).collect(),
            most: None,
            outline: false,
            plain: false,
            wrap: false,
            select: None,
        }
    }

    /// The maximum number of tags that show, also if there is space for more.
    pub fn most(mut self, most: usize) -> Self {
        self.most = Some(most);
        self
    }

    /// With a thin edge, not with a light tint.
    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    /// In the normal text face, not in the code face.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// Uses more lines and shows all the tags, as on a card.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// Makes each tag a button that opens the tag or filters by it. The +N chip becomes a menu of the other tags.
    pub fn on_select(mut self, select: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    fn chip(&self, id: (&'static str, usize), words: SharedString, tone: ChipTone) -> Chip {
        let chip = Chip::new(id, words).tone(tone);
        if self.plain { chip } else { chip.mono() }
    }

    /// As wide as a chip with these words is drawn.
    fn width(&self, words: &SharedString, t: &Tokens, window: &Window) -> f32 {
        let words = if self.plain {
            text_width(words, TextRole::Badge, t, window)
        } else {
            code_width(words, TextRole::Badge, t, window)
        };
        f32::from(words) + 12.0
    }

    /// The chips for a width, or all of them.
    fn chips(&self, room: Option<Pixels>, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let t = tokens(window, cx);
        let most = self.most.unwrap_or(self.tags.len()).min(self.tags.len());
        let shown = match room {
            Some(room) => {
                let widths: Vec<_> = self.tags.iter().map(|tag| self.width(tag, &t, window)).collect();
                let more = phrase(cx, "tagChips.more", &[("count", self.tags.len().into())]);
                // a menu's chevron
                let more = self.width(&more, &t, window) + if self.select.is_some() { 16.0 } else { 0.0 };
                fit_count(&widths, room.into(), more).min(most)
            }
            None => most,
        };
        let tone = if self.outline {
            ChipTone::Outline
        } else {
            ChipTone::Neutral
        };
        let mut chips: Vec<AnyElement> = self.tags[..shown]
            .iter()
            .enumerate()
            .map(|(i, tag)| {
                let chip = self.chip(("tag", i), tag.clone(), tone);
                match self.select.clone() {
                    Some(select) => {
                        let tag = tag.clone();
                        chip.on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            select(&tag, window, cx);
                        })
                    }
                    None => chip,
                }
            })
            // the only one that shows is cut short where even it does not fit
            .map(|chip| div().min_w_0().child(chip).into_any_element())
            .collect();
        let rest = &self.tags[shown..];
        if !rest.is_empty() {
            let names = rest.join(", ");
            let count = rest.len();
            let words = phrase(cx, "tagChips.more", &[("count", count.into())]);
            let mut chip = self.chip(("rest", 0), words, ChipTone::Outline);
            chip.quiet = true;
            let said = phrase(
                cx,
                "tagChips.rest",
                &[("count", count.into()), ("tags", names.as_str().into())],
            );
            let chip = match &self.select {
                Some(select) => {
                    let items = rest.iter().map(|tag| -> MenuItem {
                        let (select, tag) = (select.clone(), tag.clone());
                        MenuItem::action(tag.clone(), move |_, window, cx| select(&tag, window, cx)).into()
                    });
                    chip.select_label(said)
                        .menu_align(Align::End)
                        .menu(items)
                        .into_any_element()
                }
                None => {
                    // a stop for the keys, which show the tooltip too
                    let focus = focus((self.id.clone(), "rest"), window, cx);
                    let stop = div()
                        .id("stop")
                        .relative()
                        .role(Role::Label)
                        .aria_label(said)
                        .track_focus(&focus.handle.clone().tab_stop(true))
                        .child(chip)
                        .when(focus.visible, |el| {
                            el.child(ring(focus_outline(&t), t.radius("chip"), px(0.0)))
                        });
                    Tooltip::new(names)
                        .on((self.id.clone(), "names"), focus.visible, stop, window, cx)
                        .into_any_element()
                }
            };
            chips.push(div().flex_none().child(chip).into_any_element());
        }
        chips
    }
}

/// How many of the chips fit, leaving room for the +N chip while not all of them do; never none.
fn fit_count(widths: &[f32], room: f32, more: f32) -> usize {
    let mut taken = 0.0;
    let mut count = 0;
    for (i, width) in widths.iter().enumerate() {
        taken += width + if i > 0 { GAP } else { 0.0 };
        let rest = if i + 1 < widths.len() { GAP + more } else { 0.0 };
        if taken + rest <= room + 0.5 {
            count = i + 1;
        }
    }
    count.max(1)
}

impl RenderOnce for TagChips {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let line = div().id(self.id.clone()).flex_1().min_w_0();
        if self.tags.is_empty() {
            return line;
        }
        if self.wrap {
            let chips = self.chips(None, window, cx);
            return line.flex().flex_wrap().gap(px(GAP)).children(chips);
        }
        // what sizes itself by its content, as a table's cell does, gives them the room to all show
        let t = tokens(window, cx);
        let widths = self.tags.iter().map(|tag| self.width(tag, &t, window));
        let natural = widths.sum::<f32>() + GAP * (self.tags.len() - 1) as f32;
        let chips = fitted(
            |_, _| HEIGHT,
            move |size, window, cx| {
                let chips = self.chips(Some(size.width), window, cx);
                row().size_full().gap(px(GAP)).children(chips)
            },
        );
        line.child(chips.natural(px(natural.ceil())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_fit_as_leave_room_for_the_count() {
        let widths = [40.0, 40.0, 40.0];
        assert_eq!(fit_count(&widths, 128.0, 30.0), 3);
        assert_eq!(fit_count(&widths, 127.0, 30.0), 2);
        assert_eq!(fit_count(&widths, 100.0, 30.0), 1);
        assert_eq!(fit_count(&widths, 10.0, 30.0), 1, "one always shows");
    }
}
