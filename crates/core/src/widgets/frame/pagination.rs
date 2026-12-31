//! Pagination (sokkel-ui's primitive `pagination`): the numbers of the pages of a list, with a step back and a step
//! forward.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::values::Change;
use crate::{Button, col, focus, icons, probe, row, tokens, word};

/// The first page, the last page, the current page and the pages beside it. A gap is in place of the others. On a phone,
/// the steps show only their chevrons, and the pages beside the current one show only if there is space. Pages count
/// from 0, as in [`crate::TablePage`]. A table has its own pager.
#[derive(IntoElement)]
pub struct Pagination {
    id: ElementId,
    page: usize,
    pages: usize,
    around: usize,
    numbers: bool,
    inline: bool,
    disabled: bool,
    previous: Option<SharedString>,
    next: Option<SharedString>,
    change: Option<Change<usize>>,
}

impl Pagination {
    /// `page` is the current page, counted from 0, and `pages` is the number of pages.
    pub fn new(id: impl Into<ElementId>, page: usize, pages: usize) -> Self {
        let pages = pages.max(1);
        Self {
            id: id.into(),
            page: page.min(pages - 1),
            pages,
            around: 1,
            numbers: true,
            inline: false,
            disabled: false,
            previous: None,
            next: None,
            change: None,
        }
    }

    /// The number of pages that show on each side of the current one. The default is 1.
    pub fn around(mut self, around: usize) -> Self {
        self.around = around;
        self
    }

    /// Shows only the two steps. If the app does not know the number of pages, it gives `page + 2` while there are more
    /// pages, and `page + 1` on the last page.
    pub fn no_numbers(mut self) -> Self {
        self.numbers = false;
        self
    }

    /// As wide as its content, for a row with other content. Without it, the pagination is in the center of its
    /// container.
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }

    /// The user cannot change the page, as while the app loads one.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The words of the step back, such as "Newer".
    pub fn previous(mut self, words: impl Into<SharedString>) -> Self {
        self.previous = Some(words.into());
        self
    }

    /// The words of the step forward, such as "Older".
    pub fn next(mut self, words: impl Into<SharedString>) -> Self {
        self.next = Some(words.into());
        self
    }

    /// Gets the new page, counted from 0.
    pub fn on_change(mut self, change: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Page(usize),
    /// Two or more pages that do not show.
    Gap,
}

/// The pages that show: the ends, `page`, and `around` on each side of it. One page alone is never a gap, because its
/// number needs no more room than the gap.
fn slots(page: usize, pages: usize, around: usize) -> Vec<Slot> {
    let last = pages.max(1) - 1;
    let page = page.min(last);
    let beside = page.saturating_sub(around)..=page.saturating_add(around).min(last);
    let mut slots = Vec::new();
    let mut before: Option<usize> = None;
    for shown in [0].into_iter().chain(beside).chain([last]) {
        match before.map(|before| shown.saturating_sub(before)) {
            Some(0) => continue,
            Some(2) => slots.push(Slot::Page(shown - 1)),
            Some(3..) => slots.push(Slot::Gap),
            _ => {}
        }
        slots.push(Slot::Page(shown));
        before = Some(shown);
    }
    slots
}

impl RenderOnce for Pagination {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (page, last) = (self.page, self.pages - 1);
        let named = |name: String| ElementId::from((self.id.clone(), name));
        let number = |page: usize| named(format!("page-{page}"));
        let (back, forward) = (named("previous".into()), named("next".into()));
        let (first, end) = (self.disabled || page == 0, self.disabled || page == last);
        let focuses = [&back, &forward].map(|step| focus(step.clone(), window, cx).handle);

        // A step that is at its end is disabled, and a button that is disabled loses the focus. The current number or
        // the other step gets it, so that one more press on the key does nothing or goes back.
        if !self.disabled {
            let current = self.numbers.then(|| focus(number(page), window, cx).handle);
            for (at, shut) in [first, end].into_iter().enumerate() {
                let other = [first, end][1 - at];
                let to = current.clone().or_else(|| (!other).then(|| focuses[1 - at].clone()));
                if let Some(to) = to.filter(|_| shut && focuses[at].is_focused(window)) {
                    let step = focuses[at].clone();
                    window.defer(cx, move |window, cx| {
                        if step.is_focused(window) {
                            window.focus(&to, cx);
                        }
                    });
                }
            }
        }

        let goes = |to: usize| {
            let change = self.change.clone().filter(|_| to != page);
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(change) = &change {
                    change(&to, window, cx);
                }
            }
        };
        let step = |id: ElementId, words: Option<SharedString>, message: &str, name: &str, cx: &App| {
            Button::new(id, words.unwrap_or_else(|| word(cx, message)))
                .named(word(cx, name))
                .ghost()
                .square(t.phone)
        };
        let previous = step(
            back,
            self.previous.clone(),
            "pagination.previous",
            "pagination.previousLabel",
            cx,
        )
        .icon(icons::CHEVRON_LEFT)
        .focus(focuses[0].clone())
        .disabled(first)
        .on_click(goes(page.saturating_sub(1)));
        let next = step(
            forward,
            self.next.clone(),
            "pagination.next",
            "pagination.nextLabel",
            cx,
        );
        let next = match t.phone {
            true => next.icon(icons::CHEVRON_RIGHT),
            false => next.icon_end(icons::CHEVRON_RIGHT),
        };
        let next = next
            .focus(focuses[1].clone())
            .disabled(end)
            .on_click(goes((page + 1).min(last)));

        let side = t.density("control");
        let shown = match self.numbers {
            true => slots(page, self.pages, self.around),
            false => Vec::new(),
        };
        // with the two steps, a phone has room for five numbers of the width of a finger
        let shown = match t.phone && shown.len() > 5 {
            true => slots(page, self.pages, 0),
            false => shown,
        };
        let numbers = shown.into_iter().map(|slot| match slot {
            Slot::Page(one) => Button::new(number(one), (one + 1).to_string())
                .focus(focus(number(one), window, cx).handle)
                .page(one == page)
                .disabled(self.disabled)
                .on_click(goes(one))
                .into_any_element(),
            // a screen reader does not say the gap, as on the web
            Slot::Gap => row()
                .relative()
                .flex_none()
                .justify_center()
                .h(side)
                .w(if t.phone { t.px(24.0) } else { side })
                .when(self.disabled, |gap| gap.opacity(t.number("disabled-opacity")))
                .child(icons::ELLIPSIS.size(t.px(16.0)))
                .child(probe(word(cx, "pagination.more")))
                .into_any_element(),
        });
        // one page alone has no steps, as on the web
        let steps = !self.numbers || last > 0;
        let line = row()
            .flex_wrap()
            .justify_center()
            .gap(px(if t.phone { 1.0 } else { 2.0 }))
            .children(steps.then_some(previous))
            .children(numbers)
            .children(steps.then_some(next));
        col()
            .id(self.id.clone())
            .role(Role::Navigation)
            .aria_label(word(cx, "pagination.label"))
            .min_w_0()
            .map(|nav| match self.inline {
                true => nav.flex_none(),
                false => nav.w_full().items_center(),
            })
            .child(div().child(line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slots as a person reads them, with the pages counted from 1.
    fn read(page: usize, pages: usize, around: usize) -> String {
        let words = slots(page - 1, pages, around).into_iter().map(|slot| match slot {
            Slot::Page(one) if one + 1 == page => format!("[{}]", one + 1),
            Slot::Page(one) => (one + 1).to_string(),
            Slot::Gap => "..".into(),
        });
        words.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn the_pages_of_the_web_story() {
        assert_eq!(read(2, 12, 1), "1 [2] 3 .. 12");
        assert_eq!(read(1, 2, 1), "[1] 2");
        assert_eq!(read(1, 1, 1), "[1]");
    }

    #[test]
    fn the_ends_and_the_pages_beside_the_current_one_show() {
        assert_eq!(read(1, 12, 1), "[1] 2 .. 12");
        assert_eq!(read(6, 12, 1), "1 .. 5 [6] 7 .. 12");
        assert_eq!(read(12, 12, 1), "1 .. 11 [12]");
        assert_eq!(read(6, 12, 2), "1 .. 4 5 [6] 7 8 .. 12");
        assert_eq!(read(6, 12, 0), "1 .. [6] .. 12");
    }

    #[test]
    fn a_gap_is_never_one_page() {
        assert_eq!(read(3, 12, 1), "1 2 [3] 4 .. 12");
        assert_eq!(read(4, 12, 1), "1 2 3 [4] 5 .. 12");
        assert_eq!(read(5, 12, 1), "1 .. 4 [5] 6 .. 12");
        assert_eq!(read(9, 12, 1), "1 .. 8 [9] 10 11 12");
        assert_eq!(read(3, 5, 0), "1 2 [3] 4 5");
        for pages in 1..30 {
            for page in 1..=pages {
                let slots = slots(page - 1, pages, 1);
                assert!(slots.contains(&Slot::Page(page - 1)));
                assert!(slots.len() <= 7, "{pages} pages");
                for three in slots.windows(3) {
                    if let [Slot::Page(before), Slot::Gap, Slot::Page(after)] = three {
                        assert!(after - before > 2, "page {page} of {pages}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_page_after_the_last_and_very_many_pages() {
        assert_eq!(slots(9, 3, 1), slots(2, 3, 1));
        assert_eq!(slots(0, 0, 1), [Slot::Page(0)]);
        assert_eq!(read(1, usize::MAX, 1), format!("[1] 2 .. {}", usize::MAX));
    }
}
