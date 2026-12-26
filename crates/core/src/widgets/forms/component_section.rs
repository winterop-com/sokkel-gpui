//! Component section (sokkel-design `parts/component-section`): one part of a thing in an inspector. Its header folds
//! it, and its checkbox turns it off.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::values::Change;
use crate::{
    Align, Checkbox, ControlSize, Icon, IconButton, Menu, MenuItem, PaintExt, TextExt, TextRole, Weight, col, focus,
    icons, probe, ring, row, tokens, word,
};

#[derive(IntoElement)]
pub struct ComponentSection {
    id: ElementId,
    title: SharedString,
    icon: Option<Icon>,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
    turns_off: bool,
    enabled: Option<bool>,
    default_enabled: bool,
    enabled_change: Option<Change<bool>>,
    menu: Vec<MenuItem>,
    mark: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl ComponentSection {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            open: None,
            default_open: true,
            open_change: None,
            turns_off: false,
            enabled: None,
            default_enabled: true,
            enabled_change: None,
            menu: Vec::new(),
            mark: None,
            children: Vec::new(),
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Whether the section is open, when the app controls it. Without it, the section controls this itself.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }

    /// Adds a checkbox that is checked while the part is on, when the app controls it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.turns_off = true;
        self.enabled = Some(enabled);
        self
    }

    /// Adds a checkbox that the section controls itself.
    pub fn default_enabled(mut self, enabled: bool) -> Self {
        self.turns_off = true;
        self.default_enabled = enabled;
        self
    }

    pub fn on_enabled_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.turns_off = true;
        self.enabled_change = Some(Rc::new(change));
        self
    }

    /// More actions, in the menu of the button at the end of the header.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }
}

impl ComponentSection {
    /// What is wrong with the part itself, beside its title.
    pub(crate) fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }
}

impl ParentElement for ComponentSection {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

/// What turns a value kept in `own` unless the app holds it, and tells the app.
fn turning(own: gpui::Entity<bool>, held: bool, change: Option<Change<bool>>) -> Change<bool> {
    Rc::new(move |to, window, cx| {
        if !held {
            own.update(cx, |own, cx| {
                *own = *to;
                cx.notify();
            });
        }
        if let Some(change) = &change {
            change(to, window, cx);
        }
    })
}

impl RenderOnce for ComponentSection {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("component-section.base.{state}.{piece}"));
        let own_open = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| self.default_open);
        let own_on = window.use_keyed_state((self.id.clone(), "on"), cx, |_, _| self.default_enabled);
        let open = self.open.unwrap_or(*own_open.read(cx));
        let on = !self.turns_off || self.enabled.unwrap_or(*own_on.read(cx));
        let fold = turning(own_open, self.open.is_some(), self.open_change);
        let enable = turning(own_on, self.enabled.is_some(), self.enabled_change);

        let focus = focus((self.id.clone(), "fold"), window, cx);
        let radius = t.radius("sm");
        let outline = paint("focus", "chevron").outline.filter(|_| focus.visible);
        let press = fold.clone();
        let chevron = div()
            .id((self.id.clone(), "fold"))
            .role(Role::Button)
            .aria_label(self.title.clone())
            .aria_expanded(open)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .square(px(20.0))
            .rounded(radius)
            .paint(paint("rest", "chevron"))
            .track_focus(&focus.handle.tab_stop(true))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                press(&!open, window, cx);
            })
            .child(icons::CHEVRON_RIGHT.size(px(14.0)).turn(if open { 90.0 } else { 0.0 }))
            .when_some(outline, |b, outline| b.child(ring(outline, radius, px(0.0))))
            .child(probe(self.title.clone()));
        let tick = self.turns_off.then(|| {
            Checkbox::new((self.id.clone(), "enabled"), word(cx, "componentSection.enabled"))
                .checked(on)
                .on_change(move |on, window, cx| enable(on, window, cx))
        });
        let menu = (!self.menu.is_empty()).then(|| {
            let name = word(cx, "componentSection.menu");
            let button = ElementId::from((self.id.clone(), "more"));
            // the presses on it are its own, not the header's
            div()
                .id((self.id.clone(), "actions"))
                .flex_none()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    Menu::new((self.id.clone(), "menu"), self.menu)
                        .align(Align::End)
                        .min_width(px(192.0))
                        .trigger(move |menu, _, cx| {
                            IconButton::new(button, icons::ELLIPSIS, name)
                                .size(ControlSize::Xs)
                                .menu(menu.is_open(cx))
                                .on_click(menu.toggles())
                        }),
                )
        });
        let mark = self.mark.map(|mark| {
            div()
                .id((self.id.clone(), "marked"))
                .flex_none()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(mark)
        });
        let header = row()
            .id((self.id.clone(), "header"))
            .h(t.density("control"))
            .when(t.phone, |h| h.h(t.length("spacing-finger")))
            .min_w_0()
            .px(px(4.0))
            .gap(px(6.0))
            .paint(paint("rest", "header"))
            .cursor_pointer()
            .on_click(move |_, window, cx| fold(&!open, window, cx))
            .child(chevron)
            .children(tick)
            .children(self.icon.map(|icon| icon.size(px(14.0)).ink(paint("rest", "icon").ink)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::Xs)
                    .weight(&t, Weight::Medium)
                    .paint(paint(if on { "rest" } else { "off" }, "title"))
                    .child(self.title.clone()),
            )
            .children(mark)
            .children(menu);
        col()
            .id(self.id)
            .role(Role::Section)
            .aria_label(self.title)
            .w_full()
            .min_w_0()
            .border_b_1()
            .when_some(paint("rest", "section").rule, |s, rule| s.border_color(rule))
            .child(header)
            .when(open && !self.children.is_empty(), |s| {
                s.child(
                    col()
                        .min_w_0()
                        .px(px(8.0))
                        .pt(px(6.0))
                        .pb(px(8.0))
                        .gap(px(4.0))
                        .when(!on, |b| b.opacity(t.number("disabled-opacity")))
                        .children(self.children),
                )
            })
    }
}
