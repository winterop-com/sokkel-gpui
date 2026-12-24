//! Unfoldable (sokkel-design `parts/unfoldable`): a heading that opens what is under it.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::values::Change;
use crate::{Outline, PaintExt, TextExt, TextRole, Weight, col, focus, icons, probe, ring, row, tokens};

/// Where a summary and the content start: under the heading, past the chevron and its gap.
const INDENT: f32 = 22.0;

#[derive(IntoElement)]
pub struct Unfoldable {
    id: ElementId,
    heading: SharedString,
    mark: Option<AnyElement>,
    aside: Option<AnyElement>,
    summary: Option<AnyElement>,
    open: Option<bool>,
    default_open: bool,
    forced: bool,
    wrap_summary: bool,
    quiet: bool,
    change: Option<Change<bool>>,
    children: Vec<AnyElement>,
}

impl Unfoldable {
    /// Without a child the row is static, its heading where the others stand.
    pub fn new(id: impl Into<ElementId>, heading: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            heading: heading.into(),
            mark: None,
            aside: None,
            summary: None,
            open: None,
            default_open: false,
            forced: false,
            wrap_summary: false,
            quiet: false,
            change: None,
            children: Vec::new(),
        }
    }

    /// Stands before the heading, such as its kind's dot.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    /// Facts at the row's end, such as a count.
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }

    /// A line under the heading while it is shut: what the folded part holds in short.
    pub fn summary(self, summary: impl Into<SharedString>) -> Self {
        self.summary_element(summary.into())
    }

    /// A summary of the app's own drawing, such as one of several inks.
    pub fn summary_element(mut self, summary: impl IntoElement) -> Self {
        self.summary = Some(summary.into_any_element());
        self
    }

    /// Open or shut as the app says; it is kept here without this.
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// Held open whatever the reader chose, as while a filter is typed; the reader's choice
    /// returns when it is let go.
    pub fn forced(mut self, forced: bool) -> Self {
        self.forced = forced;
        self
    }

    /// A long summary takes more lines instead of being cut to one.
    pub fn wrap_summary(mut self) -> Self {
        self.wrap_summary = true;
        self
    }

    /// A small muted heading, for technical detail few open.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl ParentElement for Unfoldable {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for Unfoldable {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("unfoldable.base.{state}.{piece}"));
        let start = self.default_open;
        let own = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| start);
        let chosen = self.open.unwrap_or(*own.read(cx));
        let unfolds = !self.children.is_empty();
        let open = unfolds && (chosen || self.forced);
        let turns = unfolds && !self.forced;

        let radius = t.length("radius-md");
        let chevron = icons::CHEVRON_RIGHT
            .size(px(14.0))
            .turn(if open { 90.0 } else { 0.0 })
            .ink(paint(if self.forced { "forced" } else { "rest" }, "chevron").ink);
        let heading = row()
            .id(self.id.clone())
            .relative()
            .flex_1()
            .min_w_0()
            .mx(px(-4.0))
            .p(px(4.0))
            .gap(px(8.0))
            .rounded(radius)
            .map(|h| match self.quiet {
                true => h.text_role(&t, TextRole::Xs).text_color(t.color("muted-foreground")),
                false => h.text_role(&t, TextRole::Sm).weight(&t, Weight::Medium),
            })
            .child(if unfolds {
                chevron.into_any_element()
            } else {
                div().square(px(14.0)).into_any_element()
            })
            .children(self.mark)
            .child(div().min_w_0().truncate().child(self.heading.clone()))
            .child(probe(self.heading.clone()));
        let heading = if turns {
            let focus = focus(self.id.clone(), window, cx);
            let wash = paint("hover", "row");
            let (held, change) = (self.open.is_some(), self.change);
            let ink = paint("focus", "row").ring.filter(|_| focus.visible);
            heading
                .role(Role::Button)
                .aria_label(self.heading)
                .aria_expanded(open)
                .track_focus(&focus.handle.tab_stop(true))
                .cursor_pointer()
                .when(t.phone, |r| r.min_h(t.length("spacing-finger")))
                .hover(|r| r.paint(wash))
                .on_click(move |_, window, cx| {
                    if !held {
                        own.update(cx, |open, cx| {
                            *open = !chosen;
                            cx.notify();
                        });
                    }
                    if let Some(change) = &change {
                        change(&!chosen, window, cx);
                    }
                })
                .when_some(ink, |r, (color, width)| {
                    let inside = Outline {
                        color,
                        width,
                        offset: -width,
                    };
                    r.child(ring(inside, radius, px(0.0)))
                })
        } else {
            heading
        };
        let line = row().gap(px(8.0)).child(heading).children(self.aside.map(|aside| {
            row()
                .flex_none()
                .gap(px(8.0))
                .text_role(&t, TextRole::Xs)
                .paint(paint("rest", "aside"))
                .child(aside)
        }));
        col()
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .child(line)
            .children(self.summary.filter(|_| !open).map(|summary| {
                div()
                    .mt(px(-6.0))
                    .pl(px(INDENT))
                    .min_w_0()
                    .text_role(&t, TextRole::Xs)
                    .paint(paint("rest", "summary"))
                    .when(!self.wrap_summary, |s| s.truncate())
                    .child(summary)
            }))
            .when(open, |c| {
                // parts of the same id in two of them keep their states apart
                let inside = col().id((self.id, "inside")).min_w_0().pl(px(INDENT));
                c.child(inside.children(self.children))
            })
    }
}
