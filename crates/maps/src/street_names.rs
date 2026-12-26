//! The names of streets, written along them. gpui draws a line of text only upright, so each letter
//! is a small svg picture of its own, kept by gpui, that is laid on the street and turned with it.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, Hsla, Pixels, Point, SharedString, Size, TransformationMatrix, Window, point, px, radians, size,
};
use sokkel_gpui::{Tokens, one_line};

use crate::chart::RoadClass;

/// How far a street bends at most from one letter to the next, in degrees.
const BEND: f32 = 30.0;
/// How far it bends at most in all under letters this many times their size apart, and how far a
/// letter leans at most: past upright it would be read upside down.
const TURN: (f32, f32) = (45.0, 2.5);
const LEAN: f32 = 100.0;
/// How many written names are kept before all are made again.
const KEPT: usize = 2_000;

/// From which zoom on the streets of a class are named.
pub(crate) fn named_from(class: RoadClass) -> f32 {
    match class {
        RoadClass::Path => 16.0,
        RoadClass::Street => 15.0,
        RoadClass::Main | RoadClass::Motorway => 12.0,
    }
}

/// How large they are written at a zoom, in half points, so few sizes of each letter are kept.
pub(crate) fn letters_at(zoom: f32) -> f32 {
    let size = 11.0 + 2.0 * ((zoom - 12.0) / 4.0).clamp(0.0, 1.0);
    (size * 2.0).round() / 2.0
}

/// A letter, or a whole name whose letters join, as gpui keeps it.
#[derive(Debug)]
pub(crate) struct Letter {
    /// Its middle along the name, and how wide it is there.
    pub middle: f32,
    pub wide: f32,
    /// The picture's size in the screen's own pixels, even both ways so its middle is on one.
    cell: Size<f32>,
    face: (SharedString, Vec<u8>),
    halo: (SharedString, Vec<u8>),
}

/// A name as it is written along a street.
#[derive(Debug)]
pub(crate) struct Lettering {
    pub letters: Vec<Letter>,
    pub wide: f32,
    pub size: f32,
}

/// The names written lately.
#[derive(Default)]
pub(crate) struct Lettered(HashMap<(SharedString, SharedString, [u32; 3]), Rc<Lettering>>);

impl Lettered {
    /// `halo` is how wide it is round the letters.
    pub fn get(&mut self, text: &SharedString, t: &Tokens, high: f32, halo: f32, window: &mut Window) -> Rc<Lettering> {
        let dense = window.scale_factor();
        let family = t.sans(400.0);
        let key = (text.clone(), family.clone(), [high, halo, dense].map(f32::to_bits));
        if let Some(kept) = self.0.get(&key) {
            return kept.clone();
        }
        if self.0.len() >= KEPT {
            self.0.clear();
        }
        let line = one_line(text);
        let mut style = window.text_style();
        style.font_family = family.clone();
        let runs = [style.to_run(line.len())];
        let layout = window.text_system().layout_line(line.clone(), px(high), &runs, None);
        let glyphs = layout.runs.iter().flat_map(|run| run.glyphs.iter());
        let starts = glyphs.map(|glyph| (glyph.index, glyph.position.x.as_f32())).collect();
        let wide = layout.width.as_f32();
        let letters = parted(&line, starts, wide)
            .into_iter()
            .filter(|(of, _)| !line[of.clone()].trim().is_empty())
            .map(|(of, at)| letter(&line[of], at, &family, high, halo, dense));
        let lettering = Rc::new(Lettering {
            letters: letters.collect(),
            wide,
            size: high,
        });
        self.0.insert(key, lettering.clone());
        lettering
    }
}

/// Whether the letters of a text join, stack or run from right to left, so it stays in one piece.
fn joins(text: &str) -> bool {
    text.chars().any(|one| {
        matches!(one, '\u{590}'..='\u{109f}' | '\u{1780}'..='\u{18af}' | '\u{a800}'..='\u{abff}'
            | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}')
    })
}

/// The letters of a line and from where to where each stands, from where its glyphs begin. A mark
/// over a letter stays with it.
fn parted(text: &str, mut starts: Vec<(usize, f32)>, wide: f32) -> Vec<(Range<usize>, Range<f32>)> {
    if joins(text) {
        return vec![(0..text.len(), 0.0..wide)];
    }
    starts.sort_by_key(|(index, _)| *index);
    starts.dedup_by_key(|(index, _)| *index);
    let mark = |index: usize| {
        let first = text[index..].chars().next();
        first.is_some_and(|one| matches!(one, '\u{300}'..='\u{36f}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}'))
    };
    starts.retain(|(index, _)| text.is_char_boundary(*index) && !mark(*index));
    let ends = starts.iter().skip(1).copied().chain([(text.len(), wide)]);
    let parts = starts.iter().zip(ends.collect::<Vec<_>>());
    parts.map(|((from, x), (upto, end))| (*from..upto, *x..end)).collect()
}

fn letter(text: &str, at: Range<f32>, family: &str, high: f32, halo: f32, dense: f32) -> Letter {
    let wide = at.end - at.start;
    // room for the halo and for what leans out of its own width
    let even = |points: f32| ((points * dense / 2.0).ceil() * 2.0).max(2.0);
    let cell = size(even(wide + 2.0 * halo + high * 0.7), even(high * 1.7 + 2.0 * halo));
    let (across, down) = (cell.width / dense, cell.height / dense);
    let (x, y) = (across / 2.0, down / 2.0 + high * 0.35);
    // the family in quotes, as a word of its name begins with a digit
    let said = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let drawn = |stroke: f32| {
        let around = if stroke > 0.0 {
            format!(
                r##" stroke="#000" stroke-width="{}" stroke-linejoin="round""##,
                stroke * 2.0
            )
        } else {
            String::new()
        };
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{across}" height="{down}" viewBox="0 0 {across} {down}"><text x="{x}" y="{y}" text-anchor="middle" font-family="'{family}'" font-size="{high}" fill="#000"{around}>{said}</text></svg>"##
        );
        // gpui keeps a picture by its name, so all that makes it another is in it
        let name = format!("street-name/{family}/{high}/{stroke}/{dense}/{}/{text}", cell.width);
        (name.into(), svg.into_bytes())
    };
    Letter {
        middle: (at.start + at.end) / 2.0,
        wide,
        cell,
        face: drawn(0.0),
        halo: drawn(halo),
    }
}

/// Where a letter stands on the screen and how it is turned, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub at: Point<Pixels>,
    pub turn: f32,
}

/// How far it is from one turn to another, the shorter way round.
fn bend(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    ((to - from + PI).rem_euclid(TAU) - PI).abs()
}

/// Lays a name along a line on the screen, its middle `middle` along it: never upside down, and not
/// where the line is too short for it or bends too much under it.
pub(crate) fn laid(line: &[Point<Pixels>], middle: f32, name: &Lettering) -> Option<Vec<Spot>> {
    let along = crate::paint::lengths(line);
    let long = *along.last()?;
    let (from, upto) = (middle - name.wide / 2.0, middle + name.wide / 2.0);
    if line.len() < 2 || from < 0.0 || upto > long {
        return None;
    }
    let at = |far: f32| {
        let next = along.partition_point(|along| *along < far).clamp(1, line.len() - 1);
        let whole = along[next] - along[next - 1];
        let share = if whole > 0.0 {
            (far - along[next - 1]) / whole
        } else {
            0.0
        };
        line[next - 1] + (line[next] - line[next - 1]) * share.clamp(0.0, 1.0)
    };
    let across = at(upto) - at(from);
    let (dx, dy) = (across.x.as_f32(), across.y.as_f32());
    // a street straight up is read upward, and a hair to either side of it too
    let upright = dx.abs() <= 0.02 * dx.hypot(dy);
    let back = if upright { dy > 0.0 } else { dx < 0.0 };
    let mut spots: Vec<Spot> = Vec::with_capacity(name.letters.len());
    for letter in &name.letters {
        let far = if back {
            upto - letter.middle
        } else {
            from + letter.middle
        };
        let half = (letter.wide / 2.0).max(1.0);
        let mut step = at((far + half).min(long)) - at((far - half).max(0.0));
        if back {
            step = -step;
        }
        let turn = step.y.as_f32().atan2(step.x.as_f32());
        let near = name.letters[..spots.len()]
            .iter()
            .zip(&spots)
            .rev()
            .take_while(|(other, _)| letter.middle - other.middle <= name.size * TURN.1);
        let bends = near.map(|(_, spot)| bend(spot.turn, turn));
        let most = |nth: usize| if nth == 0 { BEND } else { TURN.0 }.to_radians();
        if turn.abs() > LEAN.to_radians() || bends.enumerate().any(|(nth, bend)| bend > most(nth)) {
            return None;
        }
        spots.push(Spot { at: at(far), turn });
    }
    Some(spots)
}

/// The room a name laid along a street takes, a box for each letter.
pub(crate) fn room(name: &Lettering, spots: &[Spot]) -> Vec<Bounds<Pixels>> {
    let boxes = name.letters.iter().zip(spots).map(|(letter, spot)| {
        // a name in one piece is wide: its box holds it as it is turned
        let (sin, cos) = (spot.turn.sin().abs(), spot.turn.cos().abs());
        let (wide, high) = (letter.wide + 3.0, name.size * 1.15 + 3.0);
        let around = size(px(wide * cos + high * sin), px(wide * sin + high * cos));
        Bounds::centered_at(spot.at, around)
    });
    boxes.collect()
}

/// Paints names, every halo under every letter.
pub(crate) fn painted(names: &[(Rc<Lettering>, Vec<Spot>)], ink: Hsla, ground: Hsla, window: &mut Window, cx: &App) {
    let dense = window.scale_factor();
    for (halo, color) in [(true, ground), (false, ink)] {
        for (name, spots) in names {
            for (letter, spot) in name.letters.iter().zip(spots) {
                let (path, svg) = if halo { &letter.halo } else { &letter.face };
                // gpui lays a picture on whole pixels: it is put there and moved on by the rest
                let exact = point(spot.at.x.as_f32() * dense, spot.at.y.as_f32() * dense);
                let whole = point(exact.x.round(), exact.y.round());
                let corner = point(whole.x - letter.cell.width / 2.0, whole.y - letter.cell.height / 2.0);
                let on = |at: f32| px(at / dense);
                let bounds = Bounds::new(
                    point(on(corner.x), on(corner.y)),
                    size(on(letter.cell.width), on(letter.cell.height)),
                );
                let scaled = |x: f32, y: f32| point(px(x).scale(1.0), px(y).scale(1.0));
                let turned = TransformationMatrix::unit()
                    .translate(scaled(exact.x, exact.y))
                    .rotate(radians(spot.turn))
                    .translate(scaled(-whole.x, -whole.y));
                window
                    .paint_svg(bounds, path.clone(), Some(svg), turned, color, cx)
                    .ok();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(letters: usize) -> Lettering {
        let one = |nth: usize| {
            letter(
                "a",
                nth as f32 * 8.0..(nth + 1) as f32 * 8.0,
                "Sokkel Sans 400",
                12.0,
                1.2,
                2.0,
            )
        };
        Lettering {
            letters: (0..letters).map(one).collect(),
            wide: letters as f32 * 8.0,
            size: 12.0,
        }
    }

    fn line(points: &[(f32, f32)]) -> Vec<Point<Pixels>> {
        points.iter().map(|(x, y)| point(px(*x), px(*y))).collect()
    }

    fn degrees(spots: &[Spot]) -> Vec<i32> {
        spots.iter().map(|spot| spot.turn.to_degrees().round() as i32).collect()
    }

    #[test]
    fn a_name_lies_on_its_street_and_is_never_upside_down() {
        let name = name(3);
        for points in [[(0.0, 0.0), (100.0, 0.0)], [(100.0, 0.0), (0.0, 0.0)]] {
            let spots = laid(&line(&points), 50.0, &name).unwrap();
            assert_eq!(degrees(&spots), [0, 0, 0]);
            assert_eq!(
                spots.iter().map(|one| one.at.x.as_f32()).collect::<Vec<_>>(),
                [42.0, 50.0, 58.0]
            );
        }
        // straight up it reads upward, drawn either way and a hair off it
        for points in [
            [(0.0, 100.0), (0.0, 0.0)],
            [(0.0, 0.0), (0.0, 100.0)],
            [(0.0, 100.0), (-1.0, 0.0)],
        ] {
            let spots = laid(&line(&points), 50.0, &name).unwrap();
            assert!(
                degrees(&spots).iter().all(|turn| (-91..=-89).contains(turn)),
                "{spots:?}"
            );
        }
        let down = laid(&line(&[(0.0, 0.0), (50.0, 90.0)]), 50.0, &name).unwrap();
        assert_eq!(degrees(&down), [61, 61, 61]);
    }

    #[test]
    fn a_name_is_left_out_where_it_does_not_fit() {
        let name = name(5);
        let straight = line(&[(0.0, 0.0), (60.0, 0.0)]);
        assert!(laid(&straight, 30.0, &name).is_some());
        assert!(laid(&straight, 15.0, &name).is_none() && laid(&straight, 45.0, &name).is_none());
        assert!(laid(&line(&[(0.0, 0.0), (30.0, 0.0)]), 15.0, &name).is_none());
        assert!(laid(&line(&[(0.0, 0.0), (30.0, 0.0), (30.0, 30.0)]), 30.0, &name).is_none());
        // a gentle bend turns the letters one after another
        let bent = laid(&line(&[(0.0, 0.0), (30.0, 0.0), (60.0, 12.0)]), 31.0, &name).unwrap();
        let turns = degrees(&bent);
        assert!(turns[0] == 0 && turns[4] == 22 && turns.is_sorted(), "{turns:?}");
        assert!(laid(&[], 0.0, &name).is_none());
        // no single step is sharp, and still it turns a corner under three letters
        let corner = line(&[(0.0, 0.0), (20.0, 0.0), (27.0, 4.0), (31.0, 11.0), (31.0, 60.0)]);
        assert!(laid(&corner, 27.0, &name).is_none());
        // a wide bend is followed as far as its letters stand up
        let round = |nth: i32| (nth as f32 * 10.0).to_radians().sin_cos();
        let wide: Vec<_> = (-9..=18)
            .map(round)
            .map(|(sin, cos)| (sin * 80.0, -cos * 80.0))
            .collect();
        assert!(laid(&line(&wide), 126.0, &name).is_some());
        let hook = line(&[(0.0, 0.0), (0.0, 30.0), (-12.0, 34.0), (-60.0, 34.0)]);
        assert!(laid(&hook, 40.0, &name).is_none());
    }

    #[test]
    fn letters_part_where_they_may() {
        let parts = |text: &str, starts: &[(usize, f32)]| -> Vec<String> {
            let parts = parted(text, starts.to_vec(), 30.0);
            parts.into_iter().map(|(of, _)| text[of].into()).collect()
        };
        assert_eq!(parts("ab", &[(0, 0.0), (1, 15.0)]), ["a", "b"]);
        assert_eq!(parts("e\u{301}b", &[(0, 0.0), (1, 9.0), (3, 15.0)]), ["e\u{301}", "b"]);
        // two letters in one glyph stay together
        assert_eq!(parts("fib", &[(0, 0.0), (2, 15.0)]), ["fi", "b"]);
        assert_eq!(parts("شارع", &[(0, 20.0), (2, 9.0)]), ["شارع"]);
    }

    #[test]
    fn sizes_and_zooms_are_those_of_the_design() {
        assert_eq!(
            [10.0, 12.0, 14.0, 16.0, 20.0].map(letters_at),
            [11.0, 11.0, 12.0, 13.0, 13.0]
        );
        assert!(named_from(RoadClass::Main) < named_from(RoadClass::Street));
        let odd = letter("<&", 0.0..9.0, "Sokkel Sans 400", 12.0, 1.2, 1.5);
        let svg = String::from_utf8(odd.face.1).unwrap();
        assert!(
            svg.contains("&lt;&amp;</text>") && svg.contains("'Sokkel Sans 400'"),
            "{svg}"
        );
        assert!(odd.cell.width % 2.0 == 0.0 && odd.cell.height % 2.0 == 0.0);
    }
}
