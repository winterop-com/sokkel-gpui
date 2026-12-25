//! Two versions of a text as one list of lines (after sokkel-ui's `DiffView`, which has no spec).

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, FontWeight, SharedString, TextRun, Window, div, prelude::*, px};

use super::code_block::code_frame;
use crate::parts::pressable;
use crate::{
    RowHeights, TextExt, TextRole, Tokens, Weight, focus, icons, phrase, row, rows_in_view, scroll_state,
    scrollbar_across, tokens, word,
};

/// The most pairs of lines compared for the longest run two texts share: past it, what differs
/// between their ends is replaced as a whole.
const MAX_PAIRS: usize = 4_000_000;

/// The most characters of a line that are drawn.
const MAX_LINE: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Added,
    Removed,
}

/// One line of a diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: SharedString,
}

/// A row of a folded diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffRow {
    /// The line at this index.
    Line(usize),
    /// So many unchanged lines from `start` on, in one row.
    Fold { start: usize, count: usize },
}

fn lines_of(text: &str) -> Vec<&str> {
    match text {
        "" => Vec::new(),
        text => text.strip_suffix('\n').unwrap_or(text).split('\n').collect(),
    }
}

/// The lines that turn `before` into `after`, by the longest run of lines the two share.
pub fn diff_lines(before: &str, after: &str) -> Vec<DiffLine> {
    let (a, b) = (lines_of(before), lines_of(after));
    let line = |kind, text: &str| DiffLine {
        kind,
        text: SharedString::from(text.to_owned()),
    };
    let head = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let mut out: Vec<DiffLine> = a[..head].iter().map(|text| line(DiffKind::Same, text)).collect();
    let (mut a, mut b) = (&a[head..], &b[head..]);
    let too_many = |a: &[&str], b: &[&str]| (a.len() + 1).saturating_mul(b.len() + 1) > MAX_PAIRS;
    let mut tail: &[&str] = &[];
    if too_many(a, b) {
        let same = a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count();
        (a, tail) = a.split_at(a.len() - same);
        b = &b[..b.len() - same];
    }
    let (mut i, mut j) = (0, 0);
    if !too_many(a, b) {
        // a number for each line, so that no two texts are compared twice
        let mut numbers = HashMap::new();
        let mut number = |text| {
            let next = numbers.len() as u32;
            *numbers.entry(text).or_insert(next)
        };
        let x: Vec<u32> = a.iter().map(|text| number(*text)).collect();
        let y: Vec<u32> = b.iter().map(|text| number(*text)).collect();
        let cols = y.len() + 1;
        let mut shared = vec![0_u32; (x.len() + 1) * cols];
        for i in (0..x.len()).rev() {
            for j in (0..y.len()).rev() {
                shared[i * cols + j] = if x[i] == y[j] {
                    shared[(i + 1) * cols + j + 1] + 1
                } else {
                    shared[(i + 1) * cols + j].max(shared[i * cols + j + 1])
                };
            }
        }
        while i < x.len() && j < y.len() {
            if x[i] == y[j] {
                out.push(line(DiffKind::Same, a[i]));
                i += 1;
                j += 1;
            } else if shared[(i + 1) * cols + j] >= shared[i * cols + j + 1] {
                out.push(line(DiffKind::Removed, a[i]));
                i += 1;
            } else {
                out.push(line(DiffKind::Added, b[j]));
                j += 1;
            }
        }
    }
    out.extend(a[i..].iter().map(|text| line(DiffKind::Removed, text)));
    out.extend(b[j..].iter().map(|text| line(DiffKind::Added, text)));
    out.extend(tail.iter().map(|text| line(DiffKind::Same, text)));
    out
}

/// The rows of a diff with each run of unchanged lines more than `context` lines from any change
/// folded into one. A run whose start is in `opened` is drawn whole, and so is a run of one line,
/// since its row would take the same room.
pub fn fold_diff(lines: &[DiffLine], context: usize, opened: &BTreeSet<usize>) -> Vec<DiffRow> {
    let mut near = vec![false; lines.len()];
    let mut last = None;
    for (at, line) in lines.iter().enumerate() {
        if line.kind != DiffKind::Same {
            last = Some(at);
        }
        near[at] = last.is_some_and(|last| at - last <= context);
    }
    let mut next = None;
    for (at, line) in lines.iter().enumerate().rev() {
        if line.kind != DiffKind::Same {
            next = Some(at);
        }
        near[at] |= next.is_some_and(|next| next - at <= context);
    }
    let mut rows = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let count = near[at..].iter().take_while(|near| !**near).count();
        if count > 1 && !opened.contains(&at) {
            rows.push(DiffRow::Fold { start: at, count });
        } else {
            rows.extend((at..at + count).map(DiffRow::Line));
        }
        at += count;
        if at < lines.len() {
            rows.push(DiffRow::Line(at));
            at += 1;
        }
    }
    rows
}

/// How many lines were added and how many removed.
pub fn diff_counts(lines: &[DiffLine]) -> (usize, usize) {
    let of = |kind| lines.iter().filter(|line| line.kind == kind).count();
    (of(DiffKind::Added), of(DiffKind::Removed))
}

/// A line as it is drawn: no longer than `MAX_LINE`, its tabs as spaces.
fn drawn(text: &str) -> SharedString {
    let text = text.trim_end_matches('\r');
    let cut = text.char_indices().nth(MAX_LINE).map(|(at, _)| at);
    let shown = match cut {
        Some(at) => format!("{}\u{2026}", &text[..at]),
        None => text.to_owned(),
    };
    shown.replace('\t', "        ").into()
}

#[derive(Clone)]
struct Kept {
    before: SharedString,
    after: SharedString,
    lines: Rc<Vec<DiffLine>>,
    longest: SharedString,
    opened: BTreeSet<usize>,
}

impl Kept {
    fn new(before: SharedString, after: SharedString) -> Self {
        let lines = Rc::new(diff_lines(&before, &after));
        let longest = lines.iter().map(|line| drawn(&line.text));
        let longest = longest.max_by_key(|text| text.chars().count()).unwrap_or_default();
        Self {
            before,
            after,
            lines,
            longest,
            opened: BTreeSet::new(),
        }
    }
}

/// Two versions of a text as one list of lines, the removed ones marked `-` and the added ones `+`,
/// with a count of each. Without a title the counts float at its top end. Unchanged lines far from
/// a change fold into a row that opens them.
#[derive(IntoElement)]
pub struct DiffView {
    id: ElementId,
    before: SharedString,
    after: SharedString,
    title: Option<SharedString>,
    small: bool,
    context: usize,
    unchanged: Option<SharedString>,
    actions: Vec<AnyElement>,
}

impl DiffView {
    pub fn new(id: impl Into<ElementId>, before: impl Into<SharedString>, after: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            before: before.into(),
            after: after.into(),
            title: None,
            small: false,
            context: 3,
            unchanged: None,
            actions: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// How many unchanged lines stay drawn on each side of a change; `usize::MAX` draws every line.
    pub fn context(mut self, lines: usize) -> Self {
        self.context = lines;
        self
    }

    /// Said in place of the counts when the two texts are the same.
    pub fn unchanged(mut self, words: impl Into<SharedString>) -> Self {
        self.unchanged = Some(words.into());
        self
    }

    /// Drawn after the counts, such as a [`CopyButton`](crate::CopyButton).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for DiffView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id;
        let state = window.use_keyed_state((id.clone(), "diff"), cx, |_, _| None::<Kept>);
        let kept = match state.read(cx) {
            Some(kept) if kept.before == self.before && kept.after == self.after => kept.clone(),
            _ => {
                let kept = Kept::new(self.before, self.after);
                state.update(cx, |state, _| *state = Some(kept.clone()));
                kept
            }
        };
        let lines = kept.lines;
        let rows = fold_diff(&lines, self.context, &kept.opened);

        let role = if self.small { TextRole::Xs } else { TextRole::Body };
        let spec = t.role(role);
        let (size, height) = (px(spec.size * t.mono_scale(spec.size)), px(spec.size * 1.625));
        let pad = px(if self.small { 10.0 } else { 12.0 });
        let run = TextRun {
            len: kept.longest.len(),
            font: gpui::font(t.mono(400.0)),
            color: t.color("foreground"),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let longest = window.text_system().shape_line(kept.longest, size, &[run], None).width;

        let focus = focus((id.clone(), "code"), window, cx);
        let scroll = scroll_state(id.clone(), window, cx);
        let (added, removed) = diff_counts(&lines);
        let counts = row()
            .flex_none()
            .gap(px(8.0))
            .text_role(&t, TextRole::Xs)
            .text_color(t.color("muted-foreground"))
            .map(|el| match (added, removed) {
                (0, 0) => el.child(self.unchanged.unwrap_or_else(|| word(cx, "diffView.unchanged"))),
                _ => el
                    .font_family(t.mono(400.0))
                    .when(added > 0, |el| {
                        el.child(div().text_color(t.color("good")).child(format!("+{added}")))
                    })
                    .when(removed > 0, |el| {
                        el.child(div().text_color(t.color("critical")).child(format!("-{removed}")))
                    }),
            });

        let titled = self.title.is_some();
        let heights = RowHeights::Even(rows.len(), height);
        let (part, ink) = (id.clone(), t.clone());
        let body = rows_in_view(heights, move |shown, _, window, cx| {
            let t = &ink;
            let draw = |row: &DiffRow| match *row {
                DiffRow::Line(at) => line_row(&lines[at], t).h(height).into_any_element(),
                DiffRow::Fold { start, count } => {
                    let state = state.clone();
                    let words = phrase(cx, "diffView.folded", &[("count", count.into())]);
                    let (face, focus) = pressable((part.clone(), start.to_string()), words.clone(), window, cx);
                    let strong = |el: gpui::StyleRefinement| el.bg(t.color("muted")).text_color(t.color("foreground"));
                    face.w_full()
                        .h(height)
                        .flex()
                        .items_center()
                        .pl(px(28.0))
                        .font_family(t.sans(400.0))
                        .text_size(px(spec.size))
                        .bg(t.color_at("muted", 0.6))
                        .text_color(t.color("muted-foreground"))
                        .hover(strong)
                        .when(focus.visible, |el| {
                            el.bg(t.color("muted")).text_color(t.color("foreground"))
                        })
                        .child(
                            div()
                                .absolute()
                                .left(px(8.0))
                                .top((height - px(14.0)) / 2.0)
                                .child(icons::UNFOLD_VERTICAL.size(px(14.0))),
                        )
                        .child(words)
                        .on_click(move |_, _, cx| {
                            state.update(cx, |kept, cx| {
                                if let Some(kept) = kept {
                                    kept.opened.insert(start);
                                }
                                cx.notify();
                            });
                        })
                        .into_any_element()
                }
            };
            rows[shown].iter().map(draw).collect()
        });
        let content = div()
            .id((id.clone(), "scroll"))
            .track_focus(&focus.handle.clone().tab_stop(true))
            .track_scroll(&scroll)
            .overflow_x_scroll()
            .pb(pad)
            .pt(if titled { pad - px(4.0) } else { pad })
            .font_family(t.mono(400.0))
            .text_size(size)
            .line_height(height)
            .text_color(t.color("foreground"))
            .child(div().min_w_full().w(longest + px(28.0) + pad).min_h(height).child(body));

        let corner = px(if self.small { 6.0 } else { 8.0 });
        let actions = (!self.actions.is_empty()).then(|| row().flex_none().gap(px(4.0)).children(self.actions));
        let frame = code_frame(&t, focus.visible, false);
        let (head, over) = match self.title {
            Some(title) => {
                let title = div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family(t.mono(500.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(size)
                    .child(title);
                let head = row()
                    .relative()
                    .gap(px(8.0))
                    .px(pad)
                    .pt(pad)
                    .text_role(&t, role)
                    .weight(&t, Weight::Medium)
                    .child(title)
                    .child(counts)
                    .children(actions.map(|actions| actions.my(px(-4.0)).mr(px(-6.0))));
                (Some(head), None)
            }
            None => {
                let over = row()
                    .absolute()
                    .top(corner)
                    .right(corner)
                    .gap(px(8.0))
                    .py(px(2.0))
                    .pl(px(8.0))
                    .pr(px(if actions.is_some() { 2.0 } else { 8.0 }))
                    .rounded(t.radius("control").min(px(10.0)))
                    .bg(t.color_at("background", 0.9))
                    .border_1()
                    .border_color(t.color_at("foreground", 0.1))
                    .child(counts)
                    .children(actions);
                (None, Some(over))
            }
        };
        frame
            .id(id.clone())
            .children(head)
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .child(content)
                    .child(scrollbar_across((id, "bar"), &scroll, &t)),
            )
            .children(over)
    }
}

fn line_row(line: &DiffLine, t: &Tokens) -> gpui::Div {
    let (mark, tone) = match line.kind {
        DiffKind::Same => return div().pl(px(28.0)).whitespace_nowrap().child(drawn(&line.text)),
        DiffKind::Added => ("+", "good"),
        DiffKind::Removed => ("\u{2212}", "critical"),
    };
    div()
        .relative()
        .pl(px(28.0))
        .whitespace_nowrap()
        .bg(t.color_at(tone, 0.12))
        .child(
            div()
                .absolute()
                .left(px(12.0))
                .top_0()
                .text_color(t.color(tone))
                .child(mark),
        )
        .child(drawn(&line.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(before: &str, after: &str) -> Vec<String> {
        let lines = diff_lines(before, after).into_iter().map(|line| {
            let mark = match line.kind {
                DiffKind::Same => ' ',
                DiffKind::Added => '+',
                DiffKind::Removed => '-',
            };
            format!("{mark}{}", line.text)
        });
        lines.collect()
    }

    #[test]
    fn lines_are_kept_added_and_removed() {
        assert_eq!(marked("a\nb\nc\n", "a\nx\nc"), [" a", "-b", "+x", " c"]);
        assert_eq!(marked("", "one\n"), ["+one"]);
        assert_eq!(marked("one\n", ""), ["-one"]);
        assert_eq!(marked("", ""), [""; 0]);
        assert_eq!(marked("a\nb\na\nb", "b\na\nb\na"), ["-a", " b", " a", " b", "+a"]);
    }

    #[test]
    fn a_text_too_long_to_compare_is_replaced_between_its_ends() {
        let text = |word: &str| {
            let middle: String = (0..3000).map(|n| format!("{word}{n}\n")).collect();
            format!("first\n{middle}last\n")
        };
        let lines = diff_lines(&text("a"), &text("b"));
        assert_eq!(diff_counts(&lines), (3000, 3000));
        assert_eq!(lines[0].kind, DiffKind::Same);
        assert_eq!(lines[lines.len() - 1].kind, DiffKind::Same);
    }

    #[test]
    fn far_lines_fold_until_they_are_opened() {
        let before: String = (0..20).map(|n| format!("{n}\n")).collect();
        let lines = diff_lines(&before, &before.replace("10\n", "ten\n"));
        let shut = fold_diff(&lines, 3, &BTreeSet::new());
        assert_eq!(shut[0], DiffRow::Fold { start: 0, count: 7 });
        assert_eq!(shut[shut.len() - 1], DiffRow::Fold { start: 15, count: 6 });
        assert_eq!(shut.len(), 10);
        let open = fold_diff(&lines, 3, &BTreeSet::from([0]));
        assert_eq!(open.len(), 16);
        assert_eq!(fold_diff(&lines, usize::MAX, &BTreeSet::new()).len(), lines.len());
        // one line alone takes no less room folded
        let lines = diff_lines("a\nb\nc\nd\ne", "a\nb\nc\nd\nE");
        assert_eq!(fold_diff(&lines, 3, &BTreeSet::new())[0], DiffRow::Line(0));
    }
}
