//! Section (sokkel-design `parts/section`): a part of a page with a title. It is in a box with a head of its own, or
//! flat on the page.

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Hsla, Role, SharedString, Window, div, point, prelude::*, px, size,
};

use crate::{
    PaintExt, TextExt, TextRole, Tokens, code_width, col, icons, probe, row, scroll_area, text_width, tokens, tracked,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionTone {
    #[default]
    Plain,
    /// The body on the dot grid of a graph, for a drawing that has no background of its own.
    Graph,
    /// For an error: a line across the top and a mark before the title.
    Critical,
}

#[derive(IntoElement)]
pub struct Section {
    id: ElementId,
    title: SharedString,
    mono: bool,
    meta: Option<SharedString>,
    description: Option<SharedString>,
    actions: Vec<AnyElement>,
    flat: bool,
    tone: SectionTone,
    flush: bool,
    fill: bool,
    children: Vec<AnyElement>,
}

impl Section {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            mono: false,
            meta: None,
            description: None,
            actions: Vec::new(),
            flat: false,
            tone: SectionTone::default(),
            flush: false,
            fill: false,
            children: Vec::new(),
        }
    }

    /// The title is a code, so it shows in the code face.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// A count or a short fact beside the title.
    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    /// A sentence below the title: what this part of the page contains.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// One more control at the end of the head.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// A heading above a line, with the content on the background of the page.
    pub fn flat(mut self) -> Self {
        self.flat = true;
        self
    }

    pub fn tone(mut self, tone: SectionTone) -> Self {
        self.tone = tone;
        self
    }

    /// The content fills the box to its edges, as for a list or a table.
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    /// The box fills the height of its container, and its body scrolls. The container must be a flex column.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}

impl ParentElement for Section {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

/// The dots of a graph's ground, one every 18 both ways from the middle.
pub(crate) fn dot_grid(color: Hsla) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            const EVERY: f32 = 18.0;
            let half = bounds.size / 2.0;
            let (across, down) = (
                (f32::from(half.width) / EVERY) as i32,
                (f32::from(half.height) / EVERY) as i32,
            );
            for x in -across..=across {
                for y in -down..=down {
                    let at = bounds.center() + point(px(x as f32 * EVERY - 1.0), px(y as f32 * EVERY - 1.0));
                    let dot = Bounds::new(at, size(px(2.0), px(2.0)));
                    window.paint_quad(gpui::fill(dot, color).corner_radii(px(1.0)));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

/// The strip across the top of a pane or a section: a title with its count, a sentence under it,
/// and actions that go under the title where they would squeeze it.
pub(crate) struct Head {
    pub title: SharedString,
    pub mono: bool,
    pub meta: Option<SharedString>,
    pub description: Option<SharedString>,
    pub start: Option<AnyElement>,
    pub actions: Vec<AnyElement>,
    /// A boxed section's bar, or a heading over a rule.
    pub bar: bool,
}

impl Head {
    pub fn draw(self, t: &Tokens, window: &Window) -> Div {
        let paint = |piece: &str| t.paint(&format!("section.base.rest.{piece}"));
        let role = if self.bar {
            TextRole::Head
        } else {
            TextRole::SectionTitle
        };
        let title = if self.mono {
            code_width(&self.title, role, t, window)
        } else {
            text_width(&self.title, role, t, window)
        };
        let meta = self
            .meta
            .as_ref()
            .map(|meta| text_width(meta, TextRole::Help, t, window));
        let described = self
            .description
            .as_ref()
            .map_or(px(0.0), |words| text_width(words, TextRole::Help, t, window));
        let own = (title + meta.map_or(px(0.0), |meta| meta + px(8.0))).max(described);
        let look = paint(if self.bar { "head" } else { "flatHead" });
        let tall = self.description.is_some();
        let heading = row()
            .min_w_0()
            .flex_wrap()
            .gap_x(px(8.0))
            .child(
                div()
                    .flex_basis(title.min(px(96.0)))
                    .flex_grow(1.0)
                    .min_w_0()
                    .max_w(title)
                    .map(|el| {
                        if self.mono {
                            el.code_role(t, role)
                        } else {
                            el.text_role(t, role)
                        }
                    })
                    .paint(paint(if self.bar { "title" } else { "flatTitle" }))
                    .child(tracked(self.title, t.role(role).tracking)),
            )
            .children(self.meta.map(|meta| {
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(t, TextRole::Help)
                    .tabular()
                    .paint(paint("meta"))
                    .child(meta)
            }));
        row()
            .flex_none()
            .flex_wrap()
            .min_h(t.density("panel-head"))
            .gap(px(8.0))
            .border_b_1()
            .when(self.bar, |h| h.px(t.density("panel-pad")))
            .when(tall, |h| h.items_start().py(px(8.0)))
            .paint(look)
            .when_some(look.rule, |h, rule| h.border_color(rule))
            .children(self.start)
            .child(
                col()
                    .flex_basis(own.min(px(160.0)))
                    .flex_grow(1.0)
                    .min_w_0()
                    .max_w(own)
                    .when(!tall, |c| c.py(px(4.0)))
                    .child(heading)
                    .children(self.description.map(|words| {
                        div()
                            .text_role(t, TextRole::Help)
                            .paint(paint("description"))
                            .child(words)
                    })),
            )
            .when(!self.actions.is_empty(), |h| {
                h.child(
                    row()
                        .flex_wrap()
                        .justify_end()
                        .max_w_full()
                        .ml_auto()
                        .gap(px(4.0))
                        .children(self.actions),
                )
            })
    }
}

impl RenderOnce for Section {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let critical = self.tone == SectionTone::Critical;
        let graph = (self.tone == SectionTone::Graph).then(|| t.paint("section.base.toneGraph.body"));
        let mark = t.paint("section.base.toneCritical.mark").ink;
        let radius = t.radius("surface");
        let inner = (radius - px(1.0)).max(px(0.0));
        let pad = t.density("panel-pad");
        let head = Head {
            title: self.title.clone(),
            mono: self.mono,
            meta: self.meta,
            description: self.description,
            start: critical.then(|| {
                row()
                    .h(px(t.role(TextRole::Head).line_height))
                    .child(icons::TRIANGLE_ALERT.size(px(16.0)).ink(mark))
                    .into_any_element()
            }),
            actions: self.actions,
            bar: !self.flat,
        }
        .draw(&t, window);
        let section = col()
            .id(self.id.clone())
            .role(Role::Region)
            .aria_label(self.title.clone())
            .relative()
            .w_full()
            .min_w_0()
            .child(probe(format!("{} section", self.title)));

        if self.flat {
            let rule = t.paint("section.base.toneCritical.flatHead").rule;
            return section
                .gap(t.density("section-gap"))
                .child(head.when_some(rule.filter(|_| critical), |h, rule| h.border_color(rule)))
                .child(
                    col()
                        .relative()
                        .min_w_0()
                        .when_some(graph, |b, graph| {
                            b.rounded(radius).paint(graph).children(graph.mark.map(dot_grid))
                        })
                        .children(self.children),
                );
        }
        let look = t.paint(if critical {
            "section.base.toneCritical.box"
        } else {
            "section.base.rest.box"
        });
        let children = self.children;
        let body = move |body: Div| {
            body.relative()
                .min_w_0()
                .when_some(graph, |b, graph| b.rounded_b(inner).paint(graph))
        };
        let grid = graph.and_then(|graph| graph.mark).map(dot_grid);
        let pad = if self.flush { px(0.0) } else { pad };
        section
            .border_1()
            .rounded(radius)
            .paint(look)
            .child(head.rounded_t(inner))
            .map(|s| {
                if self.fill {
                    s.flex_1().min_h_0().child(
                        body(scroll_area((self.id, "body"), window, cx, |area| {
                            area.p(pad).children(children)
                        }))
                        .flex_1()
                        .children(grid),
                    )
                } else {
                    s.flex_none()
                        .child(body(col()).children(grid).child(col().p(pad).children(children)))
                }
            })
            .when_some(look.rule, |s, rule| {
                // the rest of the box's edge keeps its own color
                s.child(
                    div()
                        .absolute()
                        .top(px(-1.0))
                        .left(px(-1.0))
                        .right(px(-1.0))
                        .h(radius.max(px(2.0)))
                        .rounded_t(radius)
                        .border_t_2()
                        .border_color(rule),
                )
            })
    }
}
