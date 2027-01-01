//! Top bar (sokkel-design `parts/top-bar`): the thin bar above the content. It has a search field, the trail to the
//! current page, the button that opens the command palette, and the actions of the page.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::{Breakpoint, Crumb, drags_window, key_cap, pressable, shortcut_label, sidebar_button::sidebar_button};
use crate::{
    Outline, PaintExt, TextExt, TextRole, TextSpec, Tokens, Tooltip, Weight, code_width, focus_outline, icons, probe,
    ring, row, tokens, widgets::button::Click, widgets::data::fitted, widgets::values::Change, word,
};

/// The last item of a trail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrailEnds {
    /// The current page. On a phone, only this item shows.
    #[default]
    Current,
    /// The page above the current one. Every item is a link up, and on a phone, the last one is the back link.
    Ancestor,
}

/// The space between two crumbs, and before a chevron.
const APART: f32 = 4.0;
/// A chevron and the space before it.
const CHEVRON: f32 = 14.0 + APART;
/// The words of a long place above: a letter or two.
const LEAST: f32 = 24.0;
/// The room that the last crumb keeps, or its own width if that is less.
const LAST: f32 = 96.0;

/// The first crumb that has a place in `room`: `least` is the smallest width of each. The last one always has a place.
fn first_shown(least: &[f32], room: f32) -> usize {
    let mut taken = -APART;
    let fits = least.iter().rev().take_while(|width| {
        taken += *width + APART;
        taken <= room
    });
    least.len().saturating_sub(fits.count().max(1))
}

/// The crumbs, drawn for the room that is left. The places above the last one give way first, down to a letter or two,
/// but a short one stays whole. When there is no room for that, the first ones are not drawn.
fn trail(crumbs: Vec<Crumb>, ends: TrailEnds, drags: bool, t: &Tokens, window: &Window) -> impl IntoElement {
    let last = crumbs.len().saturating_sub(1);
    let is_current = move |i: usize| i == last && ends == TrailEnds::Current;
    let spec = t.role(TextRole::Body);
    let phone = t.phone;
    // the width of each crumb with its chevron: its own, and the least one
    let widths: Vec<(f32, f32)> = crumbs
        .iter()
        .enumerate()
        .map(|(i, crumb)| {
            let words = if crumb.code {
                code_width(&crumb.label, TextRole::Body, t, window)
            } else if is_current(i) {
                let weight = t.weight(Weight::Medium);
                TextSpec { weight, ..spec }.width(&crumb.label, t, window)
            } else {
                spec.width(&crumb.label, t, window)
            };
            let words = f32::from(words);
            let more = if is_current(i) { 0.0 } else { CHEVRON };
            let least = match (i == last, is_short(crumb)) {
                (true, _) => words.min(LAST),
                (false, true) => words,
                (false, false) => words.min(LEAST),
            };
            (words + more, least + more)
        })
        .collect();
    let shown = if phone { &widths[last..] } else { &widths[..] };
    let natural = shown.iter().map(|(own, _)| own + APART).sum::<f32>() - APART;
    fitted(
        move |_, _| px(spec.line_height),
        move |size, window, cx| {
            let t = tokens(window, cx);
            let least: Vec<f32> = widths.iter().map(|(_, least)| *least).collect();
            let first = if phone {
                last
            } else {
                first_shown(&least, f32::from(size.width))
            };
            let crumbs: Vec<AnyElement> = crumbs
                .into_iter()
                .enumerate()
                .skip(first)
                .map(|(i, crumb)| {
                    let paint = |state: &str, piece: &str| t.paint(&format!("top-bar.base.{state}.{piece}"));
                    let (current, short) = (is_current(i), is_short(&crumb));
                    let words = div()
                        .min_w_0()
                        .truncate()
                        .when(crumb.code, |w| w.code_role(&t, TextRole::Body))
                        .child(crumb.label.clone());
                    let face = match crumb.go.filter(|_| !current) {
                        Some(go) => {
                            let (face, focus) = pressable(("crumb", i), crumb.label, window, cx);
                            face.role(Role::Link)
                                .paint(paint("rest", "crumb"))
                                .hover(|f| f.paint(paint("hover", "crumb")))
                                .when(focus.visible, |f| {
                                    f.child(ring(focus_outline(&t), t.length("radius-sm"), px(0.0)))
                                })
                                .on_click(move |event, window, cx| go(event, window, cx))
                        }
                        None => div()
                            .id(("crumb", i))
                            .paint(paint(if current { "current" } else { "rest" }, "crumb"))
                            .when(current, |f| {
                                f.role(Role::Link)
                                    .aria_label(crumb.label.clone())
                                    .aria_selected(true)
                                    .weight(&t, Weight::Medium)
                                    .child(probe(format!("{} page", crumb.label)))
                            }),
                    };
                    let back = i == last && ends == TrailEnds::Ancestor && phone;
                    row()
                        .map(|c| match (i == last, short) {
                            (true, _) => c.min_w_0(),
                            (false, true) => c.flex_none(),
                            (false, false) => c.min_w(px(least[i])).flex_shrink(99_999.0),
                        })
                        .gap(px(APART))
                        .when(back, |c| {
                            c.gap(px(2.0))
                                .child(icons::CHEVRON_LEFT.size(px(16.0)).ink(paint("rest", "backChevron").ink))
                        })
                        .child(face.min_w_0().when(drags, |f| f.occlude()).child(words))
                        .when(!current && !phone, |c| {
                            c.child(icons::CHEVRON_RIGHT.size(px(14.0)).ink(paint("rest", "chevron").ink))
                        })
                        .into_any_element()
                })
                .collect();
            row()
                .size_full()
                .gap(px(APART))
                .text_role(&t, TextRole::Body)
                .children(crumbs)
        },
    )
    .natural(px(natural))
}

/// Whether the words of a crumb stay whole while the others give way.
fn is_short(crumb: &Crumb) -> bool {
    crumb.label.chars().count() < 7
}

#[derive(IntoElement)]
pub struct TopBar {
    id: ElementId,
    pub(super) trail: Vec<Crumb>,
    pub(super) ends: TrailEnds,
    mark: Option<AnyElement>,
    search: Option<AnyElement>,
    actions: Vec<AnyElement>,
    center: Vec<AnyElement>,
    palette: bool,
    open: Option<Click>,
    keys: Option<SharedString>,
    /// Whether the sidebar is open, and what shows and hides it.
    sidebar: Option<(bool, Change<bool>)>,
    /// The shell's: opens its rail as a drawer.
    pub(super) menu: Option<Click>,
    /// The shell's palette, where the app gives no opener of its own.
    pub(super) shell_palette: Option<Click>,
    /// Room at the end for a panel's toggle.
    pub(super) toggled: bool,
    pub(super) start: gpui::Pixels,
    /// The window has no title bar of its own and is moved by this one.
    pub(super) drags: bool,
}

impl TopBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            trail: Vec::new(),
            ends: TrailEnds::default(),
            mark: None,
            search: None,
            actions: Vec::new(),
            center: Vec::new(),
            palette: true,
            open: None,
            keys: None,
            sidebar: None,
            menu: None,
            shell_palette: None,
            toggled: false,
            start: px(12.0),
            drags: false,
        }
    }

    /// The places down to the current page. In a shell, a page sets its own trail.
    pub fn trail(mut self, trail: impl IntoIterator<Item = Crumb>) -> Self {
        self.trail = trail.into_iter().collect();
        self
    }

    pub fn trail_ends(mut self, ends: TrailEnds) -> Self {
        self.ends = ends;
        self
    }

    /// The sidebar button, for a frame without a rail, such as an editor whose sidebar is its left pane. It is at the
    /// start of the bar, at the same place as the button of a rail, and Mod+B presses it. A shortcut of the app for
    /// these keys replaces that. The function gets whether the sidebar is to be open. With no value for `open`, as for a
    /// pane without panels, there is no button. It is also not there below 768.
    pub fn sidebar(
        mut self,
        open: impl Into<Option<bool>>,
        change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.sidebar = open.into().map(|open| (open, Rc::new(change) as Change<bool>));
        self
    }

    /// The mark of the app, for a page without a shell. An app with a shell and an editor do not show it.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    /// The app's search, such as a `SearchField`.
    pub fn search(mut self, search: impl IntoElement) -> Self {
        self.search = Some(search.into_any_element());
        self
    }

    /// Adds one of the page's actions, at the end of the bar.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// A control in the center of the bar. On a phone, it has a row of its own below the other content.
    pub fn center(mut self, control: impl IntoElement) -> Self {
        self.center.push(control.into_any_element());
        self
    }

    /// Whether the button that opens the command palette shows.
    pub fn palette(mut self, palette: bool) -> Self {
        self.palette = palette;
        self
    }

    /// Opens the app's own palette. A shell opens its own palette without this.
    pub fn on_search(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// The keys that open the palette, shown in its button.
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys = Some(keys.into());
        self
    }
}

/// The frame's focus look; inside a finger square of a phone's bar, which has no room around it.
fn frame_ring(t: &Tokens) -> Outline {
    let outline = focus_outline(t);
    if t.phone {
        Outline {
            offset: -(outline.offset + outline.width),
            ..outline
        }
    } else {
        outline
    }
}

impl RenderOnce for TopBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // what it keeps is its own, beside another of its kind
        window.with_id(self.id.clone(), |window| self.draw(window, cx))
    }
}

impl TopBar {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("top-bar.base.{state}.{piece}"));
        let radius = t.length("radius-md");
        let square = if t.phone {
            t.length("spacing-finger")
        } else {
            t.density("control")
        };

        let menu = self.menu.map(|menu| {
            let name = word(cx, "shell.menu");
            let (face, focus) = pressable("menu", name, window, cx);
            face.flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(square)
                .when(self.drags, |b| b.occlude())
                .rounded(radius)
                .paint(paint("rest", "menu"))
                .hover(|b| b.paint(paint("hover", "menu")))
                .child(icons::MENU.size(px(16.0)))
                .when(focus.visible, |b| b.child(ring(frame_ring(&t), radius, px(0.0))))
                .on_click(move |event, window, cx| menu(event, window, cx))
        });
        let sidebar = self.sidebar.filter(|_| !t.phone).map(|(open, change)| {
            let name = word(
                cx,
                if open {
                    "topBar.hideSidebar"
                } else {
                    "topBar.showSidebar"
                },
            );
            sidebar_button(
                open,
                name,
                Rc::new(move |window, cx| change(&!open, window, cx)),
                window,
                cx,
            )
        });
        let mark = self.mark.map(|mark| {
            row()
                .flex_none()
                .justify_center()
                .size(px(28.0))
                .rounded(radius)
                .text_role(&t, TextRole::Action)
                .paint(paint("rest", "mark"))
                .child(mark)
        });

        let opens = self.open.or(self.shell_palette.clone()).filter(|_| self.palette);
        let has_field = self.search.is_some();
        // on a phone the search gives way to the palette's button
        let field = self.search.filter(|_| !t.phone || opens.is_none()).map(|field| {
            let wide = window.viewport_size().width >= Breakpoint::Lg.width(&t);
            div()
                .when(self.drags, |f| f.occlude())
                .w(px(if wide { 256.0 } else { 224.0 }))
                .min_w_0()
                .flex_shrink_1()
                .child(field)
        });

        let trail = (!self.trail.is_empty()).then(|| {
            row()
                .id("trail")
                .role(Role::Navigation)
                .aria_label(word(cx, "topBar.trail"))
                .min_w_0()
                .text_role(&t, TextRole::Body)
                .child(trail(self.trail, self.ends, self.drags, &t, window))
        });

        let in_shell = self.shell_palette.is_some();
        let keys = self.keys.or_else(|| in_shell.then(|| shortcut_label("mod-k", cx)));
        let palette = opens.map(|open| {
            let name = word(cx, if has_field { "topBar.palette" } else { "topBar.search" });
            let (face, focus) = pressable("palette", name.clone(), window, cx);
            let corner = t.radius("control");
            let face = face
                .flex()
                .flex_none()
                .items_center()
                .when(self.drags, |b| b.occlude())
                .gap(px(8.0))
                .rounded(corner)
                .border_1()
                .text_role(&t, TextRole::Body)
                .on_click(move |event, window, cx| open(event, window, cx));
            let glass = icons::SEARCH.size(px(16.0));
            let face = if t.phone {
                face.size(square)
                    .justify_center()
                    .paint(paint("phone", "palette"))
                    .child(glass)
            } else {
                let face = face
                    .h(square)
                    .paint(paint("rest", "palette"))
                    .hover(|b| b.paint(paint("hover", "palette")));
                if has_field {
                    face.px(px(8.0)).child(match &keys {
                        Some(keys) => div().code_role(&t, TextRole::Xs).child(keys.clone()).into_any_element(),
                        None => glass.into_any_element(),
                    })
                } else {
                    face.w(px(224.0))
                        .px(px(10.0))
                        .child(glass)
                        .child(div().flex_1().child(name.clone()))
                        .children(keys.clone().map(|keys| key_cap(keys, paint("rest", "keys"), &t)))
                }
            };
            let face = face.when(focus.visible, |b| b.child(ring(frame_ring(&t), corner, px(1.0))));
            if has_field {
                Tooltip::new(name)
                    .on("palette", focus.visible, face, window, cx)
                    .into_any_element()
            } else {
                face.into_any_element()
            }
        });
        let actions = (!self.actions.is_empty()).then(|| {
            row()
                .flex_none()
                .when(self.drags, |a| a.occlude())
                .gap(px(6.0))
                .children(self.actions)
        });

        let start = row()
            .min_w_0()
            .flex_1()
            .gap(px(12.0))
            .children(mark)
            .children(field)
            .children(trail);
        let end = row().flex_none().gap(px(12.0)).children(palette).children(actions);
        let bar = paint("rest", "bar");
        let tall = t.length("spacing-shell-top");
        let frame = div();
        let frame = if self.drags {
            drags_window(frame, window, cx)
        } else {
            frame
        };
        let frame = frame
            .id(self.id)
            .role(Role::Banner)
            .flex_none()
            .w_full()
            .border_b_1()
            .paint(bar)
            .when_some(bar.rule, |b, rule| b.border_color(rule))
            .pl(self.start)
            .pr(px(if self.toggled { 48.0 } else { 12.0 }));
        let middle = (!self.center.is_empty()).then(|| {
            row()
                .flex_none()
                .when(self.drags, |c| c.occlude())
                .justify_center()
                .gap(px(6.0))
                .children(self.center)
        });
        match middle {
            None => frame
                .h(tall)
                .flex()
                .items_center()
                .gap(px(8.0))
                .children(menu)
                .children(sidebar)
                .child(row().flex_1().min_w_0().gap(px(12.0)).child(start).child(end)),
            Some(middle) if t.phone => frame
                .min_h(tall)
                .py(px(4.0))
                .child(row().w_full().gap(px(8.0)).children(menu).child(start).child(end))
                .child(middle.pt(px(4.0))),
            // the outer two share the room, so the middle stands in the bar's
            Some(middle) => frame
                .h(tall)
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    row()
                        .flex_1()
                        .flex_basis(px(0.0))
                        .min_w_0()
                        .gap(px(8.0))
                        .children(menu)
                        .children(sidebar)
                        .child(start),
                )
                .child(middle)
                .child(row().flex_1().flex_basis(px(0.0)).min_w_0().justify_end().child(end)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_crumbs_go_when_the_room_is_too_small() {
        let least = [42.0, 40.0, 60.0];
        assert_eq!(first_shown(&least, 150.0), 0);
        assert_eq!(first_shown(&least, 149.0), 1);
        assert_eq!(first_shown(&least, 104.0), 1);
        assert_eq!(first_shown(&least, 103.0), 2);
        assert_eq!(first_shown(&least, 10.0), 2);
        assert_eq!(first_shown(&[80.0], 0.0), 0);
    }
}
