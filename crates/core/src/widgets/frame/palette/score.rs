//! The palette's own matching: cmdk 1.1.1's `commandScore`, as sokkel-egui has it.

use std::collections::HashMap;

// How well `abbreviation` matches `string` and its aliases, from 0 to 1, as cmdk 1.1.1's
// `commandScore` (MIT, see THIRD_PARTY_NOTICES.md), which sokkel-ui's palette matches by: a run of
// matching letters scores 1, a match at a word's start after a space 0.9 and after another break
// 0.8, any other match 0.17, and a transposed pair 0.1; each skipped letter, a case mismatch and an
// unmatched tail cost a little more.
const SCORE_CONTINUE_MATCH: f64 = 1.0;
const SCORE_SPACE_WORD_JUMP: f64 = 0.9;
const SCORE_NON_SPACE_WORD_JUMP: f64 = 0.8;
const SCORE_CHARACTER_JUMP: f64 = 0.17;
const SCORE_TRANSPOSITION: f64 = 0.1;
const PENALTY_SKIPPED: f64 = 0.999;
const PENALTY_CASE_MISMATCH: f64 = 0.9999;
const PENALTY_NOT_COMPLETE: f64 = 0.99;

fn is_gap(c: char) -> bool {
    "\\/_+.#\"@[({&".contains(c)
}

fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '-'
}

/// Lower case, with every space and hyphen a space, so they match each other; one character for
/// each of the string's.
fn format_input(chars: &[char]) -> Vec<char> {
    chars
        .iter()
        .map(|c| {
            if is_space(*c) {
                ' '
            } else {
                c.to_lowercase().next().unwrap_or(*c)
            }
        })
        .collect()
}

struct Scoring<'s> {
    string: &'s [char],
    abbreviation: &'s [char],
    lower: &'s [char],
    lower_abbreviation: &'s [char],
    memo: HashMap<(usize, usize), f64>,
}

impl Scoring<'_> {
    fn find(&self, c: char, from: usize) -> Option<usize> {
        self.lower.get(from..)?.iter().position(|x| *x == c).map(|at| at + from)
    }

    fn score(&mut self, string_index: usize, abbreviation_index: usize) -> f64 {
        if abbreviation_index == self.abbreviation.len() {
            return if string_index == self.string.len() {
                SCORE_CONTINUE_MATCH
            } else {
                PENALTY_NOT_COMPLETE
            };
        }
        if let Some(known) = self.memo.get(&(string_index, abbreviation_index)) {
            return *known;
        }
        let wanted = self.lower_abbreviation[abbreviation_index];
        let next_wanted = self.lower_abbreviation.get(abbreviation_index + 1).copied();
        let mut index = self.find(wanted, string_index);
        let mut high = 0.0;
        while let Some(at) = index {
            let mut score = self.score(at + 1, abbreviation_index + 1);
            let before = at.checked_sub(1).map(|b| self.string[b]);
            if score > high {
                if at == string_index {
                    score *= SCORE_CONTINUE_MATCH;
                } else if before.is_some_and(is_gap) {
                    score *= SCORE_NON_SPACE_WORD_JUMP;
                    let breaks = self.string[string_index..at - 1].iter().filter(|c| is_gap(**c)).count();
                    if breaks > 0 && string_index > 0 {
                        score *= PENALTY_SKIPPED.powi(breaks as i32);
                    }
                } else if before.is_some_and(is_space) {
                    score *= SCORE_SPACE_WORD_JUMP;
                    let breaks = self.string[string_index..at - 1]
                        .iter()
                        .filter(|c| is_space(**c))
                        .count();
                    if breaks > 0 && string_index > 0 {
                        score *= PENALTY_SKIPPED.powi(breaks as i32);
                    }
                } else {
                    score *= SCORE_CHARACTER_JUMP;
                    if string_index > 0 {
                        score *= PENALTY_SKIPPED.powi((at - string_index) as i32);
                    }
                }
                if self.string[at] != self.abbreviation[abbreviation_index] {
                    score *= PENALTY_CASE_MISMATCH;
                }
            }
            // a transposed pair, or a doubled letter, is tried as the two letters swapped
            let lower_before = at.checked_sub(1).map(|b| self.lower[b]);
            if (score < SCORE_TRANSPOSITION && next_wanted.is_some() && lower_before == next_wanted)
                || (next_wanted == Some(wanted) && lower_before != Some(wanted))
            {
                let transposed = self.score(at + 1, abbreviation_index + 2);
                if transposed * SCORE_TRANSPOSITION > score {
                    score = transposed * SCORE_TRANSPOSITION;
                }
            }
            if score > high {
                high = score;
            }
            index = self.find(wanted, at + 1);
        }
        self.memo.insert((string_index, abbreviation_index), high);
        high
    }
}

/// How well `abbreviation` matches `string` and its `aliases`, from 0 (not at all) to 1, as the
/// palette's own matching scores a command, after cmdk's `commandScore`.
pub(super) fn command_score(string: &str, abbreviation: &str, aliases: &[&str]) -> f64 {
    let all = if aliases.is_empty() {
        string.to_owned()
    } else {
        format!("{string} {}", aliases.join(" "))
    };
    let string: Vec<char> = all.chars().collect();
    let abbreviation: Vec<char> = abbreviation.chars().collect();
    let lower = format_input(&string);
    let lower_abbreviation = format_input(&abbreviation);
    let mut scoring = Scoring {
        string: &string,
        abbreviation: &abbreviation,
        lower: &lower,
        lower_abbreviation: &lower_abbreviation,
        memo: HashMap::new(),
    };
    scoring.score(0, 0)
}

#[cfg(test)]
mod tests {
    use super::command_score;

    #[test]
    fn scores_as_cmdk_does() {
        // a whole word from the start is a run of matches
        assert!((command_score("Wall", "wall", &[]) - 0.9999).abs() < 1e-12);
        // nothing of it: no match
        assert_eq!(command_score("Wall", "xyz", &[]), 0.0);
        // a word's start beats a letter inside a word
        assert!(command_score("Go to sightings", "sig", &[]) > command_score("Go to designs", "sig", &[]));
        // found by an alias
        assert!(command_score("Take the tour", "help", &["help", "guide"]) > 0.0);
        // a letter skipped in order still matches, below a run
        assert!(command_score("Open alerts", "oal", &[]) > 0.0);
        // a transposed pair still matches, weakly
        assert!(command_score("wall", "awll", &[]) > 0.0);
    }

    #[test]
    fn scores_as_sokkel_ui_does_to_the_digit() {
        // each as sokkel-ui's commandScore gives it under bun
        let pairs: [(&str, &str, &[&str], f64); 10] = [
            ("Wall wall", "wall", &[], 0.989901),
            ("Go to Sightings sightings", "sig", &["What the finder saw"], 0.891),
            ("Take the tour tour", "tur", &[], 0.167451026104),
            ("Open alerts open-alerts", "oal", &[], 0.8909109),
            ("wall", "awll", &[], 0.1),
            ("Review Harbor quay review-harbor-quay", "harbor q", &[], 0.8909109),
            ("Take every open alert take-all", "take", &["x"], 0.989901),
            ("Juniper/dock #2 (east)", "dock 2", &[], 0.6336),
            ("Larkspur road", "lr", &[], 0.8909109),
            ("Settings", "SET", &[], 0.9898020099),
        ];
        for (string, abbreviation, aliases, web) in pairs {
            let ours = command_score(string, abbreviation, aliases);
            assert!(
                (ours - web).abs() < 1e-9,
                "{string} / {abbreviation}: {ours} against {web}"
            );
        }
    }
}
