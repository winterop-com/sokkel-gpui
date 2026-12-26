//! Side panel (sokkel-design `parts/side-panel`): the panel beside a page. Its head aligns with the top bar, and the
//! user drags its inner edge to resize it. [`PanelSection`] is a section with a title, for the content of a tab.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::{GroupLabel, PaneTab, PaneTabs, ResizeEdge, held_size};
use crate::{
    MenuItem, PaintExt, Side, TextExt, TextRole, Weight, col, probe, row, scroll_area, scroll_state, tokens,
    widgets::{button::Click, values::Change},
    word,
};

/// The head of a panel that has one tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SoleTab {
    /// The label of the tab as a title.
    #[default]
    Title,
    Tab,
}

/// Where the shell stands a panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Stands {
    /// Laid out by the app itself.
    #[default]
    Free,
    /// The shell's right column, its toggle over the head's end.
    Column,
    /// Over the page on a narrow window, with no edge to pull.
    Sheet,
    /// Raised from its tabs' strip at a phone's foot: across the window, titled.
    Strip,
}

#[derive(IntoElement)]
pub struct SidePanel {
    pub(crate) id: ElementId,
    pub(crate) tabs: Vec<PaneTab>,
    value: Option<SharedString>,
    default_value: Option<SharedString>,
    change: Option<Change<SharedString>>,
    sole_tab: SoleTab,
    side: Side,
    add: Option<Click>,
    remove: Option<Change<SharedString>>,
    menu: Vec<MenuItem>,
    resizable: bool,
    size: Option<Pixels>,
    default_size: Pixels,
    limits: (Pixels, Pixels),
    sized: Option<Change<Pixels>>,
    pub(super) stands: Stands,
}

impl SidePanel {
    /// The tabs of the panel, each with its content.
    pub fn new(id: impl Into<ElementId>, tabs: impl IntoIterator<Item = PaneTab>) -> Self {
        Self {
            id: id.into(),
            tabs: tabs.into_iter().collect(),
            value: None,
            default_value: None,
            change: None,
            sole_tab: SoleTab::default(),
            side: Side::Right,
            add: None,
            remove: None,
            menu: Vec::new(),
            resizable: true,
            size: None,
            default_size: px(352.0),
            limits: (px(280.0), px(640.0)),
            sized: None,
            stands: Stands::Free,
        }
    }

    /// The current tab, when the app controls it. Without it, the panel controls it itself.
    pub fn value(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.value = id.into();
        self
    }

    /// The current tab at the start. The default is the first one.
    pub fn default_value(mut self, id: impl Into<SharedString>) -> Self {
        self.default_value = Some(id.into());
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    pub fn sole_tab(mut self, sole: SoleTab) -> Self {
        self.sole_tab = sole;
        self
    }

    /// The side of the page: `Right`, which is the default, or `Left`.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn on_add(mut self, add: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }

    /// Called when the user closes a closable tab.
    pub fn on_remove(mut self, remove: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }

    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// The width, when the app controls it. Without it, the panel controls its width itself.
    pub fn size(mut self, size: impl Into<Option<Pixels>>) -> Self {
        self.size = size.into();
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

    /// How wide it stands, and what sets that.
    pub(super) fn width(&self, window: &mut Window, cx: &mut App) -> (Pixels, Change<Pixels>) {
        let id = self.id.clone();
        held_size(
            id,
            self.size,
            self.default_size,
            self.limits,
            self.sized.clone(),
            window,
            cx,
        )
    }

    /// Which tab shows, and what shows another: held here so the shell's strip can share it.
    pub(super) fn shown(&self, window: &mut Window, cx: &mut App) -> (usize, Change<SharedString>) {
        let own = window.use_keyed_state((self.id.clone(), "active"), cx, |_, _| self.default_value.clone());
        let wanted = self.value.clone().or_else(|| own.read(cx).clone());
        let at = self
            .tabs
            .iter()
            .position(|tab| Some(&tab.id) == wanted.as_ref())
            .unwrap_or(0);
        let (change, held) = (self.change.clone(), self.value.is_some());
        let choose = move |id: &SharedString, window: &mut Window, cx: &mut App| {
            if !held {
                own.update(cx, |own, cx| {
                    *own = Some(id.clone());
                    cx.notify();
                });
            }
            if let Some(change) = &change {
                change(id, window, cx);
            }
        };
        (at, Rc::new(choose))
    }

    /// Holds its tab and its size where this is called, for the shell draws it in a column or a
    /// sheet of its own scope, and beside a strip that shows the same tab.
    pub(super) fn hold(&mut self, window: &mut Window, cx: &mut App) {
        let (shown, choose) = self.shown(window, cx);
        self.value = self.tabs.get(shown).map(|tab| tab.id.clone());
        self.change = Some(choose);
        // the app's own size without `on_size` stays one that nothing changes
        let (size, set) = self.width(window, cx);
        if self.size.is_none() {
            (self.size, self.sized) = (Some(size), Some(set));
        }
    }
}

impl RenderOnce for SidePanel {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("side-panel.base.{state}.{piece}"));
        let (shown, choose) = self.shown(window, cx);
        let (width, set) = self.width(window, cx);
        let left = self.side == Side::Left;
        let titled =
            self.tabs.len() == 1 && self.sole_tab == SoleTab::Title && self.add.is_none() && self.menu.is_empty();
        let titled = titled || self.stands == Stands::Strip;
        let title = self.tabs.get(shown).map(|tab| tab.label.clone()).unwrap_or_default();
        let active = self.tabs.get(shown).map(|tab| tab.id.clone());
        // each tab keeps its own scroll, also while another shows
        let scrolls: Vec<_> = self
            .tabs
            .iter()
            .map(|tab| ElementId::from((self.id.clone(), tab.id.clone())))
            .collect();
        for scroll in &scrolls {
            scroll_state(scroll.clone(), window, cx);
        }
        let scroll = scrolls.get(shown).cloned().unwrap_or_else(|| self.id.clone());
        // the panel draws the content itself, so its strip holds none
        let mut contents: Vec<_> = self.tabs.iter_mut().map(|tab| tab.content.take()).collect();
        let content = (shown < contents.len()).then(|| contents.swap_remove(shown)).flatten();

        let head = row()
            .flex_none()
            .h(t.length("spacing-shell-top"))
            .gap(px(4.0))
            .pl(px(8.0))
            .pr(px(match self.stands {
                Stands::Column | Stands::Sheet if !left => 48.0,
                _ => 8.0,
            }))
            .border_b_1()
            .when_some(paint("rest", "head").rule, |h, rule| h.border_color(rule))
            .map(|h| {
                if titled {
                    h.child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .min_w_0()
                            .px(px(6.0))
                            .truncate()
                            .text_role(&t, TextRole::Sm)
                            .weight(&t, Weight::Medium)
                            .paint(paint("rest", "title"))
                            .child(title.clone()),
                    )
                } else {
                    let mut strip = PaneTabs::new("tabs", self.tabs)
                        .value(active)
                        .on_change(move |id, window, cx| choose(id, window, cx))
                        .side(self.side)
                        .menu(self.menu);
                    if let Some(add) = self.add {
                        strip = strip.on_add(move |event, window, cx| add(event, window, cx));
                    }
                    if let Some(remove) = self.remove {
                        strip = strip.on_remove(move |id, window, cx| remove(id, window, cx));
                    }
                    strip.bare = true;
                    h.child(strip)
                }
            });
        let edge = (self.resizable
            && matches!(self.stands, Stands::Free | Stands::Column)
            && (self.size.is_none() || self.sized.is_some()))
        .then(|| {
            ResizeEdge::new((self.id.clone(), "edge"), word(cx, "sidePanel.resize"), width)
                .side(if left { Side::Right } else { Side::Left })
                .limits(self.limits.0, self.limits.1)
                .reset(self.default_size)
                .on_change(move |size, window, cx| set(size, window, cx))
        });
        col()
            .id(self.id)
            .role(Role::Complementary)
            .aria_label(title.clone())
            .relative()
            .flex_none()
            .h_full()
            .max_w_full()
            .map(|p| match (self.stands, left) {
                (Stands::Strip, _) => p.w_full(),
                (Stands::Sheet, _) => p.w(width),
                (_, true) => p.w(width).border_r_1(),
                (_, false) => p.w(width).border_l_1(),
            })
            .paint(paint("rest", "panel"))
            .text_color(t.color("sidebar-foreground"))
            .text_role(&t, TextRole::Body)
            .child(probe(format!("{title} panel")))
            .child(head)
            .child(scroll_area(scroll, window, cx, |area| area.children(content)).flex_1())
            .children(edge)
    }
}

/// A block with a title in a panel: a muted heading in capitals with its own actions, above its content.
#[derive(IntoElement)]
pub struct PanelSection {
    title: SharedString,
    actions: Vec<AnyElement>,
    last: bool,
    children: Vec<AnyElement>,
}

impl PanelSection {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            actions: Vec::new(),
            last: false,
            children: Vec::new(),
        }
    }

    /// A small button at the end of the heading, for the full section.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The last section of its panel, which has no line below it.
    pub fn last(mut self, last: bool) -> Self {
        self.last = last;
        self
    }
}

impl ParentElement for PanelSection {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for PanelSection {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let heading = GroupLabel::new(self.title).heading(3);
        let rule = t.paint("side-panel.base.rest.section").rule;
        col()
            .flex_none()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .when(!self.last, |s| s.border_b_1())
            .when_some(rule, |s, rule| s.border_color(rule))
            .child(if self.actions.is_empty() {
                div().child(heading)
            } else {
                row()
                    .my(px(-4.0))
                    .min_h(px(28.0))
                    .justify_between()
                    .gap(px(8.0))
                    .child(heading)
                    .child(row().flex_none().gap(px(4.0)).children(self.actions))
            })
            .children(self.children)
    }
}
