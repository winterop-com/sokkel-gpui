//! Log view (sokkel-ui `LogView`): a log on the background of the terminal, with its times, levels and sources in
//! columns. A bar has the search, the levels, the fold of repeated lines and a button that empties the log.

use std::{collections::HashMap, rc::Rc};

use gpui::{
    AnyElement, App, Div, ElementId, Entity, KeyDownEvent, Pixels, Role, ScrollHandle, SharedString, TextAlign, Window,
    div, point, prelude::*, px,
};

use super::{
    chat::rich_text::{Face, RichText, Wash},
    data::{RowHeights, rows_in_view},
};
use crate::{
    Button, ControlSize, Icon, InputState, PaintExt, SearchField, TextExt, TextRole, Tokens, col, focus, icons,
    numbers, phrase, pressable, ring, row, scrollbar, scrollbar_across, tokens, word,
};

const LINE: f32 = 20.0;
/// Narrower than this, a wrapped line's time, level and source stand over its text.
const FOLDS: f32 = 512.0;
const NUMBER: f32 = 40.0;
const LEVEL: f32 = 56.0;
const GAP: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogLevel {
    Debug,
    Info,
    Warning,
    Error,
}

impl LogLevel {
    pub const ALL: [Self; 4] = [Self::Debug, Self::Info, Self::Warning, Self::Error];

    pub fn key(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// As a line's column says it.
    fn column(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARN",
            Self::Error => "ERROR",
        }
    }

    fn ink(self) -> &'static str {
        match self {
            Self::Debug => "terminal-faint",
            Self::Info => "terminal-muted",
            Self::Warning => "terminal-warning",
            Self::Error => "terminal-critical",
        }
    }

    fn toggle(self) -> (Icon, &'static str) {
        match self {
            Self::Debug => (icons::BUG, "muted-foreground"),
            Self::Info => (icons::INFO, "info-ink"),
            Self::Warning => (icons::TRIANGLE_ALERT, "warning-ink"),
            Self::Error => (icons::CIRCLE_X, "critical-ink"),
        }
    }
}

/// One line of a log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogLine {
    /// The time of the line, as the user reads it: `14:02:11.204`.
    pub at: Option<SharedString>,
    pub level: Option<LogLevel>,
    /// The source of the line: a step, a service or a logger.
    pub source: Option<SharedString>,
    /// Its source is only a name, where the user can press the sources of the other lines. An example is the run itself
    /// among its steps.
    pub plain_source: bool,
    /// A mark before the text, such as the item of a fan-out for the line.
    pub item: Option<SharedString>,
    pub text: SharedString,
    /// Values after the text, as `key=value`.
    pub fields: Vec<(SharedString, SharedString)>,
}

impl LogLine {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn at(mut self, at: impl Into<SharedString>) -> Self {
        self.at = Some(at.into());
        self
    }

    pub fn level(mut self, level: LogLevel) -> Self {
        self.level = Some(level);
        self
    }

    pub fn source(mut self, source: impl Into<SharedString>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// The user cannot press its source, also if [`LogView::on_source`] is set for the others.
    pub fn plain_source(mut self) -> Self {
        self.plain_source = true;
        self
    }

    pub fn item(mut self, item: impl Into<SharedString>) -> Self {
        self.item = Some(item.into());
        self
    }

    pub fn field(mut self, key: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.fields.push((key.into(), value.into()));
        self
    }

    fn repeats(&self, other: &Self) -> bool {
        self.level == other.level && self.source == other.source && self.item == other.item && self.text == other.text
    }
}

/// A line as the log shows it: its position among all the lines, and the number of its repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownLine {
    pub index: usize,
    pub count: usize,
}

/// The filter that selects the lines of a log.
#[derive(Clone, Debug, Default)]
pub struct LogFilter {
    /// The hidden levels. A line without a level always shows.
    pub hidden: Vec<LogLevel>,
    /// Shows only the lines that contain this text. Case has no effect.
    pub text: Option<String>,
    /// Folds each repeat of a line into the first one, which shows the count.
    pub collapse: bool,
}

/// The lines that a log shows. The repeats fold before the filter by level and text, so a count is for the full log.
pub fn shown_lines(lines: &[LogLine], filter: &LogFilter) -> Vec<ShownLine> {
    let mut shown: Vec<ShownLine> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let first = shown
            .iter_mut()
            .filter(|_| filter.collapse)
            .find(|first| lines[first.index].repeats(line));
        match first {
            Some(first) => first.count += 1,
            None => shown.push(ShownLine { index, count: 1 }),
        }
    }
    let wanted = filter.text.as_deref().map(|text| text.trim().to_lowercase());
    shown.retain(|shown| {
        let line = &lines[shown.index];
        line.level.is_none_or(|level| !filter.hidden.contains(&level))
            && wanted
                .as_ref()
                .is_none_or(|wanted| line.text.to_lowercase().contains(wanted.as_str()))
    });
    shown
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type Turn = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
type Levels = Rc<dyn Fn(&Vec<LogLevel>, &mut Window, &mut App)>;
type Source = Rc<dyn Fn(&LogLine, &mut Window, &mut App)>;

struct LogState {
    scroll: ScrollHandle,
    /// The newest line stays in view.
    pinned: bool,
    reach: Pixels,
    /// How tall each wrapped line came out, by its index, in this width.
    heights: HashMap<usize, Pixels>,
    width: Pixels,
    collapse: bool,
}

/// The log. It fills the height of its container.
#[derive(IntoElement)]
pub struct LogView {
    id: ElementId,
    lines: Rc<Vec<LogLine>>,
    follow: bool,
    wrap: bool,
    numbered: bool,
    framed: bool,
    search: Option<Entity<InputState>>,
    filter: bool,
    hidden: Vec<LogLevel>,
    collapse: Option<bool>,
    empty: Option<SharedString>,
    on_levels: Option<Levels>,
    on_collapse: Option<Turn>,
    on_clear: Option<Act>,
    on_source: Option<Source>,
    on_follow: Option<Turn>,
}

impl LogView {
    pub fn new(id: impl Into<ElementId>, lines: Rc<Vec<LogLine>>) -> Self {
        Self {
            id: id.into(),
            lines,
            follow: false,
            wrap: false,
            numbered: true,
            framed: true,
            search: None,
            filter: false,
            hidden: Vec::new(),
            collapse: None,
            empty: None,
            on_levels: None,
            on_collapse: None,
            on_clear: None,
            on_source: None,
            on_follow: None,
        }
    }

    /// Keeps the newest line in view when lines arrive, until the user scrolls away from it.
    pub fn follow(mut self, follow: bool) -> Self {
        self.follow = follow;
        self
    }

    /// Wraps long lines. Without it, they continue past the end.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    pub fn unnumbered(mut self) -> Self {
        self.numbered = false;
        self
    }

    /// Square corners, for a log that goes from edge to edge.
    pub fn unframed(mut self) -> Self {
        self.framed = false;
        self
    }

    /// A search field above the log. The lines show a mark on its words.
    pub fn search(mut self, words: &Entity<InputState>) -> Self {
        self.search = Some(words.clone());
        self
    }

    /// The search hides the lines that do not contain its words. Without it, all lines show, with marks on the words.
    pub fn filter(mut self) -> Self {
        self.filter = true;
        self
    }

    /// The hidden levels. Use it together with [`LogView::on_levels`].
    pub fn hidden(mut self, levels: impl IntoIterator<Item = LogLevel>) -> Self {
        self.hidden = levels.into_iter().collect();
        self
    }

    /// Adds a toggle for each level, with its count. Called with the levels that are hidden after the change.
    pub fn on_levels(mut self, change: impl Fn(&Vec<LogLevel>, &mut Window, &mut App) + 'static) -> Self {
        self.on_levels = Some(Rc::new(change));
        self
    }

    /// Whether repeated lines fold into one line with a count, when the app controls it. Without it, the log controls
    /// this itself.
    pub fn collapse(mut self, collapse: bool) -> Self {
        self.collapse = Some(collapse);
        self
    }

    /// Adds the toggle that folds repeated lines. Called with the new state.
    pub fn on_collapse(mut self, turn: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_collapse = Some(Rc::new(turn));
        self
    }

    /// Adds a button that empties the log. The app must remove its lines.
    pub fn on_clear(mut self, clear: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_clear = Some(Rc::new(clear));
        self
    }

    /// Makes the source of each line a button, such as the name of a step that opens the step.
    pub fn on_source(mut self, open: impl Fn(&LogLine, &mut Window, &mut App) + 'static) -> Self {
        self.on_source = Some(Rc::new(open));
        self
    }

    /// Called when the user scrolls away from the newest line of a log that follows, and when they return to it.
    pub fn on_follow(mut self, turn: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_follow = Some(Rc::new(turn));
        self
    }

    /// The text when there are no lines.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }

    fn bar(&self, collapse: bool, state: &Entity<LogState>, t: &Tokens, cx: &App) -> Option<Div> {
        let any =
            self.on_clear.is_some() || self.on_collapse.is_some() || self.on_levels.is_some() || self.search.is_some();
        let clear = self.on_clear.clone().map(|clear| {
            Button::new("clear", word(cx, "logView.clear"))
                .outline()
                .size(ControlSize::Xs)
                .on_click(move |_, window, cx| clear(window, cx))
        });
        let fold = self.on_collapse.clone().map(|turn| {
            let (state, held) = (state.clone(), self.collapse.is_some());
            Button::new("collapse", word(cx, "logView.collapse"))
                .outline()
                .size(ControlSize::Xs)
                .pressed(collapse)
                .on_click(move |_, window, cx| {
                    if !held {
                        state.update(cx, |state, _| state.collapse = !collapse);
                    }
                    turn(&!collapse, window, cx);
                })
        });
        let levels = self.on_levels.clone().map(|change| {
            let toggles = LogLevel::ALL.into_iter().filter_map(|level| {
                let count = self.lines.iter().filter(|line| line.level == Some(level)).count();
                let on = !self.hidden.contains(&level);
                // debug lines are rare: their toggle shows while there are some, or while it hides them
                if level == LogLevel::Debug && count == 0 && on {
                    return None;
                }
                let (icon, ink) = level.toggle();
                let (hidden, change) = (self.hidden.clone(), change.clone());
                let name = word(cx, &format!("logView.level.{}", level.key()));
                let toggle = Button::new(level.key(), numbers::number(count as f64, cx))
                    .named(name)
                    .ghost()
                    .size(ControlSize::Xs)
                    .icon(icon)
                    .icon_ink(t.color(if on { ink } else { "faint" }))
                    .pressed(on)
                    .on_click(move |_, window, cx| {
                        let next = LogLevel::ALL
                            .into_iter()
                            .filter(|each| hidden.contains(each) != (*each == level))
                            .collect();
                        change(&next, window, cx);
                    });
                Some(toggle)
            });
            row()
                .id("levels")
                .role(Role::Group)
                .aria_label(word(cx, "logView.levels"))
                .flex_none()
                .gap(px(2.0))
                .children(toggles)
        });
        let search = self.search.as_ref().map(|words| {
            let field = SearchField::new(words)
                .placeholder(word(cx, "logView.filter"))
                .size(ControlSize::Sm)
                .shortcut(false);
            div().w(px(176.0)).max_w_full().child(field)
        });
        any.then(|| {
            row()
                .flex_none()
                .flex_wrap()
                .gap(px(6.0))
                .pb(px(6.0))
                .when(!self.framed, |bar| bar.px(px(8.0)).pt(px(6.0)))
                .children(clear)
                .children(fold)
                .child(div().flex_1())
                .children(search)
                .children(levels)
        })
    }
}

/// How wide each column is, its gap in it; nothing where no line has one.
#[derive(Clone, Copy)]
struct Columns {
    number: f32,
    at: f32,
    level: f32,
    source: f32,
    digit: f32,
    folds: bool,
}

/// Where `wanted` stands in `text`, whatever its case.
fn matches(text: &str, wanted: &str) -> Vec<std::ops::Range<usize>> {
    let (low, wanted) = (text.to_lowercase(), wanted.trim().to_lowercase());
    // a letter whose other case is longer moves what follows it
    if wanted.is_empty() || low.len() != text.len() {
        return Vec::new();
    }
    low.match_indices(&wanted)
        .map(|(at, found)| at..at + found.len())
        .collect()
}

/// What the rows are drawn from.
struct Lines {
    all: Rc<Vec<LogLine>>,
    shown: Vec<ShownLine>,
    columns: Columns,
    wanted: String,
    wrap: bool,
    on_source: Option<Source>,
}

impl Lines {
    fn row(&self, nth: usize, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let ShownLine { index, count } = self.shown[nth];
        let line = &self.all[index];
        let columns = self.columns;
        let ink = |key: &str| t.color(key);
        let cell = |width: f32| div().flex_none().w(px(width)).pr(px(GAP)).whitespace_nowrap();
        let number = (columns.number > 0.0).then(|| {
            cell(columns.number)
                .text_align(TextAlign::Right)
                .text_color(ink("terminal-faint"))
                .child((index + 1).to_string())
        });
        let at = (columns.at > 0.0).then(|| {
            cell(columns.at)
                .text_color(ink("terminal-muted"))
                .children(line.at.clone())
        });
        let level = (columns.level > 0.0).then(|| {
            cell(columns.level).children(
                line.level
                    .map(|level| div().text_color(ink(level.ink())).child(level.column())),
            )
        });
        let source = (columns.source > 0.0).then(|| {
            let cell = cell(columns.source).text_color(ink("terminal-accent"));
            match (&line.source, &self.on_source) {
                (Some(source), Some(open)) if !line.plain_source => {
                    let (open, line) = (open.clone(), line.clone());
                    let (face, focus) = pressable("source", source.clone(), window, cx);
                    let outline = crate::focus_outline(t);
                    cell.child(
                        face.flex_none()
                            .hover(|face| face.underline())
                            .child(source.clone())
                            .when(focus.visible, |face| {
                                face.child(ring(outline, t.length("radius-mini"), px(0.0)))
                            })
                            .on_click(move |_, window, cx| open(&line, window, cx)),
                    )
                }
                (source, _) => cell.children(source.clone()),
            }
        });
        let face = |key: &str| Face::new(t.mono(400.0), ink(key));
        let body = face(match line.level {
            Some(LogLevel::Error) => "terminal-critical",
            _ => "terminal-foreground",
        });
        let mut spec = t.role(TextRole::Help);
        spec.size *= t.mono_scale(spec.size);
        spec.line_height = LINE;
        let mut text = RichText::new("text", spec);
        if let Some(item) = &line.item {
            text.push(&format!("[{item}] "), &face("terminal-accent"));
        }
        let words = text.push(&line.text, &body);
        for range in matches(&line.text, &self.wanted) {
            text.wash(Wash {
                range: words.start + range.start..words.start + range.end,
                color: t.color_at("terminal-accent", 0.3),
                radius: t.length("radius-mini"),
                past: 0.0,
                scale: 1.0,
            });
        }
        for (key, value) in &line.fields {
            text.push(&format!(" {key}={value}"), &face("terminal-faint"));
        }
        if !self.wrap {
            text = text.no_wrap();
        }
        let times = (count > 1).then(|| {
            div()
                .id("count")
                .role(Role::Label)
                .aria_label(phrase(cx, "logView.repeated", &[("count", count.into())]))
                .flex_none()
                .h(px(LINE))
                .ml(px(8.0))
                .px(px(6.0))
                .rounded_full()
                .bg(ink("terminal-bar"))
                .text_color(ink("terminal-muted"))
                .child(numbers::number(count as f64, cx))
        });
        let told = div()
            .flex()
            .items_start()
            .min_w_0()
            .child(div().min_w_0().when(!self.wrap, |text| text.flex_none()).child(text))
            .children(times);
        let line = div()
            .id(("line", index))
            .role(Role::ListItem)
            .w_full()
            .hover(|line| line.bg(ink("terminal-bar")));
        if columns.folds {
            let head = div()
                .flex()
                .when(columns.number == 0.0, |head| head.pl(px(GAP)))
                .children(number)
                .children(at)
                .children(level)
                .children(source);
            return line
                .pb(px(4.0))
                .child(head)
                .child(told.pl(px(columns.number.max(GAP))).pr(px(GAP)))
                .into_any_element();
        }
        line.flex()
            .items_start()
            .when(columns.number == 0.0, |line| line.pl(px(GAP)))
            .children(number)
            .children(at)
            .children(level)
            .children(source)
            .child(told.flex_1().pr(px(GAP)))
            .into_any_element()
    }

    /// As wide as the longest line, for a log that scrolls sideways.
    fn width(&self) -> f32 {
        let Columns {
            number,
            at,
            level,
            source,
            ..
        } = self.columns;
        let longest = self.shown.iter().map(|shown| {
            let line = &self.all[shown.index];
            let item = line.item.as_ref().map_or(0, |item| item.chars().count() + 3);
            let fields = line.fields.iter();
            let fields: usize = fields.map(|(k, v)| k.chars().count() + v.chars().count() + 2).sum();
            let count = if shown.count > 1 { 6 } else { 0 };
            item + line.text.chars().count() + fields + count
        });
        let chars = longest.max().unwrap_or(0) as f32;
        number.max(GAP) + at + level + source + (chars * self.columns.digit).ceil() + GAP
    }
}

impl RenderOnce for LogView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        window.with_id(id, |window| self.draw(window, cx))
    }
}

impl LogView {
    fn draw(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let state = window.use_keyed_state("log", cx, |_, _| LogState {
            scroll: ScrollHandle::new(),
            pinned: true,
            reach: px(0.0),
            heights: HashMap::new(),
            width: px(0.0),
            collapse: false,
        });
        let collapse = self.collapse.unwrap_or(state.read(cx).collapse);
        let bar = self.bar(collapse, &state, &t, cx);
        let wanted = self.search.as_ref().map(|words| words.read(cx).value().to_string());
        let wanted = wanted.unwrap_or_default();
        let filter = LogFilter {
            hidden: self.hidden.clone(),
            text: (self.filter && !wanted.trim().is_empty()).then(|| wanted.clone()),
            collapse,
        };
        let shown = shown_lines(&self.lines, &filter);

        // the log is left when it is not at its end though nothing was added
        let scroll = state.read(cx).scroll.clone();
        let reach = scroll.max_offset().y;
        let end = reach + scroll.offset().y < px(8.0);
        let (was, grew) = (state.read(cx).pinned, (state.read(cx).reach - reach).abs() > px(0.5));
        let pinned = if grew { was || end } else { end };
        state.update(cx, |state, _| {
            state.pinned = pinned;
            state.reach = reach;
        });
        if self.follow {
            if pinned {
                scroll.scroll_to_bottom();
            }
            if let Some(told) = self.on_follow.clone().filter(|_| pinned != was) {
                window.defer(cx, move |window, cx| told(&pinned, window, cx));
            }
        }

        let (width, ruler) = crate::own_width("log", window, cx);
        let width = width.unwrap_or(px(800.0));
        let digit = {
            let system = window.text_system();
            let font = system.resolve_font(&gpui::font(t.mono(400.0)));
            let size = t.role(TextRole::Help).size;
            f32::from(
                system
                    .ch_advance(font, px(size * t.mono_scale(size)))
                    .unwrap_or(px(7.0)),
            )
        };
        let widest = |text: fn(&LogLine) -> Option<&SharedString>| {
            let chars = self
                .lines
                .iter()
                .filter_map(text)
                .map(|text| text.chars().count())
                .max();
            chars.map_or(0.0, |chars| (chars as f32 * digit).ceil() + GAP)
        };
        let columns = Columns {
            number: if self.numbered { NUMBER } else { 0.0 },
            at: widest(|line| line.at.as_ref()),
            level: if self.lines.iter().any(|line| line.level.is_some()) {
                LEVEL
            } else {
                0.0
            },
            source: widest(|line| line.source.as_ref()),
            digit,
            folds: self.wrap && width < px(FOLDS),
        };
        let quiet = if self.lines.is_empty() {
            Some(self.empty.clone().unwrap_or_else(|| word(cx, "logView.empty")))
        } else if shown.is_empty() {
            Some(word(cx, "logView.noMatch"))
        } else {
            None
        };
        let quiet = quiet.map(|words| div().px(px(GAP)).text_color(t.color("terminal-muted")).child(words));
        let lines = Lines {
            all: self.lines.clone(),
            shown,
            columns,
            wanted,
            wrap: self.wrap,
            on_source: self.on_source.clone(),
        };
        let heights = if self.wrap {
            state.update(cx, |state, _| {
                if state.width != width {
                    state.width = width;
                    state.heights.clear();
                }
            });
            let known = &state.read(cx).heights;
            let least = px(if columns.folds { LINE * 2.0 + 4.0 } else { LINE });
            RowHeights::each(
                lines
                    .shown
                    .iter()
                    .map(|line| known.get(&line.index).copied().unwrap_or(least)),
            )
        } else {
            RowHeights::Even(lines.shown.len(), px(LINE))
        };
        let across = px(lines.width());
        let indexes: Vec<usize> = lines.shown.iter().map(|line| line.index).collect();
        let mut rows = rows_in_view(heights, move |range, _, window, cx| {
            let t = tokens(window, cx);
            range
                .map(|nth| {
                    window.with_id(("line", lines.shown[nth].index), |window| {
                        lines.row(nth, &t, window, cx)
                    })
                })
                .collect()
        });
        if self.wrap {
            let state = state.clone();
            rows = rows.measured(move |nth, height, window, cx| {
                let (state, index) = (state.clone(), indexes[nth]);
                window.defer(cx, move |_, cx| {
                    state.update(cx, |state, cx| {
                        state.heights.insert(index, height);
                        cx.notify();
                    })
                });
            });
        }

        let ground_focus = focus("ground", window, cx);
        let radius = if self.framed { t.radius("surface") } else { px(0.0) };
        let keys = scroll.clone();
        let area = col()
            .id("lines")
            .role(Role::Log)
            .size_full()
            .py(px(8.0))
            .overflow_y_scroll()
            .when(!self.wrap, |area| area.overflow_x_scroll())
            .track_scroll(&scroll)
            .track_focus(&ground_focus.handle.tab_stop(true))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let page = keys.bounds().size.height - px(LINE * 2.0);
                let by = match event.keystroke.key.as_str() {
                    "up" => px(LINE * 2.0),
                    "down" => px(LINE * -2.0),
                    "pageup" => page,
                    "pagedown" => -page,
                    "home" => keys.max_offset().y,
                    "end" => -keys.max_offset().y,
                    _ => return,
                };
                cx.stop_propagation();
                let to = (keys.offset().y + by).clamp(-keys.max_offset().y, px(0.0));
                keys.set_offset(point(keys.offset().x, to));
                window.refresh();
            })
            .children(quiet)
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .when(!self.wrap, |lines| lines.min_w(across))
                    .child(rows),
            );
        let jump = (self.follow && !pinned).then(|| {
            let (face, focus) = pressable("jump", word(cx, "logView.jump"), window, cx);
            let scroll = scroll.clone();
            face.absolute()
                .right(px(12.0))
                .bottom(px(12.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(12.0))
                .py(px(4.0))
                .rounded_full()
                .elevation(&t, "pop")
                .bg(t.color("terminal-bar"))
                .text_color(t.color("terminal-foreground"))
                .text_role(&t, TextRole::Help)
                .hover(|face| face.bg(t.color("terminal-bar").blend(t.color_at("terminal-muted", 0.3))))
                .child(icons::ARROW_DOWN.size(px(14.0)))
                .child(word(cx, "logView.jump"))
                .when(focus.visible, |face| {
                    face.child(ring(crate::focus_outline(&t), px(14.0), px(0.0)))
                })
                .on_click(move |_, window, _| {
                    scroll.scroll_to_bottom();
                    window.refresh();
                })
        });
        let ground = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .rounded(radius)
            .bg(t.color("terminal"))
            .text_color(t.color("terminal-foreground"))
            .code_role(&t, TextRole::Help)
            .line_height(px(LINE))
            .child(ruler)
            .child(area)
            .child(scrollbar("down", &scroll, &t))
            .when(!self.wrap, |ground| {
                ground.child(scrollbar_across("across", &scroll, &t))
            })
            .when(ground_focus.visible, |ground| {
                let mut inside = crate::focus_outline(&t);
                inside.offset = -inside.width;
                ground.child(ring(inside, radius, px(0.0)))
            })
            .children(jump);
        col()
            .id(self.id)
            .relative()
            .size_full()
            .min_h_0()
            .children(bar)
            .child(ground)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> Vec<LogLine> {
        vec![
            LogLine::new("started").level(LogLevel::Info),
            LogLine::new("retrying").level(LogLevel::Warning),
            LogLine::new("retrying").level(LogLevel::Warning),
            LogLine::new("Retrying gave up").level(LogLevel::Error),
            LogLine::new("a line with no level"),
        ]
    }

    fn shown(filter: LogFilter) -> Vec<(usize, usize)> {
        shown_lines(&log(), &filter)
            .iter()
            .map(|l| (l.index, l.count))
            .collect()
    }

    #[test]
    fn repeats_fold_into_their_first() {
        let folded = shown(LogFilter {
            collapse: true,
            ..Default::default()
        });
        assert_eq!(folded, [(0, 1), (1, 2), (3, 1), (4, 1)]);
    }

    #[test]
    fn levels_and_words_pick_lines() {
        let hidden = vec![LogLevel::Warning];
        let left = shown(LogFilter {
            hidden,
            ..Default::default()
        });
        assert_eq!(left, [(0, 1), (3, 1), (4, 1)]);
        let text = Some("retry".into());
        let left = shown(LogFilter {
            text,
            ..Default::default()
        });
        assert_eq!(left, [(1, 1), (2, 1), (3, 1)]);
    }

    #[test]
    fn matches_ignore_case() {
        assert_eq!(matches("Retry, then retry", "retry"), [0..5, 12..17]);
        assert!(matches("Retry", " ").is_empty());
    }
}
