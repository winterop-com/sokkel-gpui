//! Accordion (sokkel-ui's primitive `accordion`): sections below each other, each with a header that opens it.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::parts::pressable;
use crate::widgets::values::Change;
use crate::{TextExt, TextRole, Weight, col, focus_outline, icons, probe, ring, row, tokens};

/// One section of an [`Accordion`]. Its children show while it is open.
pub struct AccordionItem {
    value: SharedString,
    title: SharedString,
    face: Option<AnyElement>,
    disabled: bool,
    children: Vec<AnyElement>,
}

impl AccordionItem {
    /// `value` is the name of the section for the app, and `title` is its header.
    pub fn new(value: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            title: title.into(),
            face: None,
            disabled: false,
            children: Vec::new(),
        }
    }

    /// The content of the header in place of the title, such as the name of a step and its duration. A screen reader
    /// still says the title.
    pub fn face(mut self, face: impl IntoElement) -> Self {
        self.face = Some(face.into_any_element());
        self
    }

    /// The user cannot open or close the section, and Tab does not reach it.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl ParentElement for AccordionItem {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

/// Sections of which one is open at a time, or more with [`Accordion::multiple`]. Enter, Space or a press opens and
/// closes a section. For one section alone, use [`crate::Unfoldable`].
#[derive(IntoElement)]
pub struct Accordion {
    id: ElementId,
    items: Vec<AccordionItem>,
    multiple: bool,
    open: Option<Vec<SharedString>>,
    default_open: Vec<SharedString>,
    change: Option<Change<Vec<SharedString>>>,
}

impl Accordion {
    pub fn new(id: impl Into<ElementId>, items: impl IntoIterator<Item = AccordionItem>) -> Self {
        Self {
            id: id.into(),
            items: items.into_iter().collect(),
            multiple: false,
            open: None,
            default_open: Vec::new(),
            change: None,
        }
    }

    /// Lets more than one section be open at the same time.
    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    /// The values of the open sections, when the app controls them. Without it, the accordion controls them itself.
    pub fn open<V: Into<SharedString>>(mut self, open: impl IntoIterator<Item = V>) -> Self {
        self.open = Some(open.into_iter().map(Into::into).collect());
        self
    }

    /// The values of the sections that are open at the start.
    pub fn default_open<V: Into<SharedString>>(mut self, open: impl IntoIterator<Item = V>) -> Self {
        self.default_open = open.into_iter().map(Into::into).collect();
        self
    }

    /// Gets the values of all the open sections after a change.
    pub fn on_change(mut self, change: impl Fn(&Vec<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// The open sections after a press on the header of `value`.
fn turned(open: &[SharedString], value: &SharedString, multiple: bool) -> Vec<SharedString> {
    let others = open.iter().filter(|one| *one != value && multiple).cloned();
    let opens = !open.contains(value);
    others.chain(opens.then(|| value.clone())).collect()
}

impl RenderOnce for Accordion {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let start = self.default_open;
        let own = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| start);
        let held = self.open.is_some();
        let open = Rc::new(self.open.unwrap_or_else(|| own.read(cx).clone()));
        let (multiple, change) = (self.multiple, self.change);
        let last = self.items.len().saturating_sub(1);
        let edge = t.color("border");
        let radius = t.length("radius-lg");

        let items = self.items.into_iter().enumerate().map(|(nth, item)| {
            let shown = open.contains(&item.value);
            let id = ElementId::from((self.id.clone(), item.value.clone()));
            let line = row()
                .items_start()
                .w_full()
                .min_w_0()
                .gap(t.px(8.0))
                .child(div().flex_1().min_w_0().child(match item.face {
                    Some(face) => face,
                    None => div().child(item.title.clone()).into_any_element(),
                }))
                .child(
                    if shown { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN }
                        .size(t.px(16.0))
                        .ink(t.color("muted-foreground")),
                );
            let head = if item.disabled {
                let named = item.title.clone();
                let head = div().id(id.clone()).role(Role::Button).aria_label(item.title.clone());
                let head = head.child(probe(named)).opacity(t.number("disabled-opacity"));
                crate::noted(padded(head, &t).aria_expanded(shown).child(line), |node| {
                    node.set_disabled()
                })
                .into_any_element()
            } else {
                let (face, focus) = pressable(id.clone(), item.title.clone(), window, cx);
                let (own, open, change, value) = (own.clone(), open.clone(), change.clone(), item.value.clone());
                padded(face, &t)
                    .aria_expanded(shown)
                    .hover(|face| face.underline())
                    .child(line)
                    .when(focus.visible, |face| {
                        face.child(ring(focus_outline(&t), radius, px(0.0)))
                    })
                    .on_click(move |_, window, cx| {
                        let next = turned(&open, &value, multiple);
                        if !held {
                            own.update(cx, |own, cx| {
                                own.clone_from(&next);
                                cx.notify();
                            });
                        }
                        if let Some(change) = &change {
                            change(&next, window, cx);
                        }
                    })
                    .into_any_element()
            };
            let content = shown.then(|| {
                col()
                    .id((id, "content"))
                    .role(Role::Region)
                    .aria_label(item.title)
                    .w_full()
                    .min_w_0()
                    .pb(t.px(10.0))
                    .text_role(&t, TextRole::Sm)
                    .children(item.children)
            });
            col()
                .w_full()
                .min_w_0()
                .when(nth < last, |section| section.border_b_1().border_color(edge))
                .child(head)
                .children(content)
        });
        let items: Vec<_> = items.collect();
        col().id(self.id.clone()).w_full().min_w_0().children(items)
    }
}

/// The room and the words of a header.
fn padded(head: gpui::Stateful<gpui::Div>, t: &crate::Tokens) -> gpui::Stateful<gpui::Div> {
    head.relative()
        .flex()
        .items_center()
        .w_full()
        .min_w_0()
        // the web has an edge of 1px here that never shows
        .py(t.px(10.0) + px(1.0))
        .when(t.phone, |head| head.min_h(t.length("spacing-finger")))
        .text_role(t, TextRole::Sm)
        .weight(t, Weight::Medium)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_opens_one_section_or_adds_it() {
        let press = |open: &[&'static str], value: &'static str, multiple| {
            let open: Vec<SharedString> = open.iter().map(|one| SharedString::from(*one)).collect();
            turned(&open, &value.into(), multiple)
        };
        assert_eq!(press(&[], "fetch", false), ["fetch"]);
        assert_eq!(press(&["fetch"], "upload", false), ["upload"]);
        assert_eq!(press(&["fetch"], "fetch", false), Vec::<SharedString>::new());
        assert_eq!(press(&["fetch"], "upload", true), ["fetch", "upload"]);
        assert_eq!(press(&["fetch", "upload"], "fetch", true), ["upload"]);
    }
}
