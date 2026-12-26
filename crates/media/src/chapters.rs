//! Chapters as their start times in seconds, in order. The module gives the current chapter, the
//! targets of previous and next, and the range of a chapter. It also gives the target of a seek,
//! and the waveform of a range. The time before the first chapter belongs to no chapter.

/// How long into a chapter previous goes back to its start rather than to the chapter before.
pub const RESTART_AFTER: f64 = 3.0;

/// The chapter at `position`: the last one that has started.
pub fn chapter_index(starts: &[f64], position: f64) -> Option<usize> {
    starts
        .iter()
        .take_while(|start| **start <= position)
        .count()
        .checked_sub(1)
}

/// The start and the end of chapter `index`. The end is the start of the next chapter, or
/// `duration` for the last one.
pub fn chapter_span(starts: &[f64], index: usize, duration: f64) -> (f64, f64) {
    let start = starts.get(index).copied().unwrap_or(0.0);
    let end = starts.get(index + 1).copied().unwrap_or(duration);
    (start, start.max(end))
}

/// The target of previous: the start of the current chapter. In the first `RESTART_AFTER` seconds
/// of a chapter, it is the start of the chapter before it. Before the first chapter, it is the
/// start of the media.
pub fn previous_chapter_start(starts: &[f64], position: f64) -> f64 {
    match chapter_index(starts, position) {
        None => 0.0,
        Some(index) if index > 0 && position - starts[index] <= RESTART_AFTER => starts[index - 1],
        Some(index) => starts[index],
    }
}

/// The target of next: the start of the chapter after the current one, or `None` in the last
/// chapter.
pub fn next_chapter_start(starts: &[f64], position: f64) -> Option<f64> {
    starts
        .get(chapter_index(starts, position).map_or(0, |index| index + 1))
        .copied()
}

/// Where a seek to `seconds` lands: no earlier than the start, and no later than `duration` once
/// it is known, a finite length above zero. Nowhere when `seconds` is not a finite number.
pub fn seek_point(seconds: f64, duration: f64) -> Option<f64> {
    if !seconds.is_finite() {
        return None;
    }
    let from = seconds.max(0.0);
    Some(if duration.is_finite() && duration > 0.0 {
        duration.min(from)
    } else {
        from
    })
}

/// The part of `waveform`, levels across the whole of what plays, that falls between `start` and `end`.
pub fn waveform_span(waveform: &[f32], duration: f64, start: f64, end: f64) -> &[f32] {
    if duration <= 0.0 || waveform.is_empty() {
        return waveform;
    }
    let count = waveform.len() as f64;
    let from = ((start / duration) * count).floor().max(0.0) as usize;
    let to = ((end / duration) * count).ceil().max(0.0) as usize;
    let from = from.min(waveform.len());
    &waveform[from..to.max(from + 1).min(waveform.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_and_next_step_through_the_chapters() {
        let starts = [0.0, 29.0, 53.0];
        assert_eq!(chapter_index(&starts, 30.0), Some(1));
        assert_eq!(chapter_index(&[5.0], 1.0), None);
        // within three seconds of a chapter's start, back to the one before it
        assert_eq!(previous_chapter_start(&starts, 31.0), 0.0);
        assert_eq!(previous_chapter_start(&starts, 35.0), 29.0);
        assert_eq!(previous_chapter_start(&starts, 2.0), 0.0);
        assert_eq!(previous_chapter_start(&starts, 54.0), 29.0);
        assert_eq!(next_chapter_start(&starts, 30.0), Some(53.0));
        assert_eq!(next_chapter_start(&starts, 60.0), None);
        assert_eq!(chapter_span(&starts, 2, 100.0), (53.0, 100.0));
        assert_eq!(seek_point(-3.0, 100.0), Some(0.0));
        assert_eq!(seek_point(f64::NAN, 100.0), None);
    }

    #[test]
    fn takes_the_waveform_under_a_span() {
        let levels = [0.1, 0.2, 0.3, 0.4];
        assert_eq!(waveform_span(&levels, 100.0, 50.0, 100.0), &[0.3, 0.4]);
        assert_eq!(waveform_span(&levels, 100.0, 50.0, 50.0), &[0.3]);
        assert_eq!(waveform_span(&levels, 0.0, 0.0, 1.0), &levels);
    }
}
