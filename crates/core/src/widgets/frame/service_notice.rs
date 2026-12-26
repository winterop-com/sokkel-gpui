//! Service notice (sokkel-design `parts/service-notice`): a problem on a transit line, or planned work on it. One row
//! shows what it is and when. An open notice also shows the details, the affected places and a link for more
//! information.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::pressable;
use crate::{
    Hue, LineBadge, PaintExt, TextExt, TextRole, Tokens, Unfoldable, col, dot, focus_outline, icons, open_link, ring,
    row, tokens, widgets::values::Change, word,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServiceNoticeKind {
    /// A problem now.
    Incident,
    /// Work in progress.
    Work,
    #[default]
    Planned,
}

impl ServiceNoticeKind {
    fn state(self) -> &'static str {
        match self {
            Self::Incident => "incident",
            Self::Work => "work",
            Self::Planned => "rest",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Incident => "serviceNotice.incident",
            Self::Work => "serviceNotice.work",
            Self::Planned => "serviceNotice.planned",
        }
    }
}

struct Line {
    code: SharedString,
    hue: Hue,
    name: Option<SharedString>,
}

#[derive(IntoElement)]
pub struct ServiceNotice {
    id: ElementId,
    title: SharedString,
    kind: ServiceNoticeKind,
    from: Option<SharedString>,
    to: Option<SharedString>,
    updated: Option<SharedString>,
    lines: Vec<Line>,
    stations: Vec<SharedString>,
    links: Vec<(SharedString, SharedString)>,
    open: Option<bool>,
    default_open: bool,
    change: Option<Change<bool>>,
    children: Vec<AnyElement>,
}

impl ServiceNotice {
    /// `title` is the part of the line that the notice is about. The children describe what happens.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, kind: ServiceNoticeKind) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            kind,
            from: None,
            to: None,
            updated: None,
            lines: Vec::new(),
            stations: Vec::new(),
            links: Vec::new(),
            open: None,
            default_open: false,
            change: None,
            children: Vec::new(),
        }
    }

    /// The start time, in the app's own words.
    pub fn from(mut self, when: impl Into<SharedString>) -> Self {
        self.from = Some(when.into());
        self
    }

    pub fn to(mut self, when: impl Into<SharedString>) -> Self {
        self.to = Some(when.into());
        self
    }

    pub fn updated(mut self, when: impl Into<SharedString>) -> Self {
        self.updated = Some(when.into());
        self
    }

    /// Adds an affected line: its code on its color, and its route.
    pub fn line(
        mut self,
        code: impl Into<SharedString>,
        hue: impl Into<Hue>,
        name: impl Into<Option<SharedString>>,
    ) -> Self {
        self.lines.push(Line {
            code: code.into(),
            hue: hue.into(),
            name: name.into(),
        });
        self
    }

    pub fn stations<S: Into<SharedString>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.stations = names.into_iter().map(Into::into).collect();
        self
    }

    /// A link for more information, on another site.
    pub fn link(mut self, label: impl Into<SharedString>, href: impl Into<SharedString>) -> Self {
        self.links.push((label.into(), href.into()));
        self
    }

    /// Whether the notice is open, when the app controls it. Without it, the notice controls this itself.
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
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
}

impl ParentElement for ServiceNotice {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for ServiceNotice {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("service-notice.base.{state}.{piece}"));
        let mark = paint(self.kind.state(), "mark").mark.unwrap_or_else(|| t.color("info"));
        let said: Vec<(SharedString, SharedString)> = [
            ("serviceNotice.from", self.from),
            ("serviceNotice.to", self.to),
            ("serviceNotice.updated", self.updated),
        ]
        .into_iter()
        .filter_map(|(id, when)| when.map(|when| (word(cx, id), when)))
        .collect();
        let section = |id: &str, body: AnyElement| {
            let title = word(cx, id);
            col()
                .id(ElementId::from(title.clone()))
                .role(Role::Section)
                .aria_label(title.clone())
                .gap(px(6.0))
                .child(
                    div()
                        .text_role(&t, TextRole::Help)
                        .paint(paint("rest", "head"))
                        .child(title),
                )
                .child(body)
        };
        let lines = (!self.lines.is_empty()).then(|| {
            let rows = self.lines.into_iter().map(|line| {
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(LineBadge::new(line.code.clone(), line.code).hue(line.hue))
                    .children(line.name.map(|name| div().min_w_0().truncate().child(name)))
            });
            section(
                "serviceNotice.lines",
                col().gap(px(4.0)).children(rows).into_any_element(),
            )
        });
        let stations = (!self.stations.is_empty()).then(|| {
            section(
                "serviceNotice.stations",
                div().child(self.stations.join(", ")).into_any_element(),
            )
        });
        let links = (!self.links.is_empty()).then(|| {
            let links = self
                .links
                .into_iter()
                .enumerate()
                .map(|(i, (label, href))| Link { i, label, href });
            section(
                "serviceNotice.links",
                row()
                    .flex_wrap()
                    .gap_x(px(16.0))
                    .gap_y(px(4.0))
                    .children(links)
                    .into_any_element(),
            )
        });
        let body = col()
            .min_w_0()
            .gap(px(12.0))
            .text_role(&t, TextRole::Sm)
            .child(times(&said, TextRole::Help, &t))
            // a line of reading is at most about 65 letters
            .children((!self.children.is_empty()).then(|| div().max_w(px(544.0)).children(self.children)))
            .children(lines)
            .children(stations)
            .children(links);
        Unfoldable::new(self.id, self.title)
            .mark(
                div()
                    .id("kind")
                    .role(Role::Image)
                    .aria_label(word(cx, self.kind.word()))
                    .flex_none()
                    .child(dot(px(10.0), mark)),
            )
            .wrap_summary()
            .summary_element(times(&said, TextRole::Xs, &t))
            .default_open(self.default_open)
            .open(self.open)
            .when_some(self.change, |u, change| {
                u.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .child(body)
    }
}

/// From, to and updated, each with its word; the times take the ink they stand in, muted while folded.
fn times(said: &[(SharedString, SharedString)], role: TextRole, t: &Tokens) -> impl IntoElement + use<> {
    let ink = t.paint("service-notice.base.rest.times").ink;
    row()
        .min_w_0()
        .flex_wrap()
        .gap_x(px(12.0))
        .gap_y(px(2.0))
        .text_role(t, role)
        .children(said.iter().map(|(word, when)| {
            row()
                .flex_none()
                .gap(px(4.0))
                .child(div().when_some(ink, |w, ink| w.text_color(ink)).child(word.clone()))
                .child(div().tabular().child(when.clone()))
        }))
}

/// A link out: its words, and the mark of another site.
#[derive(IntoElement)]
struct Link {
    i: usize,
    label: SharedString,
    href: SharedString,
}

impl RenderOnce for Link {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let name = format!("{} ({})", self.label, word(cx, "serviceNotice.leaves"));
        let (face, focus) = pressable(("link", self.i), name, window, cx);
        let radius = t.length("radius-sm");
        face.role(Role::Link)
            .flex()
            .items_center()
            .gap(px(4.0))
            .rounded(radius)
            .paint(t.paint("service-notice.base.rest.link"))
            .hover(|l| l.underline())
            .on_click(move |_, window, cx| open_link(&self.href, window, cx))
            .child(self.label)
            .child(icons::EXTERNAL_LINK.size(px(12.0)))
            .when(focus.visible, |l| l.child(ring(focus_outline(&t), radius, px(0.0))))
    }
}
