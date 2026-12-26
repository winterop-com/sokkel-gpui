//! Dashboard panel (sokkel-design `parts/dashboard-panel`): the frame for the content of a
//! dashboard, with its head, its tools and its states.

use gpui::{AnyElement, App, ElementId, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{PaintExt, TextExt, TextRole, Weight, col, row, tokens, word};

use super::frame::{
    AFTER_SUBTITLE, Expanded, Frame, ToolPaints, ToolSize, arranged_tools, expand_tool, failure, frame_options,
    menu_tool, stale_mark,
};
use super::loading::loading_over;

#[derive(IntoElement)]
pub struct DashboardPanel {
    id: ElementId,
    frame: Frame,
    flush: bool,
    foot: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl ParentElement for DashboardPanel {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl DashboardPanel {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            frame: Frame {
                title: title.into(),
                ..Frame::default()
            },
            flush: false,
            foot: None,
            children: Vec::new(),
        }
    }

    frame_options!();

    /// Makes the content fill the panel to its edges, as for a list.
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    pub fn footer(mut self, foot: impl IntoElement) -> Self {
        self.foot = Some(foot.into_any_element());
        self
    }
}

impl RenderOnce for DashboardPanel {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("dashboard-panel.base.{state}.{piece}"));
        let expanded = Expanded::of(&self.id, &self.frame, window, cx);
        let size = ToolSize {
            side: t.density("control-sm"),
            icon: px(14.0),
            paints: ToolPaints::Panel,
        };
        let menu = std::mem::take(&mut self.frame.menu);
        let arranged = arranged_tools(None, window, cx);
        let wraps = arranged.is_some() || self.frame.figure.is_some();
        let has_tools = self.frame.expandable || !menu.is_empty() || arranged.is_some();
        let tools = has_tools.then(|| {
            let expand = self
                .frame
                .expandable
                .then(|| expand_tool(&self.id, &expanded, size, &t, window, cx));
            let menu = (!menu.is_empty()).then(|| {
                let size = ToolSize { icon: px(16.0), ..size };
                menu_tool(&self.id, menu, size, &t)
            });
            row()
                .flex_none()
                .ml_auto()
                .gap(px(8.0))
                .children(expand)
                .children(menu)
                .children(arranged)
        });

        let small = t.role(TextRole::Body).baseline() - t.role(TextRole::Help).baseline();
        let figure = self.frame.figure.take();
        let title = div()
            .flex()
            .items_start()
            .min_w_0()
            .gap(px(8.0))
            .map(|el| match (&figure, wraps) {
                (Some(_), _) => el.flex_shrink_1(),
                (None, true) => el.flex_grow_1().flex_basis(px(128.0)),
                (None, false) => el.flex_1(),
            })
            // at the end of the title, so a figure on a line of its own starts at the edge
            .when(figure.is_some() && self.frame.subtitle.is_some(), |el| {
                el.mr(px(AFTER_SUBTITLE - 8.0))
            })
            .child(
                div()
                    .truncate()
                    .text_role(&t, TextRole::Body)
                    .weight(&t, Weight::Medium)
                    .child(self.frame.title.clone()),
            )
            .children(self.frame.subtitle.clone().map(|words| {
                div()
                    .min_w_0()
                    .truncate()
                    .mt(small)
                    .text_role(&t, TextRole::Help)
                    .paint(paint("rest", "subtitle"))
                    .child(words)
            }));
        let head = row()
            .flex_none()
            .min_h(px(40.0))
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(paint("rest", "head").rule.unwrap_or(t.color("border")))
            .when(wraps, |el| el.flex_wrap())
            .child(title)
            .children(figure.map(|figure| div().mr_auto().min_w_0().child(figure)))
            .children(stale_mark(&self.frame, &t, cx))
            .children(std::mem::take(&mut self.frame.actions))
            .children(tools);

        let empty = self.frame.empty.clone();
        let children = self.children;
        let content = if self.frame.failed.is_some() {
            col()
                .p(px(16.0))
                .child(failure(&self.id, &self.frame, cx))
                .into_any_element()
        } else if let Some(words) = empty {
            div()
                .px(px(16.0))
                .py(px(32.0))
                .text_center()
                .text_role(&t, TextRole::Body)
                .paint(paint("empty", "empty"))
                .child(words.unwrap_or_else(|| word(cx, "dashboardPanel.empty")))
                .into_any_element()
        } else {
            let flush = self.flush;
            expanded.body(
                &self.id,
                &self.frame,
                &t,
                move |place, _, _| {
                    col()
                        .flex_1()
                        .min_w_0()
                        .when_some(place, |el, height| el.min_h(height))
                        .when(!flush && place.is_none(), |el| el.p(px(16.0)))
                        .children(children)
                        .into_any_element()
                },
                window,
                cx,
            )
        };
        let content = loading_over(self.id.clone(), self.frame.loading, content, &t, window, cx).flex_1();
        col()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(t.radius("surface"))
            .border_1()
            .paint(paint("rest", "panel"))
            .child(head)
            .child(content)
            .children(self.foot.map(|foot| {
                let paint = paint("rest", "foot");
                div()
                    .flex_none()
                    .px(px(12.0))
                    .py(px(6.0))
                    .border_t_1()
                    .text_role(&t, TextRole::Help)
                    .paint(paint)
                    .when_some(paint.rule, |el, rule| el.border_color(rule))
                    .child(foot)
            }))
    }
}
