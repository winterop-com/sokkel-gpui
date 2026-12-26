//! Inspector (sokkel-ui `Inspector`): the panel beside a list that shows the chosen row.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::{ResizeEdge, resize_edge::held_size};
use crate::{
    Align, ControlSize, CopyButton, IconButton, Menu, MenuItem, Side, TextExt, TextRole, Weight, col, icons, probe,
    row, scroll_area, tokens, widgets::values::Change, word,
};

type Close = Rc<dyn Fn(&mut Window, &mut App)>;

/// The panel. Its header names the thing, with its code to copy, its state and its actions. Below the header is a body
/// that scrolls. The panel is as high as its container, and the user can drag its left edge.
#[derive(IntoElement)]
pub struct Inspector {
    id: ElementId,
    title: SharedString,
    code: Option<SharedString>,
    status: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    menu: Vec<MenuItem>,
    size: Option<Pixels>,
    default_size: Pixels,
    limits: (Pixels, Pixels),
    sized: Option<Change<Pixels>>,
    single_line: bool,
    full: bool,
    close: Option<Close>,
    children: Vec<AnyElement>,
}

impl Inspector {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            code: None,
            status: Vec::new(),
            actions: Vec::new(),
            menu: Vec::new(),
            size: None,
            default_size: px(360.0),
            limits: (px(320.0), px(480.0)),
            sized: None,
            single_line: false,
            full: false,
            close: None,
            children: Vec::new(),
        }
    }

    /// The code of the thing below its title, with a button that copies it.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// An element below the title, such as the chip of a state and the step where it stopped.
    pub fn status(mut self, status: impl IntoElement) -> Self {
        self.status.push(status.into_any_element());
        self
    }

    /// A button for an action on the thing.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The menu of the more button in the header.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// The width, when the app controls it with [`Inspector::on_size`]. Without it, the inspector controls its width
    /// itself.
    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = Some(size.into());
        self
    }

    pub fn on_size(mut self, sized: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.sized = Some(Rc::new(sized));
        self
    }

    /// The width at the start, and after a reset.
    pub fn default_size(mut self, size: impl Into<Pixels>) -> Self {
        self.default_size = size.into();
        self
    }

    pub fn limits(mut self, least: impl Into<Pixels>, most: impl Into<Pixels>) -> Self {
        self.limits = (least.into(), most.into());
        self
    }

    /// As wide as its container, without an edge to drag. Use it where the inspector is below its list.
    pub fn full(mut self, full: bool) -> Self {
        self.full = full;
        self
    }

    /// Cuts a long title to one line. Without it, the title wraps.
    pub fn single_line(mut self) -> Self {
        self.single_line = true;
        self
    }

    pub fn on_close(mut self, close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl ParentElement for Inspector {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for Inspector {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let fixed = self.full || (self.size.is_some() && self.sized.is_none());
        let (width, set) = held_size(
            self.id.clone(),
            self.size,
            self.default_size,
            self.limits,
            self.sized,
            window,
            cx,
        );
        let edge = (!fixed).then(|| {
            ResizeEdge::new((self.id.clone(), "edge"), word(cx, "inspector.resize"), width)
                .side(Side::Left)
                .limits(self.limits.0, self.limits.1)
                .reset(self.default_size)
                .on_change(move |size, window, cx| set(size, window, cx))
        });
        let (pad, gap) = (t.density("inspector-pad"), t.density("inspector-gap"));
        let muted = t.color("muted-foreground");
        let code = self.code.map(|code| {
            row()
                .min_w_0()
                .gap(px(4.0))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .code_role(&t, TextRole::Xs)
                        .text_color(muted)
                        .child(code.clone()),
                )
                .child(
                    CopyButton::new("copy", code)
                        .size(ControlSize::Xs)
                        .words(word(cx, "inspector.copy"), word(cx, "inspector.copied")),
                )
        });
        let menu = (!self.menu.is_empty()).then(|| {
            Menu::new("menu", self.menu)
                .align(Align::End)
                .min_width(px(176.0))
                .trigger(|menu, _, cx| {
                    IconButton::new("menu", icons::ELLIPSIS, word(cx, "inspector.menu"))
                        .menu(menu.is_open(cx))
                        .on_click(menu.toggles())
                })
        });
        let close = self.close.map(|close| {
            IconButton::new("close", icons::X, word(cx, "inspector.close"))
                .on_click(move |_, window, cx| close(window, cx))
        });
        let name = col()
            .flex_1()
            .min_w_0()
            .gap(px(2.0))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(2)
                    .text_role(&t, TextRole::DetailTitle)
                    .when(self.single_line, |el| el.truncate())
                    .child(self.title.clone()),
            )
            .children(code);
        let head = col()
            .flex_none()
            .gap(px(12.0))
            .p(pad)
            .border_b_1()
            .border_color(t.color("border"))
            .child(
                row()
                    .items_start()
                    .gap(px(8.0))
                    .child(name)
                    .children(menu)
                    .children(close),
            )
            .when(!self.status.is_empty(), |head| {
                head.child(
                    row()
                        .flex_wrap()
                        .gap(px(8.0))
                        .text_role(&t, TextRole::Xs)
                        .text_color(muted)
                        .children(self.status),
                )
            })
            .when(!self.actions.is_empty(), |head| {
                head.child(row().flex_wrap().gap(px(8.0)).children(self.actions))
            });
        let body = scroll_area((self.id.clone(), "body"), window, cx, |area| {
            area.p(pad).gap(gap).children(self.children)
        });
        col()
            .id(self.id)
            .role(Role::Complementary)
            .aria_label(self.title.clone())
            .relative()
            .flex_none()
            .min_h_0()
            .max_w_full()
            .map(|el| if self.full { el.w_full() } else { el.h_full().w(width) })
            .rounded(t.radius("surface"))
            .border_1()
            .border_color(t.color("border-strong"))
            .bg(t.color("card"))
            .text_role(&t, TextRole::Body)
            .child(probe(format!("{} panel", self.title)))
            .child(head)
            .child(body.flex_1())
            .children(edge)
    }
}

/// One section of an inspector: a small heading above its content.
#[derive(IntoElement)]
pub struct InspectorSection {
    title: SharedString,
    children: Vec<AnyElement>,
}

impl InspectorSection {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            children: Vec::new(),
        }
    }
}

impl ParentElement for InspectorSection {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for InspectorSection {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        col()
            .flex_none()
            .gap(px(12.0))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(3)
                    .text_role(&t, TextRole::Xs)
                    .weight(&t, Weight::Semibold)
                    .child(self.title),
            )
            .children(self.children)
    }
}
