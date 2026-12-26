//! Tabs (sokkel-ui's `tabs` in its line look): the views of one list or page, with a line below the name of the current
//! one.

use std::rc::Rc;

use gpui::{App, ElementId, KeyDownEvent, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::pane_tabs::tab_reached;
use crate::widgets::values::Change;
use crate::{Icon, TextExt, TextRole, Weight, focus, focus_outline, probe, ring, row, scroll_state, tokens};

/// The strip of tabs. The app draws the content of the current tab below it. The strip is one stop for the Tab key. The
/// arrows, Home and End move between the tabs, and Enter or a press shows one. If the container is too narrow, the
/// strip scrolls sideways, and the current tab stays in view.
#[derive(IntoElement)]
pub struct Tabs {
    id: ElementId,
    label: SharedString,
    tabs: Vec<(SharedString, SharedString)>,
    value: SharedString,
    change: Option<Change<SharedString>>,
    icons: Vec<(SharedString, Icon)>,
    header: Option<Pixels>,
}

impl Tabs {
    /// Each item of `tabs` is a value and its words.
    pub fn new<V: Into<SharedString>, W: Into<SharedString>>(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        tabs: impl IntoIterator<Item = (V, W)>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tabs: tabs.into_iter().map(|(v, w)| (v.into(), w.into())).collect(),
            value: value.into(),
            change: None,
            icons: Vec::new(),
            header: None,
        }
    }

    /// An icon before the words of the tab with this value.
    pub fn icon(mut self, value: impl Into<SharedString>, icon: Icon) -> Self {
        self.icons.push((value.into(), icon));
        self
    }

    /// Under a head whose content stands this far in: larger words, more room and the head's line.
    pub(crate) fn under_header(mut self, inset: Pixels) -> Self {
        self.header = Some(inset);
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let area = scroll_state(self.id.clone(), window, cx);
        let shown = self.tabs.iter().position(|(value, _)| *value == self.value);
        let kept = window.use_keyed_state((self.id.clone(), "shown"), cx, |_, _| None);
        if *kept.read(cx) != shown {
            kept.update(cx, |kept, _| *kept = shown);
            if let Some(shown) = shown {
                area.scroll_to_item(shown);
            }
        }
        let focuses: Vec<_> = self
            .tabs
            .iter()
            .map(|(value, _)| focus((self.id.clone(), value.clone()), window, cx))
            .collect();
        let handles: Rc<[_]> = focuses.iter().map(|focus| focus.handle.clone()).collect();
        let quiet = match t.dark {
            true => t.color("muted-foreground"),
            false => t.color("foreground").opacity(0.6),
        };
        let height = if t.phone {
            t.length("spacing-finger")
        } else if self.header.is_some() {
            px(36.0)
        } else {
            t.density("control")
        };
        let (role, pad) = match self.header {
            Some(_) => (TextRole::Sm, px(8.0)),
            None => (TextRole::Xs, px(6.0)),
        };
        let icons = self.icons;
        let count = self.tabs.len();
        let tabs = self
            .tabs
            .into_iter()
            .zip(focuses)
            .enumerate()
            .map(|(at, ((value, words), focus))| {
                let on = Some(at) == shown;
                let icon = icons.iter().find(|(tab, _)| *tab == value).map(|(_, icon)| *icon);
                let handles = handles.clone();
                // Enter and Space are gpui's own click
                let keys = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                    if let Some(to) = tab_reached(&event.keystroke.key, at, count) {
                        cx.stop_propagation();
                        window.focus(&handles[to], cx);
                    }
                };
                let line = div().absolute().bottom_0().left_0().right_0().h(px(2.0));
                row()
                    .id(("tab", at))
                    .role(Role::Tab)
                    .aria_label(words.clone())
                    .aria_selected(on)
                    .aria_position_in_set(at + 1)
                    .aria_size_of_set(count)
                    .track_focus(&focus.handle.clone().tab_stop(on || (shown.is_none() && at == 0)))
                    .on_key_down(keys)
                    .relative()
                    .flex_none()
                    .h_full()
                    .gap(px(6.0))
                    .px(pad)
                    .text_role(&t, role)
                    .weight(&t, Weight::Medium)
                    .whitespace_nowrap()
                    .text_color(if on { t.color("foreground") } else { quiet })
                    .cursor_pointer()
                    .hover(|tab| tab.text_color(t.color("foreground")))
                    .when_some(self.change.clone(), |tab, change| {
                        tab.on_click(move |_, window, cx| change(&value, window, cx))
                    })
                    .children(icon.map(|icon| icon.size(px(16.0))))
                    .child(words.clone())
                    .when(on, |tab| tab.child(line.bg(t.color("foreground"))))
                    .when(focus.visible, |tab| {
                        let around = div().absolute().inset(px(4.0));
                        tab.child(around.child(ring(focus_outline(&t), t.length("radius-md"), px(0.0))))
                    })
                    .child(probe(words))
            });
        row()
            .id(self.id)
            .role(Role::TabList)
            .aria_label(self.label)
            .flex_none()
            .w_full()
            .min_w_0()
            .h(height)
            .gap(px(4.0))
            .px(self.header.unwrap_or(px(3.0)))
            .overflow_x_scroll()
            .track_scroll(&area)
            .children(tabs)
    }
}
