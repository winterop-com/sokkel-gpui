//! The common code of the dashboard panels. It has their options, the states in place of the
//! content, the tools in the head, and the window of an expanded panel.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, Pixels, SharedString, Stateful, Window, div, prelude::*, px,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Align, Button, ControlSize, Dialog, DialogWidth, Icon, Menu, MenuItem, Paint, PaintExt, Problem, TextExt, TextRole,
    Tokens, Tooltip, col, icons, ring, row, word,
};

use super::figure::PanelFigure;

pub(crate) type Hears<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// Whether a panel is in a state that it shows. `true` uses the words of the library, and a text
/// gives the app's own words (`.failed("The metrics store did not answer.")`). `false` or `None` is
/// not in this state.
#[derive(Clone, Debug, Default)]
pub struct PanelState(pub(crate) Option<Option<SharedString>>);

impl From<bool> for PanelState {
    fn from(on: bool) -> Self {
        Self(on.then_some(None))
    }
}

impl From<&'static str> for PanelState {
    fn from(words: &'static str) -> Self {
        Self(Some(Some(words.into())))
    }
}

impl From<String> for PanelState {
    fn from(words: String) -> Self {
        Self(Some(Some(words.into())))
    }
}

impl From<SharedString> for PanelState {
    fn from(words: SharedString) -> Self {
        Self(Some(Some(words)))
    }
}

impl From<Option<SharedString>> for PanelState {
    fn from(words: Option<SharedString>) -> Self {
        Self(words.map(Some))
    }
}

/// The space between a subtitle and the figure after it. It is wider than the 8 between a title and its subtitle.
/// Without it, "today" and "81 runs" read as one phrase.
pub(crate) const AFTER_SUBTITLE: f32 = 16.0;

/// The options every panel takes.
#[derive(Default)]
pub(crate) struct Frame {
    pub title: SharedString,
    pub subtitle: Option<SharedString>,
    pub figure: Option<PanelFigure>,
    pub info: Option<SharedString>,
    pub actions: Vec<AnyElement>,
    pub menu: Vec<MenuItem>,
    pub expandable: bool,
    pub expanded: Option<bool>,
    pub on_expanded: Option<Hears<bool>>,
    pub loading: bool,
    /// Nothing to show, said in the app's words where it has some.
    pub empty: Option<Option<SharedString>>,
    pub failed: Option<Option<SharedString>>,
    pub technical: Option<SharedString>,
    pub retry: Option<Hears<ClickEvent>>,
    /// The figures fell behind, and since when.
    pub stale: Option<Option<SharedString>>,
}

/// The shared options as builder methods, on a panel that holds a [`Frame`] in `frame`.
macro_rules! frame_options {
    () => {
        /// The muted text beside the title, such as the time range.
        pub fn subtitle(mut self, words: impl Into<gpui::SharedString>) -> Self {
            self.frame.subtitle = Some(words.into());
            self
        }

        /// A main figure in the head. It moves below the title when the two do not fit on one line.
        pub fn figure(mut self, figure: $crate::PanelFigure) -> Self {
            self.frame.figure = Some(figure);
            self
        }

        /// A control at the end of the head, before the tools of the panel.
        pub fn action(mut self, action: impl gpui::IntoElement) -> Self {
            self.frame.actions.push(action.into_any_element());
            self
        }

        /// The items of the panel's own menu.
        pub fn menu(mut self, items: impl IntoIterator<Item = sokkel_gpui::MenuItem>) -> Self {
            self.frame.menu.extend(items);
            self
        }

        /// Whether the head has a button that shows the content almost as large as the window.
        pub fn expandable(mut self, expandable: bool) -> Self {
            self.frame.expandable = expandable;
            self
        }

        /// Whether the content is in its window, when the app controls it.
        pub fn expanded(mut self, expanded: bool) -> Self {
            self.frame.expanded = Some(expanded);
            self
        }

        pub fn on_expanded_change(
            mut self,
            change: impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.frame.on_expanded = Some(std::rc::Rc::new(change));
            self
        }

        /// Whether the content loads again. After 300 ms, the content becomes dim below a bar.
        pub fn loading(mut self, loading: bool) -> Self {
            self.frame.loading = loading;
            self
        }

        /// Whether there is nothing to show. The panel shows this in place of the content, in the
        /// words of the app if there are any.
        pub fn empty(mut self, empty: impl Into<$crate::PanelState>) -> Self {
            self.frame.empty = empty.into().0;
            self
        }

        /// Whether the content did not load. The panel shows this in place of the content, in the
        /// words of the app if there are any.
        pub fn failed(mut self, failed: impl Into<$crate::PanelState>) -> Self {
            self.frame.failed = failed.into().0;
            self
        }

        /// The technical message of a failure, in a collapsed section.
        pub fn technical(mut self, message: impl Into<gpui::SharedString>) -> Self {
            self.frame.technical = Some(message.into());
            self
        }

        /// Adds a Retry button below a failure.
        pub fn on_retry(
            mut self,
            retry: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.frame.retry = Some(std::rc::Rc::new(retry));
            self
        }

        /// Whether the figures are old. The content stays, and the head shows that it is old, or
        /// since when, as in `.stale("Updated 12 min ago")`.
        pub fn stale(mut self, stale: impl Into<$crate::PanelState>) -> Self {
            self.frame.stale = stale.into().0;
            self
        }
    };
}
pub(crate) use frame_options;

/// What an arranged grid puts at the end of the head of the panel in it, and whether a panel has
/// drawn it: one with panels of its own inside wears it once.
#[derive(Clone)]
pub(crate) struct Arranged {
    /// Drawn in the ink given, on a panel whose ground is a color of its own.
    pub draw: Rc<dyn Fn(Option<Hsla>, &mut Window, &mut App) -> AnyElement>,
    pub drawn: Rc<Cell<bool>>,
}

pub(crate) fn arranged_tools(ink: Option<Hsla>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let tools = sokkel_gpui::innermost::<Arranged>(cx).filter(|tools| !tools.drawn.replace(true))?;
    Some((tools.draw)(ink, window, cx))
}

/// The grip, the sizes and the remove button of a panel in a [`crate::DashboardArrange`]. Use it in
/// the head of a panel that the app draws itself. It draws nothing outside a `DashboardArrange`.
/// The panels of the library already have these tools.
#[derive(IntoElement)]
pub struct PanelTools;

impl RenderOnce for PanelTools {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        row().flex_none().children(arranged_tools(None, window, cx))
    }
}

/// Whether the panel's content is in its window, and what opens and closes it.
pub(crate) struct Expanded {
    pub open: bool,
    pub set: Hears<bool>,
    height: gpui::Entity<Pixels>,
}

/// Where a panel's content is drawn, and in its window how tall it is there.
pub(crate) type Place = Option<Pixels>;

impl Expanded {
    pub fn of(id: &ElementId, frame: &Frame, window: &mut Window, cx: &mut App) -> Self {
        let own = window.use_keyed_state((id.clone(), "expanded"), cx, |_, _| false);
        let height = window.use_keyed_state((id.clone(), "height"), cx, |_, _| px(96.0));
        let open = frame.expandable && frame.expanded.unwrap_or(*own.read(cx));
        let (held, change) = (frame.expanded.is_some(), frame.on_expanded.clone());
        Self {
            open,
            set: Rc::new(move |open, window, cx| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = *open;
                        cx.notify();
                    });
                }
                if let Some(change) = &change {
                    change(open, window, cx);
                }
            }),
            height,
        }
    }

    /// The content in its place, or there a word that it stands in the window, and the window.
    pub fn body(
        &self,
        id: &ElementId,
        frame: &Frame,
        t: &Tokens,
        body: impl FnOnce(Place, &mut Window, &mut App) -> AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if !self.open {
            let height = self.height.clone();
            let ruler = gpui::canvas(
                move |bounds, _, cx| height.update(cx, |height, _| *height = bounds.size.height),
                |_, _, _, _| {},
            );
            return col()
                .relative()
                .flex_1()
                .min_w_0()
                .child(body(None, window, cx))
                .child(ruler.absolute().inset_0())
                .into_any_element();
        }
        // the window's box is 32 less than the app's, with 16 of padding, its title and a gap in it
        let around = if t.phone { 0.0 } else { 34.0 };
        let title = t.role(TextRole::DetailTitle).line_height + 16.0;
        let subtitle = frame
            .subtitle
            .as_ref()
            .map_or(0.0, |_| t.role(TextRole::Body).line_height + 8.0);
        let room = window.viewport_size().height - px(around + 32.0 + title + subtitle);
        let set = self.set.clone();
        let mut dialog = Dialog::new((id.clone(), "window"), frame.title.clone())
            .width(DialogWidth::Full)
            .on_close(move |_, window, cx| set(&false, window, cx))
            .child(body(Some(room), window, cx));
        if let Some(subtitle) = &frame.subtitle {
            dialog = dialog.description(subtitle.clone());
        }
        col()
            .flex_1()
            .child(
                row()
                    .flex_1()
                    .min_h((*self.height.read(cx)).max(px(96.0)))
                    .justify_center()
                    .px(px(16.0))
                    .rounded(t.radius("surface"))
                    .border_1()
                    .border_dashed()
                    .border_color(t.color("border"))
                    .text_role(t, TextRole::Body)
                    .text_color(t.color("muted-foreground"))
                    .child(word(cx, "windowedPane.away")),
            )
            .child(dialog)
            .into_any_element()
    }
}

/// What failed, the raw message folded away, and Retry.
pub(crate) fn failure(id: &ElementId, frame: &Frame, cx: &mut App) -> impl IntoElement + use<> {
    let words = frame.failed.clone().flatten();
    let title = words.unwrap_or_else(|| word(cx, "panelState.failed"));
    let mut problem = Problem::new((id.clone(), "failure"), title);
    if let Some(message) = &frame.technical {
        problem = problem.technical(message.clone());
    }
    if let Some(retry) = frame.retry.clone() {
        problem = problem.action(
            Button::new((id.clone(), "retry"), word(cx, "panelState.retry"))
                .outline()
                .size(ControlSize::Sm)
                .icon(icons::ROTATE_CW)
                .on_click(move |event, window, cx| retry(event, window, cx)),
        );
    }
    problem
}

/// A clock and since when, in the warning ink.
pub(crate) fn stale_mark(frame: &Frame, t: &Tokens, cx: &App) -> Option<Div> {
    let since = frame.stale.clone().filter(|_| frame.failed.is_none())?;
    let said = since.unwrap_or_else(|| word(cx, "panelState.stale"));
    Some(
        row()
            .min_w_0()
            .gap(px(4.0))
            .text_role(t, TextRole::Help)
            .paint(t.paint("dashboard-panel.base.rest.stale"))
            .child(icons::CLOCK.size(px(12.0)))
            .child(div().min_w_0().truncate().child(said)),
    )
}

/// A head's tools: the square, its icon and whose paints they wear.
#[derive(Clone, Copy)]
pub(crate) struct ToolSize {
    pub side: Pixels,
    pub icon: Pixels,
    pub paints: ToolPaints,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolPaints {
    Panel,
    Stat,
    /// On a stat tile filled in its reading's color.
    Filled,
}

impl ToolPaints {
    fn paint(self, state: &str, t: &Tokens) -> Paint {
        match (self, state) {
            (Self::Panel, _) => t.paint(&format!("dashboard-panel.base.{state}.tool")),
            (Self::Filled, "rest" | "hover") => t.paint("stat-panel.base.filled.tool"),
            _ => t.paint(&format!("stat-panel.base.{state}.tool")),
        }
    }
}

/// A head's tool: a square with an icon in the muted ink, on the hover ground under the pointer.
pub(crate) fn tool(
    id: ElementId,
    icon: Icon,
    name: SharedString,
    size: ToolSize,
    lit: bool,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, bool) {
    let paint = |state: &str| size.paints.paint(state, t);
    let hover = paint("hover");
    let (face, focus) = pressable(id, name, window, cx);
    let radius = t.length("radius-md");
    let face = face
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(t.target(size.side))
        .rounded(radius)
        .paint(if lit { hover } else { paint("rest") })
        .hover(move |el| el.paint(hover))
        .child(icon.size(size.icon))
        .when_some(paint("focus").outline.filter(|_| focus.visible), |el, outline| {
            el.child(ring(outline, radius, px(0.0)))
        });
    (face, focus.visible)
}

/// The tool that opens the content in its window.
pub(crate) fn expand_tool(
    id: &ElementId,
    expanded: &Expanded,
    size: ToolSize,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let id = ElementId::from((id.clone(), "expand"));
    let name = word(cx, "dashboardPanel.expand");
    let (face, focused) = tool(id.clone(), icons::MAXIMIZE_2, name.clone(), size, false, t, window, cx);
    let set = expanded.set.clone();
    Tooltip::new(name).on(
        id,
        focused,
        face.on_click(move |_, window, cx| set(&true, window, cx)),
        window,
        cx,
    )
}

/// The tool that opens the panel's menu.
pub(crate) fn menu_tool(
    id: &ElementId,
    items: Vec<MenuItem>,
    size: ToolSize,
    t: &Rc<Tokens>,
) -> impl IntoElement + use<> {
    list_tool(
        (id.clone(), "menu").into(),
        icons::ELLIPSIS,
        "dashboardPanel.menu",
        items,
        size,
        t,
    )
}

/// A tool that opens a menu of `items`, named by a message.
pub(crate) fn list_tool(
    id: ElementId,
    icon: Icon,
    name: &'static str,
    items: Vec<MenuItem>,
    size: ToolSize,
    t: &Rc<Tokens>,
) -> impl IntoElement + use<> {
    let t = t.clone();
    Menu::new(id.clone(), items)
        .align(Align::End)
        .min_width(px(176.0))
        .trigger(move |menu, window, cx| {
            let name = word(cx, name);
            let open = menu.is_open(cx);
            let (face, _) = tool((id, "tool").into(), icon, name, size, open, &t, window, cx);
            face.aria_expanded(open).on_click(menu.toggles())
        })
}

/// The mark that says what a panel shows.
pub(crate) fn info_tool(
    id: &ElementId,
    info: SharedString,
    name: SharedString,
    paints: ToolPaints,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let id = ElementId::from((id.clone(), "info"));
    let size = ToolSize {
        side: px(20.0),
        icon: px(12.0),
        paints,
    };
    let (face, focused) = tool(id.clone(), icons::INFO, name, size, false, t, window, cx);
    Tooltip::new(info).on(id, focused, face, window, cx)
}
