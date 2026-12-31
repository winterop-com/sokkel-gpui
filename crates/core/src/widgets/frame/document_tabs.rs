//! The open documents of a work area, with one tab each (after sokkel-ui's `DocumentTabs`, which has no spec).

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, KeyDownEvent, MouseButton, Role, SharedString, Window, div, prelude::*, px};

use crate::parts::keep_focus;
use crate::widgets::values::Change;
use crate::{
    Icon, TextExt, TextRole, Tooltip, Weight, dot, focus, icons, phrase, probe, row, scroll_state, tokens, word,
};

/// One open document: a note, a file or a query.
pub struct DocumentTab {
    id: SharedString,
    label: SharedString,
    icon: Option<Icon>,
    dirty: bool,
    title: Option<SharedString>,
}

impl DocumentTab {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            dirty: false,
            title: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Whether the document has unsaved changes. A dot then replaces its close button until the pointer is on it.
    pub fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    /// A longer name that shows on hover, such as the folder and the name.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// The strip of tabs. The current tab has the same background as the content and joins it. The arrows, Home and End
/// move along the strip and show the tab that they come to. If the tabs do not fit, the strip scrolls.
#[derive(IntoElement)]
pub struct DocumentTabs {
    id: ElementId,
    tabs: Vec<DocumentTab>,
    active: Option<SharedString>,
    show: Option<Change<SharedString>>,
    remove: Option<Change<SharedString>>,
    end: Vec<AnyElement>,
}

impl DocumentTabs {
    pub fn new(id: impl Into<ElementId>, tabs: impl IntoIterator<Item = DocumentTab>) -> Self {
        Self {
            id: id.into(),
            tabs: tabs.into_iter().collect(),
            active: None,
            show: None,
            remove: None,
            end: Vec::new(),
        }
    }

    /// The current tab. The app controls it.
    pub fn active(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.active = id.into();
        self
    }

    pub fn on_active_change(mut self, show: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.show = Some(Rc::new(show));
        self
    }

    /// Lets the user close a tab, with its button, a middle click, Delete or Backspace.
    pub fn on_remove(mut self, remove: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }

    /// A control at the end of the strip, which always stays visible.
    pub fn end(mut self, control: impl IntoElement) -> Self {
        self.end.push(control.into_any_element());
        self
    }
}

impl RenderOnce for DocumentTabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let scroll = scroll_state((self.id.clone(), "strip"), window, cx);
        let at = self.tabs.iter().position(|tab| Some(&tab.id) == self.active.as_ref());
        let shown = (self.active.clone(), self.tabs.len());
        let last = window.use_keyed_state((self.id.clone(), "last"), cx, |_, _| None);
        if last.read(cx).as_ref() != Some(&shown) {
            last.update(cx, |last, _| *last = Some(shown));
            if let Some(at) = at {
                scroll.scroll_to_item(at);
            }
        }
        let focuses: Vec<_> = self
            .tabs
            .iter()
            .map(|tab| focus((self.id.clone(), tab.id.clone()), window, cx))
            .collect();
        let around = focus((self.id.clone(), "tabs"), window, cx).handle;
        if let Some(on) = focuses.get(at.unwrap_or(0)) {
            // a closed tab leaves it to the one shown
            keep_focus((self.id.clone(), "kept"), &around, &on.handle, window, cx);
        }
        let ids: Rc<[(SharedString, gpui::FocusHandle)]> = self
            .tabs
            .iter()
            .zip(&focuses)
            .map(|(tab, focus)| (tab.id.clone(), focus.handle.clone()))
            .collect();
        let count = self.tabs.len();
        let (line, quiet, ink) = (
            t.color("border-strong"),
            t.color("muted-foreground"),
            t.color("foreground"),
        );
        let hover = t.color("hover");
        let tabs: Vec<_> = self
            .tabs
            .into_iter()
            .zip(focuses)
            .enumerate()
            .map(|(i, (tab, focus))| {
                let on = Some(i) == at;
                let id = ElementId::from((self.id.clone(), format!("tab-{}", tab.id)));
                let group = SharedString::from(format!("document-tab-{}", tab.id));
                let unsaved = word(cx, "documentTabs.unsaved");
                let name: SharedString = if tab.dirty {
                    format!("{}, {unsaved}", tab.label).into()
                } else {
                    tab.label.clone()
                };
                let keys = {
                    let (ids, show, remove) = (ids.clone(), self.show.clone(), self.remove.clone());
                    move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                        let to = match event.keystroke.key.as_str() {
                            "left" => i.saturating_sub(1),
                            "right" => (i + 1).min(count - 1),
                            "home" => 0,
                            "end" => count - 1,
                            "delete" | "backspace" => {
                                if let Some(remove) = &remove {
                                    cx.stop_propagation();
                                    remove(&ids[i].0, window, cx);
                                }
                                return;
                            }
                            _ => return,
                        };
                        cx.stop_propagation();
                        let (id, handle) = &ids[to];
                        window.focus(handle, cx);
                        if let Some(show) = show.as_ref().filter(|_| to != i) {
                            show(id, window, cx);
                        }
                    }
                };
                let close = self.remove.clone().map(|remove| {
                    let words = phrase(cx, "documentTabs.close", &[("label", (&tab.label).into())]);
                    let id = tab.id.clone();
                    let unseen = tab.dirty || !on;
                    let button = row()
                        .id("close")
                        .role(Role::Button)
                        .aria_label(words.clone())
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .rounded(t.length("radius-sm"))
                        .cursor_pointer()
                        .text_color(quiet)
                        .hover(|b| b.bg(hover).text_color(ink))
                        .when(unseen && !t.phone, |b| {
                            b.opacity(0.0).group_hover(group.clone(), |b| b.opacity(1.0))
                        })
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            remove(&id, window, cx);
                        })
                        .child(icons::X.size(px(14.0)))
                        .child(probe(words));
                    row()
                        .relative()
                        .flex_none()
                        .justify_center()
                        .size(px(20.0))
                        .mr(px(6.0))
                        .when(tab.dirty, |place| {
                            place.child(
                                div()
                                    .group_hover(group.clone(), |mark| mark.opacity(0.0))
                                    .child(dot(px(8.0), ink)),
                            )
                        })
                        .child(button)
                });
                let closes = close.is_some();
                let press = (self.show.clone(), tab.id.clone());
                let middle = self.remove.clone().map(|remove| (remove, tab.id.clone()));
                let label = div()
                    .min_w_0()
                    .truncate()
                    .when(on, |label| label.weight(&t, Weight::Medium))
                    .child(tab.label.clone());
                let face = row()
                    .id(id.clone())
                    .group(group)
                    .role(Role::Tab)
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(count)
                    .when(close.is_some(), |b| b.aria_keyshortcuts("Delete"))
                    // one stop for the strip: the arrows go between its tabs
                    .track_focus(&focus.handle.clone().tab_stop(i == at.unwrap_or(0)))
                    .on_key_down(keys)
                    .relative()
                    .flex_none()
                    .h_full()
                    .max_w(px(224.0))
                    .border_r_1()
                    .border_color(t.color("border"))
                    .cursor_pointer()
                    .text_role(&t, TextRole::Body)
                    .map(|face| {
                        if on {
                            face.bg(t.color("background")).text_color(ink)
                        } else {
                            face.text_color(quiet).hover(|face| face.bg(hover).text_color(ink))
                        }
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(show) = &press.0 {
                            show(&press.1, window, cx);
                        }
                    })
                    .when_some(middle, |face, (remove, id)| {
                        face.on_mouse_up(MouseButton::Middle, move |_, window, cx| remove(&id, window, cx))
                    })
                    .child(
                        row()
                            .flex_1()
                            .min_w_0()
                            .gap(px(6.0))
                            .pl(px(12.0))
                            .pr(px(if closes { 4.0 } else { 12.0 }))
                            .children(tab.icon.map(|icon| icon.size(px(16.0))))
                            .child(label),
                    )
                    .children(close)
                    .when(on, |face| {
                        face.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(2.0))
                                .bg(t.color("primary")),
                        )
                    })
                    .when(focus.visible, |face| {
                        // inside, as the strip clips what stands out of it
                        face.child(
                            div()
                                .absolute()
                                .inset_0()
                                .border(t.length("focus-ring-width"))
                                .border_color(t.color("ring")),
                        )
                    })
                    .child(probe(name));
                match tab.title {
                    Some(title) => Tooltip::new(title)
                        .on(id, focus.visible, face, window, cx)
                        .into_any_element(),
                    None => face.into_any_element(),
                }
            })
            .collect();
        row()
            .id(self.id)
            .relative()
            .flex_none()
            .w_full()
            .min_w_0()
            .h(px(36.0))
            .bg(t.color("sidebar"))
            // the shown tab's ground covers it, so the tab joins the content
            .child(div().absolute().left_0().right_0().bottom_0().h(px(1.0)).bg(line))
            .child(
                row()
                    .id("tabs")
                    .track_focus(&around)
                    .role(Role::TabList)
                    .aria_label(word(cx, "documentTabs.label"))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .children(tabs),
            )
            .when(!self.end.is_empty(), |strip| {
                strip.child(
                    row()
                        .flex_none()
                        .gap(px(4.0))
                        .px(px(6.0))
                        .when(t.phone, |end| end.pr(px(10.0)))
                        .children(self.end),
                )
            })
    }
}
