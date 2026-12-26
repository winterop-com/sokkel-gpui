//! The state of the playback of a video, in a few lines on top of its picture.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::numbers::{number, number_to};
use sokkel_gpui::{IconButton, PaintExt, TextExt, TextRole, Weight, col, icons, locale, row, tokens, word};

/// The values of the playback. An unknown value is `None`, and shows as a dash and never as zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VideoStats {
    /// The size of the picture, in its own pixels.
    pub resolution: Option<(u32, u32)>,
    /// The bits per second of the current quality.
    pub bitrate: Option<f64>,
    /// The bits per second of the connection, as measured by the engine.
    pub bandwidth: Option<f64>,
    /// The number of seconds loaded after the position.
    pub buffer_ahead: f64,
    pub dropped_frames: Option<u64>,
    pub total_frames: Option<u64>,
    /// The current quality, counted from 0, and the number of qualities.
    pub level: Option<(usize, usize)>,
}

/// The tone of a headline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoStatsTone {
    #[default]
    Neutral,
    Good,
    Warning,
    Critical,
}

impl VideoStatsTone {
    fn color(self) -> &'static str {
        match self {
            Self::Neutral => "terminal-foreground",
            Self::Good => "status-succeeded",
            Self::Warning => "terminal-warning",
            Self::Critical => "terminal-critical",
        }
    }
}

/// [`format_bitrate_in`] in American English.
pub fn format_bitrate(bits: Option<f64>, none: &str) -> String {
    format_bitrate_in(bits, none, "en-US")
}

/// A rate in bits per second, with the figure in `locale`: `4.2 Mbit/s`, `850 kbit/s`. It is `none`
/// when the rate is not known.
pub fn format_bitrate_in(bits: Option<f64>, none: &str, locale: &str) -> String {
    match bits.filter(|bits| bits.is_finite()) {
        None => none.to_owned(),
        Some(bits) if bits >= 1e6 => format!("{} Mbit/s", number_to(bits / 1e6, 1..=1, locale)),
        Some(bits) => format!("{} kbit/s", (bits / 1e3).round()),
    }
}

/// The size of a picture as `1920\u{d7}1080`. It is `none` before the first frame.
pub fn format_resolution(resolution: Option<(u32, u32)>, none: &str) -> String {
    resolution.map_or(none.to_owned(), |(width, height)| format!("{width}\u{d7}{height}"))
}

type Close = Rc<dyn Fn(&mut Window, &mut App)>;

/// The values of the player, then those of the app: a headline in place of the title, and rows
/// below it.
#[derive(IntoElement)]
pub struct VideoStatsOverlay {
    id: ElementId,
    stats: Option<VideoStats>,
    headline: Option<(SharedString, VideoStatsTone)>,
    rows: Vec<(SharedString, SharedString)>,
    close: Option<Close>,
}

impl VideoStatsOverlay {
    /// An overlay with the values. They are `None` before the first measurement.
    pub fn new(id: impl Into<ElementId>, stats: impl Into<Option<VideoStats>>) -> Self {
        Self {
            id: id.into(),
            stats: stats.into(),
            headline: None,
            rows: Vec::new(),
            close: None,
        }
    }

    /// A conclusion in one sentence, in place of the title. The rows below it show the reasons.
    pub fn headline(mut self, headline: impl Into<SharedString>, tone: VideoStatsTone) -> Self {
        self.headline = Some((headline.into(), tone));
        self
    }

    /// Adds a value from the app, after those of the player. It also shows before the first
    /// measurement.
    pub fn fact(mut self, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.rows.push((label.into(), value.into()));
        self
    }

    /// Adds the button that closes the overlay.
    pub fn on_close(mut self, close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }

    fn facts(&self, cx: &App) -> Vec<(SharedString, SharedString)> {
        let said = |key: &str| word(cx, &format!("videoStatsOverlay.{key}"));
        let (none, of) = (said("unknown"), said("of"));
        let mut facts = Vec::new();
        if let Some(stats) = &self.stats {
            facts.push((said("resolution"), format_resolution(stats.resolution, &none).into()));
            facts.push((
                said("bitrate"),
                format_bitrate_in(stats.bitrate, &none, locale(cx)).into(),
            ));
            if let Some((level, count)) = stats.level.filter(|(_, count)| *count > 1) {
                facts.push((said("level"), format!("{} {of} {count}", level + 1).into()));
            }
            facts.push((
                said("bandwidth"),
                format_bitrate_in(stats.bandwidth, &none, locale(cx)).into(),
            ));
            facts.push((
                said("buffer"),
                format!("{} s", number_to(stats.buffer_ahead, 1..=1, locale(cx))).into(),
            ));
            let dropped = stats.dropped_frames.map_or(none.to_string(), |dropped| {
                let count = |frames: u64| number(frames as f64, cx);
                format!("{} {of} {}", count(dropped), count(stats.total_frames.unwrap_or(0)))
            });
            facts.push((said("droppedFrames"), dropped.into()));
        }
        facts.extend(self.rows.iter().cloned());
        facts
    }
}

impl RenderOnce for VideoStatsOverlay {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let title = word(cx, "videoStatsOverlay.title");
        let muted = t.color("terminal-muted");
        let head = div().flex_1().min_w_0().weight(&t, Weight::Medium);
        let head = match self.headline.clone() {
            Some((headline, tone)) => head.py(px(4.0)).text_color(t.color(tone.color())).child(headline),
            None => head.self_center().truncate().child(title.clone()),
        };
        let close = self.close.clone().map(|close| {
            let name = word(cx, "videoStatsOverlay.close");
            IconButton::new((self.id.clone(), "close"), icons::X, name)
                .on_picture()
                .ink(muted)
                .on_click(move |_, window, cx| close(window, cx))
        });
        let waiting = self.stats.is_none().then(|| {
            div()
                .pr(px(6.0))
                .pb(px(4.0))
                .text_color(muted)
                .child(word(cx, "videoStatsOverlay.waiting"))
        });
        let facts = self.facts(cx).into_iter().map(|(name, value)| {
            row()
                .items_baseline()
                .justify_between()
                .gap(px(12.0))
                .child(div().flex_none().text_color(muted).child(name))
                .child(div().min_w_0().truncate().code_role(&t, TextRole::Xs).child(value))
        });
        col()
            .id(self.id.clone())
            .role(Role::Region)
            .aria_label(title)
            .w(px(256.0))
            .max_w_full()
            .corner(&t, "surface")
            .elevation(&t, "pop")
            .bg(t.color_at("terminal", 0.8))
            .py(px(6.0))
            .pr(px(6.0))
            .pl(px(12.0))
            .text_role(&t, TextRole::Xs)
            .text_color(t.color("terminal-foreground"))
            .child(
                div()
                    .flex()
                    .items_start()
                    .min_h(px(28.0))
                    .gap(px(8.0))
                    .child(head)
                    .children(close),
            )
            .children(waiting)
            .child(col().pr(px(6.0)).pb(px(4.0)).children(facts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_are_written_short_and_a_missing_one_is_a_dash() {
        assert_eq!(format_bitrate(Some(4_240_000.0), "-"), "4.2 Mbit/s");
        assert_eq!(format_bitrate(Some(850_400.0), "-"), "850 kbit/s");
        assert_eq!(format_bitrate(None, "-"), "-");
        assert_eq!(format_resolution(Some((1920, 1080)), "-"), "1920\u{d7}1080");
        assert_eq!(format_resolution(None, "?"), "?");
    }
}
