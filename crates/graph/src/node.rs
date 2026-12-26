//! The words in the box of a node, the size of the box for these words, and the drawing of the box.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, FontWeight, Hsla, SharedString, Size, Stateful, Window, div, prelude::*,
    px, size,
};
use sokkel_gpui::{
    Icon, Issue, IssueTone, Outline, PaintExt, StatusColor, StatusLook, TextRole, TextSpec, Tokens, Tooltip, Weight,
    col, dot, issue_mark, mix_oklab, one_line, ring, row, status_dot, status_look,
};

/// The narrowest and the widest a box is drawn; past the widest its words end in an ellipsis.
pub(crate) const MIN_WIDTH: f32 = 96.0;
pub(crate) const MAX_WIDTH: f32 = 280.0;
/// How tall a box is with its code line, and without one.
const HEIGHT: f32 = 44.0;
const HEIGHT_SHORT: f32 = 30.0;
/// One line of a fan-out's chips, with the gap above it, and the widest chips stretch a box to.
const STRIP_LINE: f32 = 18.0;
const STRIP_ROOM: f32 = 240.0;
const CHIP_GAP: f32 = 8.0;
const CHIP_INNER: f32 = 4.0;
const CHIP_DOT: f32 = 6.0;
/// The duration a box with a state keeps room for, so it does not widen when its step ends.
const DURATION_ROOM: SharedString = SharedString::new_static("59m 59s");
/// A box's padding and border across, and the extra a round one has.
const CHROME: f32 = 22.0;
const ROUND_PAD: f32 = 8.0;
const GAP: f32 = 6.0;
/// Between the code line's words and what ends it.
const LINE_GAP: f32 = 8.0;
const DOT: f32 = 8.0;
const GLYPH: f32 = 12.0;
const MARK: f32 = 20.0;
const COUNT_GAP: f32 = 2.0;
const BADGE_PAD: f32 = 12.0;

/// A duration in milliseconds as a short English text.
pub fn format_duration(ms: f64) -> String {
    if ms.round() < 1000.0 {
        return format!("{} ms", ms.round());
    }
    // rounded before it is parted, so nothing reads 60 s or 1m 60s
    let seconds = (ms / 1000.0).round();
    if ms < 9950.0 {
        return format!("{:.1} s", ms / 1000.0);
    }
    if seconds < 60.0 {
        return format!("{seconds} s");
    }
    let minutes = (seconds / 60.0).floor();
    if minutes < 60.0 {
        return format!("{minutes}m {}s", seconds % 60.0);
    }
    format!("{}h {}m", (minutes / 60.0).floor(), minutes % 60.0)
}

/// The look of a badge. A badge that is not neutral also gives the box the edge color of an issue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeTone {
    #[default]
    Neutral,
    Warning,
    Critical,
}

/// A short word at the end of the title line of a box, such as "edited".
#[derive(Clone, Debug)]
pub struct GraphBadge {
    label: SharedString,
    tone: BadgeTone,
    title: Option<SharedString>,
}

impl GraphBadge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tone: BadgeTone::Neutral,
            title: None,
        }
    }

    pub fn tone(mut self, tone: BadgeTone) -> Self {
        self.tone = tone;
        self
    }

    /// The text for the badge when the pointer is on the box.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// The number of things that a box represents, such as the runs of a fan-out.
#[derive(Clone, Debug)]
pub struct GraphCount {
    text: SharedString,
    icon: Option<Icon>,
    title: Option<SharedString>,
    on_line: bool,
}

impl GraphCount {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            title: None,
            on_line: false,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The text for the count when the pointer is on the box.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Puts the count at the end of the code line, and not of the title line.
    pub fn on_line(mut self) -> Self {
        self.on_line = true;
        self
    }
}

/// One item of a fan-out, as a chip in its box.
#[derive(Clone, Debug)]
pub struct GraphChip {
    label: SharedString,
    status: Option<SharedString>,
    note: Option<SharedString>,
    reserve: Option<SharedString>,
}

impl GraphChip {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            status: None,
            note: None,
            reserve: None,
        }
    }

    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// A short word after the label, such as the countdown to a retry.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// The widest note. The chip keeps room for it, so a new note moves nothing.
    pub fn reserve(mut self, widest: impl Into<SharedString>) -> Self {
        self.reserve = Some(widest.into());
        self
    }
}

/// What a node is where it is no box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Initial,
    Final,
}

/// One node of a graph. [`GraphNodeWords`] has the other words of its box.
#[derive(Clone)]
pub struct GraphNode {
    pub(crate) code: SharedString,
    pub(crate) name: Option<SharedString>,
    kind: Option<SharedString>,
    pub(crate) status: Option<SharedString>,
    duration: Option<SharedString>,
    progress: Option<f32>,
    icon: Option<Icon>,
    round: bool,
    issues: Vec<Issue>,
    hint: Option<SharedString>,
    line_hint: Option<SharedString>,
    pub(crate) source: bool,
    count: Option<GraphCount>,
    items: Vec<GraphChip>,
    items_summary: Option<SharedString>,
    reserve: Vec<SharedString>,
    badge: Option<GraphBadge>,
    reserve_badges: Vec<SharedString>,
    reserve_issue: bool,
    reserve_status: bool,
    pub(crate) mark: Option<Mark>,
}

impl GraphNode {
    pub fn new(code: impl Into<SharedString>) -> Self {
        Self {
            code: code.into(),
            name: None,
            kind: None,
            status: None,
            duration: None,
            progress: None,
            icon: None,
            round: false,
            issues: Vec::new(),
            hint: None,
            line_hint: None,
            source: false,
            count: None,
            items: Vec::new(),
            items_summary: None,
            reserve: Vec::new(),
            badge: None,
            reserve_badges: Vec::new(),
            reserve_issue: false,
            reserve_status: false,
            mark: None,
        }
    }

    /// A marker in place of a box: where a state machine is entered, or where it ends.
    pub(crate) fn mark(code: &'static str, mark: Mark) -> Self {
        Self {
            mark: Some(mark),
            ..Self::new(code)
        }
    }

    /// Whether it stands for many, told as chips or in one line.
    pub(crate) fn fans_out(&self) -> bool {
        !self.items.is_empty() || self.items_summary.is_some()
    }

    /// Whether it is a marker, which nothing presses.
    pub(crate) fn marks(&self) -> bool {
        self.mark.is_some()
    }

    /// A run state, or a state that the app added with `set_statuses`.
    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// The duration, in the app's own words. [`format_duration`] gives a short text.
    pub fn duration(mut self, words: impl Into<SharedString>) -> Self {
        self.duration = Some(words.into());
        self
    }

    /// The progress, from 0 to 1. It is a line along the bottom in the color of the state.
    pub fn progress(mut self, share: f32) -> Self {
        self.progress = Some(share.clamp(0.0, 1.0));
        self
    }

    /// Gives the box rounder corners, so that a second kind of node is different without color.
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }
}

/// The words of a box, for a [`GraphNode`] and for the steps of a pipeline and a run.
pub trait GraphNodeWords: Sized {
    fn node_mut(&mut self) -> &mut GraphNode;

    /// A title. Without it, the title is the code.
    fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.node_mut().name = Some(name.into());
        self
    }

    /// The kind of the thing, on the code line after the code.
    fn kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.node_mut().kind = Some(kind.into());
        self
    }

    /// An icon before the title.
    fn icon(mut self, icon: Icon) -> Self {
        self.node_mut().icon = Some(icon);
        self
    }

    /// The problems of the node. The box has the edge color of the worst issue, and a mark opens
    /// the list.
    fn issues(mut self, issues: impl IntoIterator<Item = Issue>) -> Self {
        self.node_mut().issues.extend(issues);
        self
    }

    /// The current work of the node, as text when the pointer is on the box.
    fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.node_mut().hint = Some(hint.into());
        self
    }

    /// The meaning of the code line, as text when the pointer is on the box.
    fn line_hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.node_mut().line_hint = Some(hint.into());
        self
    }

    /// Marks the node as the start of the graph, without its own work. Its box is dashed, on the
    /// background of the canvas.
    fn source(mut self) -> Self {
        self.node_mut().source = true;
        self
    }

    fn count(mut self, count: GraphCount) -> Self {
        self.node_mut().count = Some(count);
        self
    }

    /// The items of a fan-out as chips. The box becomes taller when they wrap.
    fn items(mut self, items: impl IntoIterator<Item = GraphChip>) -> Self {
        self.node_mut().items.extend(items);
        self
    }

    /// One line in place of the chips, such as the counts by state.
    fn items_summary(mut self, words: impl Into<SharedString>) -> Self {
        self.node_mut().items_summary = Some(words.into());
        self
    }

    /// Other words that the code line can show later. The box keeps room for the widest, so that
    /// nothing moves during a run.
    fn reserve(mut self, words: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.node_mut().reserve.extend(words.into_iter().map(Into::into));
        self
    }

    fn badge(mut self, badge: GraphBadge) -> Self {
        self.node_mut().badge = Some(badge);
        self
    }

    /// The badges that the box can have later. It keeps room for the widest.
    fn reserve_badges(mut self, words: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.node_mut().reserve_badges.extend(words.into_iter().map(Into::into));
        self
    }

    /// Keeps room for an issue mark while there is none.
    fn reserve_issue(mut self) -> Self {
        self.node_mut().reserve_issue = true;
        self
    }

    /// Keeps room for the dot and the duration of a state while there is no state.
    fn reserve_status(mut self) -> Self {
        self.node_mut().reserve_status = true;
        self
    }
}

impl GraphNodeWords for GraphNode {
    fn node_mut(&mut self) -> &mut GraphNode {
        self
    }
}

/// The faces a box's words are set in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Face {
    Title,
    TitleMono,
    SmallMono,
    Small,
    /// A name in the title's size, not as strong.
    Label,
}

impl Face {
    /// The face's own text, `zoom` times as large.
    fn spec(self, t: &Tokens, zoom: f32) -> TextSpec {
        let title = matches!(self, Self::Title | Self::TitleMono | Self::Label);
        let role = t.role(if title {
            TextRole::GraphTitle
        } else {
            TextRole::GraphSmall
        });
        let mono = matches!(self, Self::TitleMono | Self::SmallMono);
        let scale = if mono { t.mono_scale(role.size) } else { 1.0 };
        TextSpec {
            size: role.size * scale * zoom,
            line_height: role.line_height * zoom,
            weight: match self {
                Self::Title | Self::TitleMono => t.weight(Weight::Semibold),
                _ => role.weight,
            },
            ..role
        }
    }

    fn family(self, t: &Tokens, weight: f32) -> SharedString {
        match self {
            Self::Title | Self::Small | Self::Label => t.sans(weight),
            Self::TitleMono | Self::SmallMono => t.mono(weight),
        }
    }

    /// Sets `el`'s words in the face.
    pub(crate) fn on(self, el: Div, t: &Tokens, zoom: f32) -> Div {
        let spec = self.spec(t, zoom);
        el.font_family(self.family(t, spec.weight))
            .font_weight(FontWeight::NORMAL)
            .text_size(px(spec.size))
            .line_height(px(spec.line_height))
    }

    /// How wide `text` is on one line, rounded up so a line of parts is never short.
    pub(crate) fn width(self, text: &SharedString, t: &Tokens, window: &Window) -> f32 {
        let spec = self.spec(t, 1.0);
        let mut style = window.text_style();
        style.font_family = self.family(t, spec.weight);
        style.font_weight = FontWeight::NORMAL;
        let text = one_line(text);
        let run = style.to_run(text.len());
        let line = window.text_system().shape_line(text, px(spec.size), &[run], None);
        f32::from(line.width).ceil()
    }
}

/// How wide words are in the faces, kept from frame to frame while the faces stay the same.
#[derive(Default)]
pub(crate) struct Widths {
    look: Vec<(SharedString, f32)>,
    known: HashMap<(SharedString, Face), f32>,
}

impl Widths {
    /// The most widths kept, as a run's durations never stop changing.
    const KEPT: usize = 20_000;

    /// Asked for in the look `t` has now.
    pub(crate) fn look(&mut self, t: &Tokens) {
        let faces = [Face::Title, Face::TitleMono, Face::SmallMono, Face::Small, Face::Label];
        let look = faces.map(|face| {
            let spec = face.spec(t, 1.0);
            (face.family(t, spec.weight), spec.size)
        });
        if self.look != look || self.known.len() > Self::KEPT {
            self.look = look.into();
            self.known.clear();
        }
    }

    pub(crate) fn of(&mut self, words: &SharedString, face: Face, t: &Tokens, window: &Window) -> f32 {
        let known = self.known.entry((words.clone(), face));
        *known.or_insert_with(|| face.width(words, t, window))
    }
}

/// How wide a run of words is in a face.
type Measure<'a> = &'a dyn Fn(&SharedString, Face) -> f32;

impl GraphNode {
    /// The title, whether it is a name, and the code line's words.
    fn lines(&self) -> (SharedString, bool, SharedString) {
        let name = self.name.clone().filter(|name| !name.is_empty());
        let code = name.is_some().then(|| self.code.clone());
        let said = code.into_iter().chain(self.kind.clone());
        let line: Vec<_> = said.filter(|part| !part.is_empty()).collect();
        let named = name.is_some();
        (
            one_line(name.as_ref().unwrap_or(&self.code)),
            named,
            one_line(&line.join(" · ").into()),
        )
    }

    fn timed(&self) -> bool {
        self.duration.is_some() || self.status.is_some() || self.reserve_status
    }

    fn count_on_line(&self) -> bool {
        self.count.as_ref().is_some_and(|count| count.on_line)
    }

    /// The size the box is drawn at, so none of its words is cut short of the widest it may be.
    pub(crate) fn size(&self, (least, most): (f32, f32), measure: Measure) -> Size<f32> {
        match self.mark {
            Some(Mark::Initial) => return size(14.0, 14.0),
            Some(Mark::Final) => return size(18.0, 18.0),
            None => {}
        }
        let (title, named, line) = self.lines();
        let small = |words: &SharedString| measure(words, Face::SmallMono);
        let widest = |widths: &mut dyn Iterator<Item = f32>| widths.fold(0.0, f32::max);
        let count = self.count.as_ref().map_or(0.0, |count| {
            small(&count.text) + if count.icon.is_some() { GLYPH + COUNT_GAP } else { 0.0 }
        });
        let on_line = self.count_on_line();

        let mut head = measure(&title, if named { Face::Title } else { Face::TitleMono });
        if self.icon.is_some() {
            head += GLYPH + GAP;
        }
        if self.status.is_some() || self.reserve_status {
            head += GAP + DOT;
        }
        if !self.issues.is_empty() || self.reserve_issue {
            head += GAP + MARK - 4.0;
        }
        let badges = self.badge.iter().map(|badge| &badge.label).chain(&self.reserve_badges);
        let badge = widest(&mut badges.map(|words| measure(words, Face::Small)));
        if badge > 0.0 {
            head += GAP + BADGE_PAD + badge;
        }
        if self.count.is_some() && !on_line {
            head += GAP + count;
        }

        let mut foot = widest(&mut std::iter::once(&line).chain(&self.reserve).map(small));
        let took = self.timed().then(|| {
            let said = self.duration.as_ref().map_or(0.0, small);
            said.max(small(&DURATION_ROOM))
        });
        match (took, on_line) {
            (Some(took), true) => foot += LINE_GAP + took + GAP + count,
            (Some(took), false) => foot += LINE_GAP + took,
            (None, true) => foot += LINE_GAP + count,
            (None, false) => {}
        }

        let chips: Vec<f32> = self.items.iter().map(|chip| chip.width(measure)).collect();
        let strip = match &self.items_summary {
            Some(words) => measure(words, Face::Small),
            None => {
                let gaps = CHIP_GAP * chips.len().saturating_sub(1) as f32;
                let row = (chips.iter().sum::<f32>() + gaps).min(STRIP_ROOM);
                chips.iter().copied().fold(row, f32::max)
            }
        };
        let pad = CHROME + if self.round { ROUND_PAD } else { 0.0 };
        let width = (head.max(foot).max(strip) + pad).ceil().clamp(least, most.max(least));
        let lines = match &self.items_summary {
            Some(_) => 1,
            None => wrapped(&chips, width - pad),
        };
        let two = !line.is_empty() || self.timed() || !self.reserve.is_empty() || on_line;
        size(
            width,
            if two { HEIGHT } else { HEIGHT_SHORT } + lines as f32 * STRIP_LINE,
        )
    }

    /// What a screen reader says of it.
    pub(crate) fn spoken(&self, cx: &App) -> SharedString {
        let (title, _, line) = self.lines();
        let status = self.status.as_ref().map(|status| status_look(status, cx).label);
        let badge = self.badge.as_ref().map(|badge| badge.label.clone());
        let issues = self.issues.iter().map(|issue| issue.text.clone());
        let said = [title, line].into_iter().chain(status).chain(self.duration.clone());
        let said = said.chain(badge).chain(issues);
        said.filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
            .into()
    }

    /// What pointing at it says, a line each: the words `cut` short, then its hints.
    fn tip(&self, cut: bool) -> Vec<SharedString> {
        let (title, _, line) = self.lines();
        let whole = [title, line].into_iter().filter(|words| cut && !words.is_empty());
        let count = self.count.as_ref().and_then(|count| count.title.clone());
        let badge = self.badge.as_ref().and_then(|badge| badge.title.clone());
        let hints = [self.line_hint.clone(), count, badge, self.hint.clone()];
        whole.chain(hints.into_iter().flatten()).collect()
    }

    /// The edge the worst of its issues, its badge and an app's own state give it.
    fn issue_edge(&self, look: Option<&StatusLook>) -> Option<IssueTone> {
        let badge = self.badge.as_ref().and_then(|badge| match badge.tone {
            BadgeTone::Neutral => None,
            BadgeTone::Warning => Some(IssueTone::Warning),
            BadgeTone::Critical => Some(IssueTone::Critical),
        });
        let state = look.and_then(|look| match look.color {
            StatusColor::Warning => Some(IssueTone::Warning),
            StatusColor::Critical => Some(IssueTone::Critical),
            _ => None,
        });
        let issues = self.issues.iter().map(|issue| issue.tone);
        issues.chain(badge).chain(state).max()
    }
}

impl GraphChip {
    fn width(&self, measure: Measure) -> f32 {
        let notes = self.note.iter().chain(&self.reserve);
        let note = notes
            .map(|words| CHIP_INNER + measure(words, Face::Small))
            .fold(0.0, f32::max);
        CHIP_DOT + CHIP_INNER + measure(&self.label, Face::SmallMono) + note
    }
}

/// How many lines chips this wide wrap onto.
fn wrapped(chips: &[f32], room: f32) -> usize {
    let mut lines = usize::from(!chips.is_empty());
    let mut used = 0.0;
    for chip in chips {
        let next = if used == 0.0 { *chip } else { used + CHIP_GAP + chip };
        if used > 0.0 && next > room {
            lines += 1;
            used = *chip;
        } else {
            used = next;
        }
    }
    lines
}

impl GraphNode {
    /// The marker where the canvas puts it: a dot, in a ring where it is the end.
    pub(crate) fn draw_mark(&self, at: Bounds<f32>, zoom: f32, t: &Tokens) -> Div {
        let ink = t.color("foreground");
        let dot = div()
            .absolute()
            .left(px(at.left()))
            .top(px(at.top()))
            .size(px(at.size.width))
            .rounded_full();
        if self.mark == Some(Mark::Initial) {
            return dot.bg(ink);
        }
        let inner = div().size(px(8.0 * zoom)).rounded_full().bg(ink);
        dot.flex()
            .items_center()
            .justify_center()
            .border(px(2.0 * zoom))
            .border_color(ink)
            .child(inner)
    }
}

/// How one node is drawn on a canvas.
pub(crate) struct NodeLook {
    /// The box's size in the graph, and how many times as large it is drawn.
    pub size: Size<f32>,
    pub zoom: f32,
    pub chosen: bool,
    /// It has the keyboard's focus.
    pub focused: bool,
    /// Its words may be cut short.
    pub cut: bool,
}

impl GraphNode {
    /// The box in `el`, which stands where the canvas put it and hears its presses.
    pub(crate) fn draw(
        &self,
        id: ElementId,
        el: Stateful<Div>,
        look: &NodeLook,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let p = |length: f32| px(length * look.zoom);
        let muted = t.color("muted-foreground");
        let state = self.status.as_ref().map(|status| status_look(status, cx));
        let run = state.as_ref().map(|look| look.color);
        let (mut width, mut edge) = (1.0, t.color("node-line"));
        let mut ground = t.color("node");
        let mut ink = t.color("foreground");
        let mut hovered = muted;
        let (mut dashed, mut raised) = (self.source, !self.source);
        if self.source {
            ground = t.color("canvas");
        }
        match run {
            Some(color @ (StatusColor::Succeeded | StatusColor::CompletedWithErrors)) => edge = color.ink(t),
            Some(color @ (StatusColor::Running | StatusColor::Waiting)) => edge = color.color(t),
            Some(color @ StatusColor::Failed) => {
                (width, edge) = (2.0, color.ink(t));
                ground = mix_oklab(color.color(t), t.color("node"), 0.12);
            }
            Some(StatusColor::Skipped) => {
                (dashed, raised) = (true, false);
                (ground, ink) = (gpui::transparent_black(), muted);
            }
            Some(StatusColor::Cancelled) => ink = muted,
            _ => {}
        }
        if let Some(tone) = self.issue_edge(state.as_ref()) {
            let key = match tone {
                IssueTone::Critical => "critical",
                IssueTone::Warning => "warning",
            };
            (edge, hovered) = (t.color_at(key, 0.8), t.color(key));
        }
        let radius = t.radius("node") * if self.round { 3.0 } else { 1.0 } * look.zoom;
        let outline = |color: Hsla, offset: f32| Outline {
            color,
            width: p(2.0),
            offset: p(offset),
        };

        let el = el
            .flex()
            .flex_col()
            .justify_center()
            .gap(p(2.0))
            .px(p(if self.round { 14.0 } else { 10.0 }))
            .border(p(width))
            .border_color(edge)
            .rounded(radius)
            .bg(ground)
            .text_color(ink)
            .hover(move |el| el.border_color(hovered))
            .when(dashed, |el| el.border_dashed())
            .when(raised, |el| el.elevation(t, "node"))
            .child(self.head(&id, state.as_ref(), look.zoom, t))
            .children(self.foot(look.zoom, t))
            .children(self.strip(look.zoom, t, cx))
            .children(self.progress.map(|share| {
                let color = run.unwrap_or(StatusColor::Running).color(t);
                Self::progress_line(share, color, look, radius, p(width))
            }))
            .when(look.chosen, |el| {
                el.child(ring(outline(t.color("foreground"), 2.0), radius, p(width)))
            })
            .when(look.focused, |el| {
                // around the ring of the choice, so both show
                let offset = if look.chosen { 5.0 } else { 2.0 };
                el.child(ring(outline(t.color("ring"), offset), radius, p(width)))
            });
        let tip = self.tip(look.cut);
        if tip.is_empty() {
            return el.into_any_element();
        }
        let words: SharedString = tip.join("\n").into();
        Tooltip::new(words)
            .drawn(move |_, _| col().children(tip.clone()))
            .on(id, false, el, window, cx)
            .into_any_element()
    }

    fn head(&self, id: &ElementId, state: Option<&StatusLook>, zoom: f32, t: &Tokens) -> Div {
        let p = |length: f32| px(length * zoom);
        let (title, named, _) = self.lines();
        let face = if named { Face::Title } else { Face::TitleMono };
        let badge = self.badge.as_ref().map(|badge| {
            let (key, wash) = match badge.tone {
                BadgeTone::Neutral => ("muted-foreground", "faint"),
                BadgeTone::Warning => ("warning-ink", "warning"),
                BadgeTone::Critical => ("critical-ink", "critical"),
            };
            Face::Small
                .on(div(), t, zoom)
                .line_height(p(16.0))
                .px(p(6.0))
                .rounded(t.radius("chip") * zoom)
                .bg(t.color_at(wash, 0.15))
                .text_color(t.color(key))
                .whitespace_nowrap()
                .child(one_line(&badge.label))
        });
        let count = self.count.as_ref().filter(|count| !count.on_line);
        let dot = state.map(|look| status_dot((id.clone(), "dot"), look, p(DOT), t));
        let mark = (!self.issues.is_empty()).then(|| {
            div().my(p(-4.0)).mr(p(-6.0)).child(issue_mark(
                (id.clone(), "mark"),
                self.issues.clone(),
                (p(MARK), p(16.0)),
                t,
            ))
        });
        let ends = badge.is_some() || count.is_some() || dot.is_some() || mark.is_some();
        row()
            .min_w_0()
            .gap(p(GAP))
            .children(
                self.icon
                    .map(|icon| icon.size(p(GLYPH)).ink(t.color("muted-foreground"))),
            )
            .child(face.on(div(), t, zoom).min_w_0().truncate().child(title))
            // an empty group would still take a gap from the title
            .when(ends, |el| {
                let ends = row().ml_auto().flex_none().gap(p(GAP));
                el.child(
                    ends.children(badge)
                        .children(count.map(|count| count.draw(zoom, t)))
                        .children(dot)
                        .children(mark),
                )
            })
    }

    /// The code line, where the box has one.
    fn foot(&self, zoom: f32, t: &Tokens) -> Option<Div> {
        let p = |length: f32| px(length * zoom);
        let (_, _, line) = self.lines();
        let count = self.count.as_ref().filter(|count| count.on_line);
        if line.is_empty() && !self.timed() && count.is_none() && self.reserve.is_empty() {
            return None;
        }
        let ends = (self.duration.is_some() || count.is_some()).then(|| {
            let took = self.duration.clone();
            row()
                .ml_auto()
                .flex_none()
                .gap(p(GAP))
                .children(took.map(|took| div().text_color(t.color("faint")).child(one_line(&took))))
                .children(count.map(|count| count.draw(zoom, t)))
        });
        Some(
            Face::SmallMono
                .on(row(), t, zoom)
                .min_h(p(16.0))
                .min_w_0()
                .gap(p(LINE_GAP))
                .text_color(t.color("muted-foreground"))
                .child(div().min_w_0().truncate().child(line))
                .children(ends),
        )
    }

    /// A fan-out's chips, or the line that stands for them.
    fn strip(&self, zoom: f32, t: &Tokens, cx: &App) -> Option<Div> {
        let p = |length: f32| px(length * zoom);
        let muted = t.color("muted-foreground");
        if let Some(words) = &self.items_summary {
            let line = Face::Small.on(div(), t, zoom).line_height(p(16.0)).truncate();
            return Some(line.text_color(muted).child(one_line(words)));
        }
        if self.items.is_empty() {
            return None;
        }
        let chips = self.items.iter().map(|chip| {
            let state = chip
                .status
                .as_ref()
                .map(|status| status_look(status, cx).color.color(t));
            row()
                .h(p(16.0))
                .max_w_full()
                .min_w_0()
                .gap(p(CHIP_INNER))
                .children(state.map(|color| dot(p(CHIP_DOT), color)))
                .child(
                    Face::SmallMono
                        .on(div(), t, zoom)
                        .min_w_0()
                        .truncate()
                        .child(one_line(&chip.label)),
                )
                .children(chip.note.clone().map(|note| {
                    let words = Face::Small.on(div(), t, zoom).flex_none();
                    words.text_color(t.color("faint")).child(one_line(&note))
                }))
        });
        let strip = row().flex_wrap().min_w_0().gap_x(p(CHIP_GAP)).gap_y(p(2.0));
        Some(strip.text_color(muted).children(chips))
    }

    /// The line along the box's foot: a slice of a box of the same corners, so it follows them.
    fn progress_line(share: f32, color: Hsla, look: &NodeLook, radius: gpui::Pixels, border: gpui::Pixels) -> Div {
        let p = |length: f32| px(length * look.zoom);
        let (width, height) = (p(look.size.width) - border * 2.0, p(look.size.height) - border * 2.0);
        let line = |color: Hsla| {
            let whole = div().absolute().left_0().bottom_0().w(width).h(height);
            whole.rounded((radius - border).max(px(0.0))).bg(color)
        };
        let slice = || div().absolute().left_0().bottom_0().h(p(2.0)).overflow_hidden();
        slice()
            .w(width)
            .child(line(color.opacity(0.18)))
            .child(slice().w(width * share).child(line(color)))
    }
}

impl GraphCount {
    fn draw(&self, zoom: f32, t: &Tokens) -> Div {
        let faint = t.color("faint");
        Face::SmallMono
            .on(row(), t, zoom)
            .flex_none()
            .gap(px(COUNT_GAP * zoom))
            .text_color(faint)
            .children(self.icon.map(|icon| icon.size(px(GLYPH * zoom)).ink(faint)))
            .child(one_line(&self.text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character as wide as every other.
    fn by_characters(words: &SharedString, _: Face) -> f32 {
        words.chars().count() as f32 * 7.0
    }

    fn drawn(node: &GraphNode) -> Size<f32> {
        node.size((MIN_WIDTH, MAX_WIDTH), &by_characters)
    }

    #[test]
    fn durations_are_said_briefly() {
        for (ms, said) in [
            (310.0, "310 ms"),
            (1840.0, "1.8 s"),
            (12_400.0, "12 s"),
            (62_000.0, "1m 2s"),
            (3_720_000.0, "1h 2m"),
            (999.7, "1.0 s"),
            (9_960.0, "10 s"),
            (59_960.0, "1m 0s"),
            (119_600.0, "2m 0s"),
            (3_599_800.0, "1h 0m"),
        ] {
            assert_eq!(format_duration(ms), said);
        }
    }

    #[test]
    fn a_box_is_as_wide_as_its_words_between_two_bounds() {
        assert_eq!(drawn(&GraphNode::new("fetch")), size(MIN_WIDTH, HEIGHT_SHORT));
        let named = GraphNode::new("fetch")
            .name("Fetch every order of the day")
            .kind("http");
        assert_eq!(drawn(&named), size(28.0 * 7.0 + CHROME, HEIGHT));
        let long = GraphNode::new("a-code-far-longer-than-any-box-is-let-be-drawn");
        assert_eq!(drawn(&long).width, MAX_WIDTH);
    }

    #[test]
    fn a_step_that_ends_or_wears_a_reserved_badge_moves_nothing() {
        let going = GraphNode::new("transform").status("running").reserve_badges(["edited"]);
        let ended = going.clone().duration("12 s").badge(GraphBadge::new("edited"));
        assert_eq!(drawn(&going), drawn(&ended));
    }

    #[test]
    fn chips_wrap_and_make_the_box_taller() {
        let chips = |count: usize| GraphNode::new("split").items((0..count).map(|_| GraphChip::new("region-1")));
        assert_eq!(drawn(&chips(2)).height, HEIGHT_SHORT + STRIP_LINE);
        assert_eq!(drawn(&chips(5)).height, HEIGHT_SHORT + 2.0 * STRIP_LINE);
        assert_eq!(
            drawn(&chips(40).items_summary("40 regions")).height,
            HEIGHT_SHORT + STRIP_LINE
        );
    }

    #[test]
    fn the_worst_of_an_issue_and_a_badge_edges_the_box() {
        let badge = GraphBadge::new("not installed").tone(BadgeTone::Critical);
        let node = GraphNode::new("upload").issues([Issue::warning("Slow")]).badge(badge);
        assert_eq!(node.issue_edge(None), Some(IssueTone::Critical));
        assert_eq!(GraphNode::new("upload").issue_edge(None), None);
    }

    #[gpui::test]
    fn words_with_a_line_break_are_measured_and_drawn_on_one_line(cx: &mut gpui::TestAppContext) {
        cx.update(sokkel_gpui::init);
        cx.add_empty_window().update(|window, cx| {
            let t = sokkel_gpui::tokens(window, cx);
            let width = |words: &'static str| Face::Title.width(&words.into(), &t, window);
            assert_eq!(width("Fetch\norders"), width("Fetch orders"));
        });
        let node = GraphNode::new("fetch").name("Fetch\r\norders");
        assert!(!node.lines().0.contains('\n'));
    }
}
