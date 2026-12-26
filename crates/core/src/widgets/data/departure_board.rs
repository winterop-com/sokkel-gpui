//! Departure board (sokkel-design `parts/departure-board`): the departures of a station, as the station's board shows
//! them.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, Pixels, Role, SharedString, Window, canvas, div, prelude::*, px};

use super::{LineBadge, line_badge::badge_width};
use crate::widgets::frame::own_width;
use crate::{
    ControlSize, Icon, PaintExt, TextExt, TextRole, Tokens, Weight, col, icons, live, phrase, probe, row, tokens, word,
};

type Mark = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// From this width of its own each row lays its status, stops and operator out in columns.
const WIDE: f32 = 672.0;
/// From this one its sides widen.
const ROOMY: f32 = 768.0;
const GAP: f32 = 12.0;

/// The state of a departure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DepartureStatus {
    #[default]
    OnTime,
    /// Late. [`Departure::expected`] gives the new time.
    Delayed,
    Cancelled,
    /// Replaced, for example by a bus.
    Replaced,
    /// The departure is from another track.
    Changed,
}

/// The color of the time, the mark and the note of a departure, in place of the color from its status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepartureTone {
    Warning,
    Critical,
}

/// One departure of a [`DepartureBoard`].
#[derive(Clone)]
pub struct Departure {
    time: SharedString,
    destination: SharedString,
    expected: Option<SharedString>,
    line: Option<LineBadge>,
    via: Vec<SharedString>,
    track: SharedString,
    status: DepartureStatus,
    note: Option<SharedString>,
    operator: Option<SharedString>,
    mark: Option<(Pixels, Mark)>,
    tone: Option<DepartureTone>,
    status_word: Option<SharedString>,
}

impl Departure {
    /// The time and the destination, as the board writes them.
    pub fn new(time: impl Into<SharedString>, destination: impl Into<SharedString>) -> Self {
        Self {
            time: time.into(),
            destination: destination.into(),
            expected: None,
            line: None,
            via: Vec::new(),
            track: SharedString::default(),
            status: DepartureStatus::default(),
            note: None,
            operator: None,
            mark: None,
            tone: None,
            status_word: None,
        }
    }

    /// The new time of the departure. A departure that was on time becomes late.
    pub fn expected(mut self, time: impl Into<SharedString>) -> Self {
        self.expected = Some(time.into());
        if self.status == DepartureStatus::OnTime {
            self.status = DepartureStatus::Delayed;
        }
        self
    }

    pub fn line(mut self, line: LineBadge) -> Self {
        self.line = Some(line);
        self
    }

    /// The stops on the way.
    pub fn via(mut self, stops: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.via = stops.into_iter().map(Into::into).collect();
        self
    }

    pub fn track(mut self, track: impl Into<SharedString>) -> Self {
        self.track = track.into();
        self
    }

    pub fn status(mut self, status: DepartureStatus) -> Self {
        self.status = status;
        self
    }

    /// The meaning of the status, in place of the stops.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }

    /// The company that operates the departure. It shows at the end of the row if the board is wide.
    pub fn operator(mut self, operator: impl Into<SharedString>) -> Self {
        self.operator = Some(operator.into());
        self
    }

    /// The mark of the operator, `width` wide, in place of its name. A screen reader still reads the name.
    pub fn operator_mark<E: IntoElement>(
        mut self,
        width: impl Into<Pixels>,
        mark: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        let mark: Mark = Rc::new(move |window, cx| mark(window, cx).into_any_element());
        self.mark = Some((width.into(), mark));
        self
    }

    pub fn tone(mut self, tone: DepartureTone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// Its own word in the status column.
    pub fn status_word(mut self, word: impl Into<SharedString>) -> Self {
        self.status_word = Some(word.into());
        self
    }

    fn late(&self) -> Option<&SharedString> {
        self.expected
            .as_ref()
            .filter(|_| self.status == DepartureStatus::Delayed)
    }

    fn mark(&self) -> Option<Icon> {
        use DepartureStatus as Status;
        match (self.status, self.tone) {
            (Status::OnTime | Status::Delayed, None) => None,
            (Status::Replaced, _) => Some(icons::BUS),
            (Status::Cancelled, _) | (_, Some(DepartureTone::Critical)) => Some(icons::TRIANGLE_ALERT),
            _ => Some(icons::INFO),
        }
    }

    fn said(&self, cx: &App) -> Option<SharedString> {
        let own = || match self.status {
            DepartureStatus::OnTime => None,
            DepartureStatus::Delayed => {
                let time = self.expected.as_ref()?;
                Some(phrase(cx, "departureBoard.delayed", &[("time", time.into())]))
            }
            DepartureStatus::Cancelled => Some(word(cx, "departureBoard.cancelled")),
            DepartureStatus::Replaced => Some(word(cx, "departureBoard.replaced")),
            DepartureStatus::Changed => Some(word(cx, "departureBoard.changed")),
        };
        self.status_word.clone().or_else(own)
    }

    /// The note of a troubled departure, or the stops, and whether it is the note.
    fn aside(&self, show_via: bool, cx: &App) -> Option<(SharedString, bool)> {
        let troubled = self.status != DepartureStatus::OnTime || self.tone.is_some();
        if let Some(note) = self.note.clone().filter(|_| troubled) {
            return Some((note, true));
        }
        (show_via && !self.via.is_empty()).then(|| {
            let stops = self.via.join(" \u{b7} ");
            (format!("{} {stops}", word(cx, "departureBoard.via")).into(), false)
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DepartureBoardSize {
    #[default]
    Md,
    /// For a wall screen.
    Lg,
}

#[derive(IntoElement)]
pub struct DepartureBoard {
    id: ElementId,
    departures: Vec<Departure>,
    title: Option<SharedString>,
    track_word: Option<SharedString>,
    empty_word: Option<SharedString>,
    subtitle: Option<SharedString>,
    clock: Option<SharedString>,
    show_via: bool,
    size: DepartureBoardSize,
    fit: bool,
    more: usize,
}

impl DepartureBoard {
    pub fn new(id: impl Into<ElementId>, departures: impl IntoIterator<Item = Departure>) -> Self {
        Self {
            id: id.into(),
            departures: departures.into_iter().collect(),
            title: None,
            track_word: None,
            empty_word: None,
            subtitle: None,
            clock: None,
            show_via: true,
            size: DepartureBoardSize::default(),
            fit: false,
            more: 0,
        }
    }

    /// The title in place of "Departures", such as where boards are side by side.
    pub fn title(mut self, words: impl Into<SharedString>) -> Self {
        self.title = Some(words.into());
        self
    }

    /// The head of the track column, in place of "Track". An empty text leaves the column without a head.
    pub fn track_word(mut self, word: impl Into<SharedString>) -> Self {
        self.track_word = Some(word.into());
        self
    }

    /// The text in place of "No departures".
    pub fn empty_word(mut self, words: impl Into<SharedString>) -> Self {
        self.empty_word = Some(words.into());
        self
    }

    fn track_head(&self, cx: &App) -> SharedString {
        self.track_word
            .clone()
            .unwrap_or_else(|| word(cx, "departureBoard.track"))
    }

    /// A second title beside the first, such as the same word in another language.
    pub fn subtitle(mut self, words: impl Into<SharedString>) -> Self {
        self.subtitle = Some(words.into());
        self
    }

    /// The current time, at the end of the head.
    pub fn clock(mut self, time: impl Into<SharedString>) -> Self {
        self.clock = Some(time.into());
        self
    }

    /// Whether the stops show. A note always shows.
    pub fn show_via(mut self, show: bool) -> Self {
        self.show_via = show;
        self
    }

    pub fn size(mut self, size: DepartureBoardSize) -> Self {
        self.size = size;
        self
    }

    /// Fills the height of its container and shows only the rows that fit. Use it for a wall screen that never scrolls.
    pub fn fit(mut self) -> Self {
        self.fit = true;
        self
    }

    /// The number of departures that the app leaves out. The last line counts them.
    pub fn more(mut self, count: usize) -> Self {
        self.more = count;
        self
    }
}

/// How many of the rows fit `room`, leaving `last` for the line that counts the rest when some are
/// left out.
pub(super) fn rows_that_fit(heights: &[f32], room: f32, last: f32, more: usize) -> usize {
    let fits = |room: f32| {
        let mut used = 0.0;
        heights
            .iter()
            .take_while(|height| {
                used += **height;
                used <= room + 0.5
            })
            .count()
    };
    let all = fits(room);
    if all == heights.len() && more == 0 {
        all
    } else {
        fits(room - last)
    }
}

/// The type a size sets each piece in.
struct Set {
    least: f32,
    pad: f32,
    time: TextRole,
    destination: TextRole,
    aside: TextRole,
    head: TextRole,
    clock: TextRole,
    track_head: TextRole,
    mark: f32,
    glyph: f32,
    badge: ControlSize,
}

const MD: Set = Set {
    least: 40.0,
    pad: 6.0,
    time: TextRole::Body,
    destination: TextRole::Body,
    aside: TextRole::Help,
    head: TextRole::SectionTitle,
    clock: TextRole::SectionTitle,
    track_head: TextRole::Help,
    mark: 24.0,
    glyph: 14.0,
    badge: ControlSize::Md,
};

const LG: Set = Set {
    least: 56.0,
    pad: 8.0,
    time: TextRole::PageTitle,
    destination: TextRole::PageTitle,
    aside: TextRole::Body,
    head: TextRole::PageTitle,
    clock: TextRole::Statistic,
    track_head: TextRole::Body,
    mark: 32.0,
    glyph: 20.0,
    badge: ControlSize::Lg,
};

/// The columns' widths, the same down the board.
#[derive(Clone, Copy, Default)]
struct Columns {
    time: Pixels,
    badge: Pixels,
    destination: Pixels,
    status: Pixels,
    track: Pixels,
    aside: Pixels,
    operator: Pixels,
}

impl Set {
    fn wide(&self, words: &SharedString, role: TextRole, weight: Weight, t: &Tokens, window: &Window) -> Pixels {
        let mut spec = t.role(role);
        spec.weight = t.weight(weight);
        // a pixel over, so that rounding cuts nothing short
        spec.width(words, t, window).ceil() + px(1.0)
    }

    /// Time stands on tighter lines than its role's, two of them when late.
    fn time_line(&self, t: &Tokens) -> f32 {
        t.role(self.time).size * 1.25
    }

    fn columns(&self, board: &DepartureBoard, width: Pixels, t: &Tokens, window: &Window, cx: &App) -> Columns {
        let widest =
            |of: &dyn Fn(&Departure) -> Pixels| board.departures.iter().map(of).max_by(Pixels::cmp).unwrap_or_default();
        let words = |words: &SharedString, role, weight| self.wide(words, role, weight, t, window);
        let gap = t.px(GAP);
        let time = widest(&|one| {
            let planned = words(&one.time, self.time, Weight::Regular);
            one.late()
                .map_or(planned, |late| planned.max(words(late, self.time, Weight::Regular)))
        });
        let badge = widest(&|one| {
            one.line
                .as_ref()
                .map_or(px(0.0), |line| badge_width(line, self.badge, t, window))
        });
        let track = widest(&|one| words(&one.track, self.time, Weight::Semibold));
        let mark = |one: &Departure| one.mark().map_or(px(0.0), |_| t.px(self.mark));
        let lead = [time, badge].into_iter().filter(|width| *width > px(0.0));
        let lead = lead.fold(px(0.0), |sum, width| sum + width + gap);
        if width < t.px(WIDE) {
            let status = widest(&|one| {
                let mark = mark(one);
                let apart = if mark > px(0.0) { t.px(8.0) } else { px(0.0) };
                mark + apart + words(&one.track, self.time, Weight::Semibold)
            });
            return Columns {
                time,
                badge,
                status,
                destination: (width - lead - gap - status).max(px(0.0)),
                ..Default::default()
            };
        }
        let status = widest(&|one| {
            let said = one
                .said(cx)
                .map(|said| words(&said, self.destination, Weight::Semibold));
            match (said, mark(one)) {
                (Some(said), mark) if mark > px(0.0) => said + t.px(8.0) + mark,
                (said, mark) => said.unwrap_or(mark),
            }
        });
        let head = words(&board.track_head(cx), self.track_head, Weight::Regular);
        let track = track.max(head).max(t.px(40.0));
        let operator = widest(&|one| {
            let words = |operator| words(operator, self.aside, Weight::Regular);
            match &one.mark {
                Some((width, _)) => *width,
                None => one.operator.as_ref().map_or(px(0.0), words),
            }
        });
        let set = lead + status + track + operator;
        let gaps = 1 + [status, track, operator]
            .iter()
            .filter(|width| **width > px(0.0))
            .count();
        let free = (width - set - gap * gaps as f32).max(px(0.0));
        Columns {
            time,
            badge,
            destination: free / 2.2,
            status,
            track,
            aside: free * (1.2 / 2.2),
            operator,
        }
    }

    fn row_height(&self, one: &Departure, wide: bool, show_via: bool, t: &Tokens, cx: &App) -> f32 {
        let time = self.time_line(t) * if one.late().is_some() { 2.0 } else { 1.0 };
        let under = if !wide && one.aside(show_via, cx).is_some() {
            t.role(self.aside).line_height
        } else {
            0.0
        };
        let destination = t.role(self.destination).line_height + under;
        // the rule under it
        (time.max(destination).max(self.mark * t.zoom) + self.pad * t.zoom * 2.0)
            .max(self.least * t.zoom)
            .ceil()
            + 1.0
    }
}

impl RenderOnce for DepartureBoard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (own, ruler) = own_width(self.id.clone(), window, cx);
        let own = own.unwrap_or(t.px(WIDE));
        let wide = own >= t.px(WIDE);
        let side = t.px(if own >= t.px(ROOMY) { 16.0 } else { 12.0 });
        let set = match self.size {
            DepartureBoardSize::Md => MD,
            DepartureBoardSize::Lg => LG,
        };
        let columns = set.columns(&self, own - side * 2.0, &t, window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("departure-board.base.{state}.{piece}"));

        let title = self.title.clone().unwrap_or_else(|| word(cx, "departureBoard.title"));
        let heading = row()
            .min_w_0()
            .gap(t.px(8.0))
            .text_role(&t, set.head)
            .child(div().flex_none().weight(&t, Weight::Semibold).child(title.clone()))
            .children(self.subtitle.clone().map(|words| {
                div()
                    .min_w_0()
                    .truncate()
                    .weight(&t, Weight::Regular)
                    .opacity(0.8)
                    .child(words)
            }));
        let clock = self.clock.clone().map(|clock| {
            div()
                .flex_none()
                .text_role(&t, set.clock)
                .weight(&t, Weight::Semibold)
                .tabular()
                .child(clock)
        });
        let head = row()
            .flex_none()
            .px(side)
            .py(t.px(8.0))
            .gap(t.px(GAP))
            .rounded_t(t.radius("surface"))
            .paint(paint("rest", "head"));
        let head = if wide && !self.departures.is_empty() {
            let spans = [columns.time, columns.badge, columns.destination, columns.status];
            let shown = spans.iter().filter(|width| **width > px(0.0)).count();
            let before = spans.into_iter().fold(px(0.0), |sum, width| sum + width);
            head.child(
                heading
                    .flex_none()
                    .w(before + t.px(GAP) * shown.saturating_sub(1) as f32),
            )
            .child(
                div()
                    .flex_none()
                    .w(columns.track)
                    .text_role(&t, set.track_head)
                    .text_center()
                    .child(self.track_head(cx)),
            )
            .child(row().flex_1().min_w_0().justify_end().children(clock))
        } else {
            head.child(heading.flex_1()).children(clock)
        };

        let heights: Vec<f32> = self
            .departures
            .iter()
            .map(|one| set.row_height(one, wide, self.show_via, &t, cx))
            .collect();
        let last = t.role(set.aside).line_height + 12.0 * t.zoom;
        let room = window.use_keyed_state((self.id.clone(), "room"), cx, |_, _| None::<Pixels>);
        let shown = match *room.read(cx) {
            Some(room) if self.fit => rows_that_fit(&heights, room.into(), last, self.more),
            _ => heights.len(),
        };
        let hidden = heights.len() - shown + self.more;
        let measure = self.fit.then(|| {
            canvas(
                move |bounds, window, cx| {
                    let now = bounds.size.height;
                    if room.read(cx).is_none_or(|was| (was - now).abs() > px(0.5)) {
                        window.defer(cx, move |_, cx| {
                            room.update(cx, |room, cx| {
                                *room = Some(now);
                                cx.notify();
                            })
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        });
        let count = shown;
        let rows = self
            .departures
            .iter()
            .zip(&heights)
            .take(shown)
            .enumerate()
            .map(|(nth, (one, height))| {
                let ruled = nth + 1 < count || hidden > 0;
                draw_row(&self, &set, one, nth, wide, &columns, &t, window, cx)
                    .h(px(*height))
                    .px(side)
                    .when(ruled, |el| {
                        el.border_b_1()
                            .border_color(paint("rest", "row").rule.unwrap_or_default())
                    })
            })
            .collect::<Vec<_>>();
        let counted = (hidden > 0).then(|| {
            div()
                .px(side)
                .py(t.px(6.0))
                .text_role(&t, set.aside)
                .paint(paint("rest", "more"))
                .child(phrase(cx, "departureBoard.more", &[("count", hidden.into())]))
        });
        let body = if self.departures.is_empty() {
            div()
                .px(side)
                .py(t.px(24.0))
                .text_center()
                .text_role(&t, TextRole::Body)
                .paint(paint("rest", "empty"))
                .child(
                    self.empty_word
                        .clone()
                        .unwrap_or_else(|| word(cx, "departureBoard.empty")),
                )
                .into_any_element()
        } else {
            col()
                .id("rows")
                .role(Role::List)
                .relative()
                .min_w_0()
                // a box shorter than its rows cuts them
                .min_h_0()
                .overflow_hidden()
                .when(self.fit, |el| el.flex_1())
                .children(measure)
                .children(rows)
                .children(counted)
                .into_any_element()
        };
        col()
            .id(self.id)
            .role(Role::Region)
            .aria_label(title.clone())
            .relative()
            .w_full()
            .min_w_0()
            .when(self.fit, |el| el.h_full())
            .rounded(t.radius("surface"))
            .paint(paint("rest", "container"))
            .child(probe(title))
            .child(ruler)
            .child(head)
            .child(body)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_row(
    board: &DepartureBoard,
    set: &Set,
    one: &Departure,
    nth: usize,
    wide: bool,
    columns: &Columns,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<Div> {
    let paint = |state: &str, piece: &str| t.paint(&format!("departure-board.base.{state}.{piece}"));
    let state = match one.tone {
        Some(DepartureTone::Critical) => "critical",
        _ => "rest",
    };
    let trouble = paint(state, "status").ink.unwrap_or_default();
    let quiet = paint("rest", "via").ink.unwrap_or_default();
    let said = one.said(cx);
    let aside = one.aside(board.show_via, cx);
    let line = px(set.time_line(t));

    let late = one.late().cloned();
    let time = col()
        .flex_none()
        .w(columns.time)
        .text_role(t, set.time)
        .line_height(line)
        .tabular()
        .when(one.tone.is_some(), |el| el.text_color(trouble))
        .child(
            div()
                .when(late.is_some(), |el| el.line_through().text_color(quiet))
                .child(one.time.clone()),
        )
        .children(late.clone().map(|late| div().text_color(trouble).child(late)));
    let badge = (columns.badge > px(0.0)).then(|| {
        row()
            .flex_none()
            .w(columns.badge)
            .children(one.line.clone().map(|line| line.size(set.badge)))
    });
    let words = |words: SharedString, noted: bool| {
        div()
            .min_w_0()
            .truncate()
            .text_role(t, set.aside)
            .text_color(if noted { trouble } else { quiet })
            .child(words)
    };
    let destination = col()
        .flex_none()
        .w(columns.destination)
        .min_w_0()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_role(t, set.destination)
                .weight(t, Weight::Medium)
                .when(one.status == DepartureStatus::Cancelled, |el| {
                    el.line_through().text_color(quiet)
                })
                .child(one.destination.clone()),
        )
        .children(
            aside
                .clone()
                .filter(|_| !wide)
                .map(|(aside, noted)| words(aside, noted)),
        );
    let track = div()
        .flex_none()
        .text_role(t, set.time)
        .weight(t, Weight::Semibold)
        .tabular()
        .when(one.status == DepartureStatus::Changed, |el| el.text_color(trouble))
        .child(one.track.clone());
    let mark = one.mark().map(|icon| {
        let look = paint(state, "mark");
        let mark = row()
            .flex_none()
            .justify_center()
            .size(t.px(set.mark))
            .rounded_full()
            .paint(look)
            .child(icon.size(t.px(set.glyph)));
        if one.tone == Some(DepartureTone::Critical) {
            live(("mark", nth), mark).into_any_element()
        } else {
            mark.into_any_element()
        }
    });
    let status = (columns.status > px(0.0)).then(|| {
        let word = said.clone().filter(|_| wide).map(|said| {
            div()
                .flex_none()
                .text_role(t, set.destination)
                .weight(t, Weight::Semibold)
                .text_color(trouble)
                .child(said)
        });
        row()
            .flex_none()
            .w(columns.status)
            .justify_end()
            .gap(t.px(8.0))
            .children(word)
            .children(mark)
    });
    let name = [
        Some(one.time.clone()),
        late,
        one.line.as_ref().map(LineBadge::said),
        Some(one.destination.clone()),
        Some(one.track.clone()).filter(|track| !track.is_empty()),
        aside.as_ref().map(|(aside, _)| aside.clone()),
        one.operator.clone(),
        said,
    ];
    let name = SharedString::from(name.into_iter().flatten().collect::<Vec<_>>().join(", "));
    let drawn = row()
        .id(("departure", nth))
        .role(Role::ListItem)
        .aria_label(name.clone())
        .relative()
        .flex_none()
        .min_w_0()
        .gap(t.px(GAP))
        .child(probe(name))
        .child(time)
        .children(badge)
        .child(destination);
    if !wide {
        return match status {
            Some(status) => drawn.child(status.child(track)),
            None => drawn.child(track),
        };
    }
    let operator = (columns.operator > px(0.0)).then(|| {
        div()
            .flex_none()
            .w(columns.operator)
            .text_right()
            .text_role(t, set.aside)
            .map(|cell| match &one.mark {
                Some((_, mark)) => cell.flex().justify_end().child(mark(window, cx)),
                None => cell.children(one.operator.clone()),
            })
    });
    drawn
        .children(status)
        .child(row().flex_none().w(columns.track).justify_center().child(track))
        .child(
            div()
                .flex_none()
                .w(columns.aside)
                .min_w_0()
                .children(aside.map(|(aside, noted)| words(aside, noted))),
        )
        .children(operator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancelled_train_stays_so_with_a_time_to_go() {
        let train = Departure::new("12:04", "Juniper").status(DepartureStatus::Cancelled);
        assert_eq!(train.expected("12:09").status, DepartureStatus::Cancelled);
        let late = Departure::new("12:04", "Juniper").expected("12:09");
        assert_eq!(late.status, DepartureStatus::Delayed);
    }

    #[test]
    fn rows_leave_room_for_the_count() {
        let rows = [40.0; 6];
        assert_eq!(rows_that_fit(&rows, 240.0, 28.0, 0), 6);
        assert_eq!(rows_that_fit(&rows, 239.0, 28.0, 0), 5);
        assert_eq!(rows_that_fit(&rows, 220.0, 28.0, 0), 4);
        assert_eq!(rows_that_fit(&rows, 240.0, 28.0, 12), 5, "more beyond those given");
    }

    #[test]
    fn a_status_that_changes_the_journey_has_a_mark() {
        let one = Departure::new("12:05", "Airport");
        assert!(one.mark().is_none());
        assert!(one.clone().expected("12:09").mark().is_none());
        assert_eq!(one.clone().status(DepartureStatus::Replaced).mark(), Some(icons::BUS));
        assert_eq!(one.clone().tone(DepartureTone::Warning).mark(), Some(icons::INFO));
        assert_eq!(one.tone(DepartureTone::Critical).mark(), Some(icons::TRIANGLE_ALERT));
    }
}
