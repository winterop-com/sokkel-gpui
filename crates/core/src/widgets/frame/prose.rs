//! A sentence that shows its parts between backticks as code, as in the detail of a problem.

use std::ops::Range;

use gpui::{App, SharedString, StyledText, TextLayout, TextRun, Window, div, point, prelude::*, px, quad, size};

use crate::tokens;

/// Room on each side of the code inside its chip, near the web's 4: a space no line breaks at.
const PAD: &str = "\u{a0}";

/// `text` in the color and role of the text around it. The parts between backticks are in the code face on a chip.
pub fn prose(text: impl Into<SharedString>) -> Prose {
    Prose { text: text.into() }
}

#[derive(IntoElement)]
pub struct Prose {
    text: SharedString,
}

/// The words without their backticks, and where the code stands in them. A backtick with no
/// partner stays.
fn read(text: &str) -> (String, Vec<Range<usize>>) {
    let parts: Vec<&str> = text.split('`').collect();
    let closed = parts.len() % 2 == 1;
    let mut out = String::new();
    let mut code = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if i % 2 == 0 {
            out.push_str(part);
        } else if closed || i < parts.len() - 1 {
            let start = out.len();
            out.push_str(PAD);
            out.push_str(part);
            out.push_str(PAD);
            code.push(start..out.len());
        } else {
            out.push('`');
            out.push_str(part);
        }
    }
    (out, code)
}

/// The words alone, as they are read out.
pub(crate) fn plain(text: &str) -> String {
    read(text).0.replace(PAD, "")
}

impl RenderOnce for Prose {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (text, code) = read(&self.text);
        let style = window.text_style();
        let mut runs: Vec<TextRun> = Vec::new();
        let mut at = 0;
        for range in &code {
            let mono = |len| TextRun {
                font: gpui::font(t.mono(400.0)),
                ..style.to_run(len)
            };
            runs.push(style.to_run(range.start - at + PAD.len()));
            runs.push(mono(range.len() - 2 * PAD.len()));
            runs.push(style.to_run(PAD.len()));
            at = range.end;
        }
        runs.push(style.to_run(text.len() - at));
        runs.retain(|run| run.len > 0);
        let styled = StyledText::new(text.clone()).with_runs(runs);
        let layout = styled.layout().clone();
        let (ground, radius) = (t.color("muted"), t.length("radius-sm"));
        let tall = style.font_size.to_pixels(window.rem_size()) * 1.3;
        div()
            .relative()
            .min_w_0()
            .when(!code.is_empty(), |p| {
                p.child(
                    gpui::canvas(
                        |_, _, _| {},
                        move |_, _, window, _| {
                            for range in code {
                                for (from, to) in lines(&layout, &text, range) {
                                    let top = from.y + (layout.line_height() - tall) / 2.0;
                                    let bounds = gpui::Bounds::new(point(from.x, top), size(to - from.x, tall));
                                    window.paint_quad(quad(
                                        bounds,
                                        radius,
                                        ground,
                                        px(0.0),
                                        ground,
                                        Default::default(),
                                    ));
                                }
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .child(styled)
    }
}

/// Where each line's share of `range` starts, and how far right it ends.
fn lines(layout: &TextLayout, text: &str, range: Range<usize>) -> Vec<(gpui::Point<gpui::Pixels>, gpui::Pixels)> {
    let mut out: Vec<(gpui::Point<gpui::Pixels>, gpui::Pixels)> = Vec::new();
    let ends = text[range.clone()]
        .char_indices()
        .map(|(i, _)| range.start + i)
        .chain([range.end]);
    for at in ends {
        let Some(place) = layout.position_for_index(at) else {
            continue;
        };
        match out.last_mut() {
            Some((from, to)) if (from.y - place.y).abs() < px(1.0) => *to = place.x,
            // the letter before this one began the line, though it is placed at the last one's end
            Some((from, to)) if at < range.end => {
                let start = point(layout.bounds().left(), place.y);
                if from.x == *to {
                    out.pop();
                }
                out.push((start, place.x));
            }
            Some(_) => {}
            None => out.push((place, place.x)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_what_stands_between_two_backticks() {
        let (text, code) = read("Row 14 of `rows.csv` has no `site`.");
        let said: Vec<&str> = code
            .iter()
            .map(|r| &text[r.start + PAD.len()..r.end - PAD.len()])
            .collect();
        assert_eq!(said, ["rows.csv", "site"]);
        assert!(!text.contains('`'));
        // a no-break space of the author's own is a letter of the code
        let (text, code) = read("`\u{a0}site`");
        assert_eq!(&text[code[0].start + PAD.len()..code[0].end - PAD.len()], "\u{a0}site");
        let (text, code) = read("A lone ` stays");
        assert_eq!((text.as_str(), code.len()), ("A lone ` stays", 0));
    }
}
