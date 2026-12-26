//! Dashboard row (sokkel-design `parts/dashboard-row`): a group of panels below a heading that
//! collapses them.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{PaintExt, TextExt, TextRole, Weight, col, icons, phrase, ring, row, tokens};

use super::grid::{DashboardGrid, PanelSpan};

type Opens = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct DashboardRow {
    id: ElementId,
    title: SharedString,
    grid: DashboardGrid,
    count: Option<usize>,
    open: Option<bool>,
    default_open: bool,
    change: Option<Opens>,
    actions: Vec<AnyElement>,
}

impl DashboardRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        let id = id.into();
        Self {
            grid: DashboardGrid::new((id.clone(), "panels")).dense(true),
            id,
            title: title.into(),
            count: None,
            open: None,
            default_open: true,
            change: None,
            actions: Vec::new(),
        }
    }

    pub fn panel(mut self, span: PanelSpan, panel: impl IntoElement) -> Self {
        self.grid = self.grid.panel(span, panel);
        self
    }

    /// Adds a dial. On a phone, there are two dials in a row.
    pub fn gauge(mut self, span: PanelSpan, panel: impl IntoElement) -> Self {
        self.grid = self.grid.gauge(span, panel);
        self
    }

    /// The number of panels that a collapsed row shows. Use it when the app gives the panels only
    /// after the row opens.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// Whether the row is open, when the app controls it.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Whether the space between the panels is 6. This is the default.
    pub fn dense(mut self, dense: bool) -> Self {
        self.grid = self.grid.dense(dense);
        self
    }

    /// A control at the end of the head.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for DashboardRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| self.default_open);
        let open = self.open.unwrap_or(*own.read(cx));
        let paint = |state: &str, piece: &str| t.paint(&format!("dashboard-row.base.{state}.{piece}"));
        let hover = paint("hover", "toggle");
        let radius = t.length("radius-md");
        let (toggle, focus) = pressable((self.id.clone(), "toggle"), self.title.clone(), window, cx);
        let count = self.count.unwrap_or(self.grid.len());
        let (held, change) = (self.open.is_some(), self.change);
        let toggle = toggle
            .aria_expanded(open)
            .flex()
            .items_center()
            .flex_shrink_1()
            .h(t.target(px(28.0)))
            .min_w_0()
            .gap(px(4.0))
            .pr(px(6.0))
            .rounded(radius)
            .text_role(&t, TextRole::Sm)
            .weight(&t, Weight::Medium)
            .hover(move |el| el.paint(hover))
            .child(
                if open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                }
                .size(px(16.0))
                .ink(paint("rest", "chevron").ink),
            )
            .child(div().min_w_0().truncate().child(self.title))
            .when(!open, |el| {
                el.child(
                    div()
                        .flex_none()
                        .ml(px(4.0))
                        .text_role(&t, TextRole::Help)
                        .paint(paint("collapsed", "count"))
                        .child(phrase(cx, "dashboardRow.panels", &[("n", count.into())])),
                )
            })
            .when_some(
                paint("focus", "toggle").ring.filter(|_| focus.visible),
                |el, (color, width)| {
                    let outline = sokkel_gpui::Outline {
                        color,
                        width,
                        offset: px(0.0),
                    };
                    el.child(ring(outline, radius, px(0.0)))
                },
            )
            .on_click(move |_, window, cx| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = !open;
                        cx.notify();
                    });
                }
                if let Some(change) = &change {
                    change(&!open, window, cx);
                }
            });
        col()
            .id(self.id)
            .w_full()
            .min_w_0()
            .gap(px(6.0))
            .child(
                row()
                    .min_h(px(28.0))
                    .gap(px(8.0))
                    .child(toggle)
                    .child(div().flex_1().min_w(px(8.0)).h(px(1.0)).paint(paint("rest", "rule")))
                    .children(self.actions),
            )
            .when(open, |el| el.child(self.grid))
    }
}
