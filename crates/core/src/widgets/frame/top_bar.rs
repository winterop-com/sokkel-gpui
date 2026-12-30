//! Top bar (sokkel-design `parts/top-bar`): the thin bar above the content. It has a search field, the trail to the
//! current page, the button that opens the command palette, and the actions of the page.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::{Breakpoint, Crumb, drags_window, key_cap, pressable, shortcut_label};
use crate::{
    Outline, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, focus_outline, icons, ring, row, tokens,
    widgets::button::Click, word,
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

    /// The mark of the app, where no rail shows it.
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

        let last = self.trail.len().saturating_sub(1);
        let ends = self.ends;
        let trail = (!self.trail.is_empty()).then(|| {
            let crumbs: Vec<AnyElement> = self
                .trail
                .into_iter()
                .enumerate()
                .filter(|(i, _)| !t.phone || *i == last)
                .map(|(i, crumb)| {
                    let short = crumb.label.chars().count() < 7;
                    let current = i == last && ends == TrailEnds::Current;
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
                                    .aria_label(crumb.label)
                                    .aria_selected(true)
                                    .weight(&t, Weight::Medium)
                            }),
                    };
                    let back = i == last && ends == TrailEnds::Ancestor && t.phone;
                    // the places above give way first, down to a letter or two, but a short one stays whole
                    row()
                        .map(|c| match (i == last, short) {
                            (true, _) => c.min_w_0(),
                            (false, true) => c.flex_none(),
                            (false, false) => c.min_w(px(42.0)).flex_shrink(99_999.0),
                        })
                        .gap(px(4.0))
                        .when(back, |c| {
                            c.gap(px(2.0))
                                .child(icons::CHEVRON_LEFT.size(px(16.0)).ink(paint("rest", "backChevron").ink))
                        })
                        .child(face.min_w_0().when(self.drags, |f| f.occlude()).child(words))
                        .when(!current && !t.phone, |c| {
                            c.child(icons::CHEVRON_RIGHT.size(px(14.0)).ink(paint("rest", "chevron").ink))
                        })
                        .into_any_element()
                })
                .collect();
            row()
                .id("trail")
                .role(Role::Navigation)
                .aria_label(word(cx, "topBar.trail"))
                .min_w_0()
                .gap(px(4.0))
                .text_role(&t, TextRole::Body)
                .children(crumbs)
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
                        .child(start),
                )
                .child(middle)
                .child(row().flex_1().flex_basis(px(0.0)).min_w_0().justify_end().child(end)),
        }
    }
}
