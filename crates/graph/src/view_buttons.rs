//! Zoom in, zoom out and fit, in one group with the app's own buttons.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, SharedString, Size, Stateful, Window, div, prelude::*, px, size,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Align, Icon, Menu, MenuItem, Outline, PaintExt, Place, Side, Tokens, Tooltip, focus_outline, icons, ring, tokens,
    word,
};

use crate::controls::GraphControls;

const BUTTON: f32 = 28.0;
const GLYPH: f32 = 14.0;
/// How far the cluster stands from its canvas's corner.
pub(crate) const CORNER_MARGIN: f32 = 8.0;
/// The buttons of the view itself.
pub(crate) const VIEW_BUTTONS: usize = 3;

/// The room a cluster of `count` buttons takes in a canvas's corner, its margin with it.
pub(crate) fn corner_room(count: usize, column: bool, t: &Tokens) -> Size<f32> {
    if count == 0 {
        return Size::default();
    }
    let side = f32::from(t.target(px(BUTTON)));
    let (long, across) = (side * count as f32 + CORNER_MARGIN, side + CORNER_MARGIN);
    if column { size(across, long) } else { size(long, across) }
}

type Act = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The app's own button beside the zoom buttons of a canvas, with the same look: an icon with a
/// tooltip. The tooltip shows its label, or a longer sentence if there is one. Give it to
/// [`GraphOptioned::extra_buttons`](crate::GraphOptioned::extra_buttons) or to
/// [`GraphViewButtons`].
#[derive(Clone)]
pub struct GraphControlButton {
    id: ElementId,
    icon: Icon,
    label: SharedString,
    tooltip: Option<SharedString>,
    disabled: bool,
    reason: Option<SharedString>,
    menu: Option<Rc<[MenuItem]>>,
    act: Option<Act>,
}

impl GraphControlButton {
    pub fn new(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            tooltip: None,
            disabled: false,
            reason: None,
            menu: None,
            act: None,
        }
    }

    pub fn tooltip(mut self, words: impl Into<SharedString>) -> Self {
        self.tooltip = Some(words.into());
        self
    }

    /// Whether the button is disabled. Use [`Self::reason`] when the elements beside it do not show
    /// the reason.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The reason why the button is disabled now. Its tooltip shows it.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Opens a menu in place of an action on a press.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = Some(items.into_iter().collect());
        self
    }

    pub fn on_click(mut self, act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.act = Some(Rc::new(act));
        self
    }

    fn shut(&self) -> bool {
        self.disabled || self.reason.is_some()
    }

    fn draw(mut self, stand: Stand, window: &mut Window, cx: &mut App) -> AnyElement {
        let Some(items) = self.menu.take().filter(|_| !self.shut()) else {
            let act = self.act.take();
            return self.face(act, false, stand, window, cx);
        };
        let side = if stand.column { Side::Left } else { Side::Top };
        Menu::new((self.id.clone(), "menu"), items.iter().cloned())
            .place(Place::new(side, Align::End))
            .min_width(px(192.0))
            .trigger(move |handle, window, cx| {
                let (open, handle) = (handle.is_open(cx), handle.clone());
                let act: Act = Rc::new(move |_, window, cx| handle.toggle(window, cx));
                self.face(Some(act), open, stand, window, cx)
            })
            .into_any_element()
    }

    fn face(self, act: Option<Act>, open: bool, stand: Stand, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let shut = self.shut();
        let (ink, wash) = (t.color("foreground"), t.color("hover"));
        let id = ElementId::from((self.id, "button"));
        let (el, focus) = pressable(id.clone(), self.label.clone(), window, cx);
        // inside the cluster's border, and only where the cluster itself is round
        let corner = (t.radius("control") - px(1.0)).max(px(0.0));
        let el = stand
            .round(el, corner)
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .size(t.target(px(BUTTON)))
            .text_color(t.color("muted-foreground"))
            .when(!stand.first, |el| {
                let el = el.border_color(t.color("border"));
                if stand.column { el.border_t_1() } else { el.border_l_1() }
            })
            .when(open, |el| el.bg(wash).text_color(ink))
            .when(shut, |el| el.opacity(0.4).cursor_default())
            .when(!shut, |el| {
                el.hover(move |el| el.text_color(ink).bg(wash))
                    .when_some(act, |el, act| {
                        el.on_click(move |event, window, cx| act(event, window, cx))
                    })
            })
            .child(self.icon.size(px(GLYPH)))
            .when(focus.visible, |el| {
                let outline = focus_outline(&t);
                // drawn inside, clear of the button beside it
                let inside = Outline {
                    offset: -outline.width,
                    ..outline
                };
                el.child(ring(inside, corner, px(0.0)))
            });
        if open {
            return el.into_any_element();
        }
        let said = self.reason.or(self.tooltip).unwrap_or(self.label);
        let tip = Tooltip::new(said).side(if stand.column { Side::Left } else { Side::Top });
        tip.on(id, focus.visible, el, window, cx).into_any_element()
    }
}

/// Where a button stands in its cluster.
#[derive(Clone, Copy)]
struct Stand {
    column: bool,
    first: bool,
    last: bool,
}

impl Stand {
    fn round(self, el: Stateful<Div>, corner: gpui::Pixels) -> Stateful<Div> {
        match (self.column, self.first, self.last) {
            (_, true, true) => el.rounded(corner),
            (true, true, _) => el.rounded_t(corner),
            (true, _, true) => el.rounded_b(corner),
            (false, true, _) => el.rounded_l(corner),
            (false, _, true) => el.rounded_r(corner),
            _ => el,
        }
    }
}

/// The words in the tooltips of the view's own buttons, when they are longer than the names, such
/// as `Zoom in, or scroll up`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphViewHints {
    pub zoom_in: Option<SharedString>,
    pub zoom_out: Option<SharedString>,
    pub fit: Option<SharedString>,
}

/// The buttons in the corner of a canvas, for the head of a panel or the corner of a window. They
/// move the canvas that has the same controls, and are disabled while it is empty. The app's own
/// buttons are after them.
#[derive(IntoElement)]
pub struct GraphViewButtons {
    id: ElementId,
    controls: GraphControls,
    column: bool,
    hides: bool,
    hints: GraphViewHints,
    extra: Vec<GraphControlButton>,
}

impl GraphViewButtons {
    pub fn new(id: impl Into<ElementId>, controls: &GraphControls) -> Self {
        Self {
            id: id.into(),
            controls: controls.clone(),
            column: false,
            hides: false,
            hints: GraphViewHints::default(),
            extra: Vec::new(),
        }
    }

    /// Puts the buttons in a column, as in the corner of a canvas.
    pub fn column(mut self) -> Self {
        self.column = true;
        self
    }

    /// Hides the zoom buttons while the canvas is empty, and does not only disable them.
    pub fn hide_when_empty(mut self) -> Self {
        self.hides = true;
        self
    }

    /// Longer words for the tooltips. The buttons keep their names.
    pub fn hints(mut self, hints: GraphViewHints) -> Self {
        self.hints = hints;
        self
    }

    /// The app's own buttons, after the zoom buttons.
    pub fn buttons(mut self, buttons: impl IntoIterator<Item = GraphControlButton>) -> Self {
        self.extra.extend(buttons);
        self
    }
}

impl RenderOnce for GraphViewButtons {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shut = self.controls.is_empty(cx);
        type Move = fn(&GraphControls, &mut App);
        let hints = self.hints;
        let views: [(&'static str, Icon, Move, Option<SharedString>); VIEW_BUTTONS] = [
            (
                "graphView.zoomIn",
                icons::ZOOM_IN,
                GraphControls::zoom_in,
                hints.zoom_in,
            ),
            (
                "graphView.zoomOut",
                icons::ZOOM_OUT,
                GraphControls::zoom_out,
                hints.zoom_out,
            ),
            ("graphView.fit", icons::SCAN, GraphControls::fit, hints.fit),
        ];
        let views = views.into_iter().filter(|_| !(shut && self.hides));
        let views = views.map(|(key, icon, act, hint)| {
            let controls = self.controls.clone();
            let button = GraphControlButton::new(key, icon, word(cx, key));
            hint.into_iter()
                .fold(button, GraphControlButton::tooltip)
                .disabled(shut)
                .on_click(move |_, _, cx| act(&controls, cx))
        });
        let mut all: Vec<_> = views.collect();
        all.extend(self.extra);
        let (column, count) = (self.column, all.len());
        let buttons = all.into_iter().enumerate().map(|(nth, mut button)| {
            button.id = (self.id.clone(), SharedString::from(button.id.to_string())).into();
            let stand = Stand {
                column,
                first: nth == 0,
                last: nth + 1 == count,
            };
            button.draw(stand, window, cx)
        });
        let buttons: Vec<_> = buttons.collect();
        div().flex().flex_none().when(count > 0, |el| {
            el.when(column, |el| el.flex_col())
                .border_1()
                .border_color(t.color("border"))
                .corner(&t, "control")
                .bg(t.color("card"))
                .elevation(&t, "node")
                .occlude()
                .children(buttons)
        })
    }
}
