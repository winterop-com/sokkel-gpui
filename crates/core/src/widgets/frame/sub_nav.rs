//! Sub nav (sokkel-design `parts/sub-nav`): the second column beside the rail, resized by its end
//! edge and folded away by a drag well past its narrowest.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::{Breakpoint, GroupLabel, ResizeEdge, held_size};
use crate::{
    PaintExt, Side, TextExt, TextRole, Tokens, col, focus, row, scroll_area, spoken, tokens, widgets::values::Change,
    word,
};

/// The window's width a column is drawn from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubNavFrom {
    Always,
    /// 768
    Md,
    /// 1024
    #[default]
    Lg,
    /// 1280
    Xl,
}

impl SubNavFrom {
    fn holds(self, t: &Tokens, window: &Window) -> bool {
        let least = match self {
            Self::Always => return true,
            Self::Md => Breakpoint::Md,
            Self::Lg => Breakpoint::Lg,
            Self::Xl => Breakpoint::Xl,
        };
        window.viewport_size().width >= least.width(t)
    }
}

#[derive(IntoElement)]
pub struct SubNav {
    id: ElementId,
    title: Option<SharedString>,
    label: Option<SharedString>,
    search: Option<AnyElement>,
    actions: Vec<AnyElement>,
    from: SubNavFrom,
    size: Option<Pixels>,
    sized: Option<Change<Pixels>>,
    default_size: Pixels,
    limits: (Pixels, Pixels),
    resizable: bool,
    open: Option<bool>,
    default_open: bool,
    opens: Option<Change<bool>>,
    children: Vec<AnyElement>,
}

impl SubNav {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title: None,
            label: None,
            search: None,
            actions: Vec::new(),
            from: SubNavFrom::default(),
            size: None,
            sized: None,
            default_size: px(240.0),
            limits: (px(192.0), px(400.0)),
            resizable: true,
            open: None,
            default_open: true,
            opens: None,
            children: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Its name to a screen reader, where it has no title.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn search(mut self, search: impl IntoElement) -> Self {
        self.search = Some(search.into_any_element());
        self
    }

    /// A control at the top row's end.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The window's width it is drawn from; below it the page reaches the same places another way.
    pub fn from(mut self, from: SubNavFrom) -> Self {
        self.from = from;
        self
    }

    /// Its width, held by the app; without it the column holds its own.
    pub fn size(mut self, size: impl Into<Option<Pixels>>) -> Self {
        self.size = size.into();
        self
    }

    pub fn on_size(mut self, sized: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.sized = Some(Rc::new(sized));
        self
    }

    pub fn default_size(mut self, size: impl Into<Pixels>) -> Self {
        self.default_size = size.into();
        self
    }

    pub fn limits(mut self, least: impl Into<Pixels>, most: impl Into<Pixels>) -> Self {
        self.limits = (least.into(), most.into());
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Open or folded, held by the app; without it the column holds its own.
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// Lets its edge fold it away; the app needs a toggle of its own to bring it back.
    pub fn on_open_change(mut self, opens: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.opens = Some(Rc::new(opens));
        self
    }
}

impl ParentElement for SubNav {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for SubNav {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = t.paint("sub-nav.base.rest.column");
        let changes = self.resizable && (self.size.is_none() || self.sized.is_some());
        let id = self.id.clone();
        let (width, set) = held_size(id, self.size, self.default_size, self.limits, self.sized, window, cx);
        let start = self.default_open;
        let own_open = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| start);
        let open = self.open.unwrap_or(*own_open.read(cx));
        // what it keeps is asked for above, so it is there when the window is wide again
        if !self.from.holds(&t, window) {
            return div().into_any_element();
        }
        let folding = window.use_keyed_state((self.id.clone(), "folding"), cx, |_, _| false);
        let ease = gpui_base::motion::Transition::new(t.duration("motion-base"));
        let share = gpui_base::motion::transition(
            ElementId::from((self.id.clone(), "share")),
            if open { 1.0 } else { 0.0 },
            ease.clone(),
            window,
            cx,
        );
        let faded = gpui_base::motion::transition(
            ElementId::from((self.id.clone(), "faded")),
            if *folding.read(cx) { 0.4 } else { 1.0 },
            ease,
            window,
            cx,
        );

        let folds = self.opens.is_some();
        // what the edge last did, and how often, so the same words are said again
        let said = window.use_keyed_state((self.id.clone(), "said"), cx, |_, _| (SharedString::default(), 0));
        let turn = {
            let (opens, held, said) = (self.opens.clone(), self.open.is_some(), said.clone());
            move |to: bool, window: &mut Window, cx: &mut App| {
                let words = word(cx, if to { "subNav.unfolded" } else { "subNav.folded" });
                said.update(cx, |said, _| *said = (words, said.1 + 1));
                if !held {
                    own_open.update(cx, |open, cx| {
                        *open = to;
                        cx.notify();
                    });
                }
                if let Some(opens) = &opens {
                    opens(&to, window, cx);
                }
            }
        };
        // named here, as the edge itself draws under a name of its own
        let edge_focus = focus((self.id.clone(), "edge"), window, cx).handle;
        let edge = (changes && (open || folds)).then(|| {
            let edge = ResizeEdge::new(
                (self.id.clone(), "edge"),
                word(cx, if open { "subNav.resize" } else { "subNav.show" }),
                width,
            )
            .side(Side::Right)
            .limits(self.limits.0, self.limits.1)
            .reset(self.default_size)
            .on_change(move |size, window, cx| set(size, window, cx))
            .on_folding(move |now, _, cx| {
                let now = *now;
                folding.update(cx, |folding, cx| {
                    *folding = now;
                    cx.notify();
                })
            })
            .focus(edge_focus.clone())
            .collapsed(!open)
            .keyboard_alone(!open);
            if folds {
                edge.on_collapsed_change(move |collapsed, window, cx| turn(!collapsed, window, cx))
            } else {
                edge
            }
        });

        let said_id = (self.id.clone(), "said");
        let name = self.label.or(self.title.clone()).unwrap_or_default();
        let top = self.title.is_some() || self.search.is_some() || !self.actions.is_empty();
        let top = top.then(|| {
            row()
                .flex_none()
                .gap(px(4.0))
                .px(px(12.0))
                .children(self.title.map(|title| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(4.0))
                        .child(GroupLabel::new(title).heading(2))
                }))
                .children(self.search.map(|search| div().flex_1().min_w_0().child(search)))
                .when(!self.actions.is_empty(), |t| {
                    t.child(row().flex_none().gap(px(2.0)).children(self.actions))
                })
        });
        let inside = focus((self.id.clone(), "column"), window, cx).handle;
        if !open && inside.contains_focused(window, cx) {
            match &edge {
                Some(_) => window.focus(&edge_focus, cx),
                None => window.blur(cx),
            }
        }
        // folded it is laid out unseen, so its content is found as it was left
        let column = col()
            .when(share == 0.0, |c| c.invisible())
            .id(self.id.clone())
            .track_focus(&inside)
            .role(Role::Complementary)
            .aria_label(name)
            .flex_none()
            .w(width)
            .h_full()
            .pt(px(12.0))
            .gap(px(12.0))
            .border_r_1()
            .paint(paint)
            .text_role(&t, TextRole::Body)
            .opacity(faded)
            .children(top)
            .child(
                scroll_area((self.id, "content"), window, cx, |area| {
                    area.px(px(8.0)).pb(px(12.0)).children(self.children)
                })
                .flex_1(),
            );
        div()
            .relative()
            .flex_none()
            .h_full()
            .w(width * share)
            .child(div().size_full().overflow_hidden().child(column))
            .children(edge)
            .child(spoken(said_id, said.read(cx).0.clone()).again(said.read(cx).1))
            .into_any_element()
    }
}
