//! The round steps between the ticks of a value axis, and the text of the ticks.

use sokkel_gpui::numbers::number_to;

use crate::data::format_tick_in;

/// How many steps a value axis up the side of a chart `height` tall draws: two below 140 (the
/// height rounded to 24, as the web measures its room), so a short chart's labels keep apart, and
/// five above, as sokkel-ui's `EChart` sets `splitNumber`.
pub(crate) fn steps_for(height: f32) -> usize {
    if (height / 24.0).round() * 24.0 < 140.0 { 2 } else { 5 }
}

/// A step for about `ticks` intervals between 0 and `max`, rounded as ECharts rounds its axis
/// interval: 1, 2, 3 or 5 times a power of ten.
pub(crate) fn nice_step(max: f64, ticks: usize) -> f64 {
    let raw = (max / ticks as f64).max(f64::MIN_POSITIVE);
    let power = 10f64.powf(raw.log10().floor());
    let fraction = raw / power;
    let nice = if fraction < 1.5 {
        1.0
    } else if fraction < 2.5 {
        2.0
    } else if fraction < 4.0 {
        3.0
    } else if fraction < 7.0 {
        5.0
    } else {
        10.0
    };
    nice * power
}

/// `step` widened to `least` where one is given (a positive, finite step), as ECharts'
/// `minInterval` keeps a value axis' interval from falling under it.
pub(crate) fn at_least(step: f64, least: Option<f64>) -> f64 {
    match least {
        Some(least) if least > 0.0 && least.is_finite() => step.max(least),
        _ => step,
    }
}

/// The minimum step of a value axis for figures with `decimals` places, as `minStepOf` on the web.
/// It is one step of the last place: 1 for no decimals, as for counts, and 0.1 for one.
pub fn min_step_of(decimals: usize) -> f64 {
    format!("1e-{decimals}").parse().unwrap_or(1.0)
}

/// A tick written by a chart's own writer, short, as the web's `compactWritten`: the figure the
/// writer writes for the tick is swapped for the compact one, keeping the words around it, so
/// `$30,000` reads `$30K`. Where it writes another figure, its text is kept. A figure written as
/// `locale` writes one is found too, where the web finds an English one alone.
pub(crate) fn compact_written(text: &str, value: f64, locale: &str) -> String {
    let size = value.abs();
    let short = format_tick_in(size, locale);
    if !locale.starts_with("en") {
        let own = (0..=3).rev().map(|places| number_to(size, places..=places, locale));
        if let Some((before, after)) = own.into_iter().find_map(|own| text.split_once(&own)) {
            return format!("{before}{short}{after}");
        }
    }
    let bytes = text.as_bytes();
    let Some(start) = bytes.iter().position(u8::is_ascii_digit) else {
        return text.to_owned();
    };
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b',') {
        end += 1;
    }
    if end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit() {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
    }
    let figure: f64 = text[start..end].replace(',', "").parse().unwrap_or(f64::NAN);
    if (figure - size).abs() > (size * 0.01).max(0.5) {
        return text.to_owned();
    }
    format!("{}{short}{}", &text[..start], &text[end..])
}

/// A value axis' ticks: from a round start to a round end about five steps apart, reaching zero
/// unless `fit`, as ECharts' value axis with `scale`.
pub(crate) fn value_ticks(low: f64, high: f64, fit: bool) -> (f64, f64, f64) {
    value_ticks_in(low, high, fit, 5, None)
}

/// The ticks of a value axis of about `steps` steps, the step never less than `least` where one
/// is given, as ECharts' `minInterval`: counts with a least step of 1 tick at whole figures.
pub(crate) fn value_ticks_in(low: f64, high: f64, fit: bool, steps: usize, least: Option<f64>) -> (f64, f64, f64) {
    let (mut low, mut high) = (low, high);
    if !fit {
        low = low.min(0.0);
        high = high.max(0.0);
    }
    if high <= low {
        if high == 0.0 {
            high = 1.0;
        } else {
            let pad = high.abs() * 0.5;
            low -= pad;
            high += pad;
        }
    }
    let step = at_least(nice_step(high - low, steps), least);
    let start = (low / step + 1e-9).floor() * step;
    let end = (high / step - 1e-9).ceil() * step;
    (start, end.max(start + step), step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_ones_twos_threes_or_fives_as_echarts_picks() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(nice_step(186.0, 5), 30.0));
        assert!(close(nice_step(0.14, 5), 0.03));
        assert!(close(nice_step(100.0, 5), 20.0));
        assert!(close(nice_step(1284.0, 5), 300.0));
        assert!(close(nice_step(40.0, 5), 10.0));
    }

    #[test]
    fn a_writers_ticks_read_short() {
        let written = |text: &str, value: f64| compact_written(text, value, "en-US");
        assert_eq!(written("$30,000", 30_000.0), "$30K");
        assert_eq!(written("$5,000", 5000.0), "$5K");
        assert_eq!(written("$0", 0.0), "$0");
        assert_eq!(written("2 h 5 min", 125.0), "2 h 5 min");
        let nb = |text: &str, value: f64| compact_written(text, value, "nb-NO");
        assert_eq!(nb("30\u{a0}000 kr", 30_000.0), "30K kr");
        assert_eq!(nb("\u{2212}1\u{a0}250,0 kr", -1250.0), "\u{2212}1,3K kr");
        assert_eq!(nb("0,30", 0.3), "0,3");
        assert_eq!(nb("$30,000", 30_000.0), "$30K");
        assert_eq!(nb("2 t 5 min", 125.0), "2 t 5 min");
    }

    #[test]
    fn value_axes_reach_zero_unless_fitted() {
        assert_eq!(value_ticks(120.0, 540.0, false), (0.0, 600.0, 100.0));
        assert_eq!(value_ticks(120.0, 540.0, true), (100.0, 600.0, 100.0));
        assert_eq!(value_ticks(3.0, 29.0, false), (0.0, 30.0, 5.0));
        assert_eq!(value_ticks(0.0, 0.0, false), (0.0, 1.0, 0.2));
    }
}
