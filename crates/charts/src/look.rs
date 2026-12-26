//! The look that all kinds share, other than their axes. It has the colors from tokens and their
//! mixes, the color of a run state, and the blur of the series without emphasis. It also has the
//! lines across at steps and targets, and the lines down at marked categories.

use gpui::{Hsla, transparent_black};
use sokkel_gpui::Tokens;
pub(crate) use sokkel_gpui::mix_oklab;

use crate::pen::{Anchor, Corner, Face, Painter, Pos2, Rect, Stroke, len, pos2};

/// The order in which series get their colors. `chart-1` is not in it, because it is the color of a
/// single figure.
pub const SERIES_ORDER: [&str; 8] = [
    "chart-2",
    "chart-3",
    "chart-4",
    "kind-teal",
    "kind-pink",
    "kind-green",
    "kind-blue",
    "chart-5",
];

/// The color of the series at `index`. After the eighth color, the first one follows again.
pub fn series_color(t: &Tokens, index: usize) -> Hsla {
    t.color(SERIES_ORDER[index % SERIES_ORDER.len()])
}

/// The run states that every chart knows. When a spec has `statuses`, each has its own
/// `status-<state>` color.
pub const RUN_STATUSES: [&str; 9] = [
    "succeeded",
    "failed",
    "running",
    "queued",
    "pending",
    "waiting",
    "cancelled",
    "skipped",
    "completed_with_errors",
];

/// The color token of a state's color, as `STATUS_CSS` of sokkel-ui. The colors `good`, `critical`,
/// `warning` and `info` are their own tokens, and `neutral` is `faint`. A run state has its own
/// `status-<state>` token (`status-completed-with-errors`).
pub fn status_token(color: &str) -> String {
    match color {
        "good" | "critical" | "warning" | "info" => color.to_owned(),
        "neutral" => "faint".to_owned(),
        state => format!("status-{}", state.replace('_', "-")),
    }
}

/// A color token, with an alpha when it has the form `name/45`. The name can come from the data of
/// an app. For a name that is not in the theme, the color is the muted text color.
pub fn token_color(t: &Tokens, token: &str) -> Hsla {
    let (name, alpha) = token.split_once('/').unwrap_or((token, "100"));
    let color = t.try_color(name).unwrap_or_else(|| t.color("muted-foreground"));
    color.opacity(alpha.parse::<f32>().map_or(1.0, |share| share / 100.0))
}

/// The grid's lines across: the border 65% into the card, as the web's `look.grid`.
pub(crate) fn grid_color(t: &Tokens) -> Hsla {
    mix_oklab(t.color("border"), t.color("card"), 0.65)
}

pub(crate) fn axis_font(t: &Tokens) -> Face {
    Face::chart(t, "chart-text-size")
}

pub(crate) fn small_font(t: &Tokens) -> Face {
    Face::chart(t, "chart-text-size-small")
}

/// A mark's corner, as the web's `look.corner`: 0.4 of the radius token, to the whole pixel.
pub(crate) fn mark_corner(t: &Tokens) -> Corner {
    Corner::same((len(t, "radius") * 0.4).floor().max(0.0))
}

/// A heatmap's scale's colors, as the web's `scaleColors`: one token shaded from the card to it in
/// seven steps (12% to all of it), or the first at 10% and 45% over the card, then each in turn.
pub(crate) fn scale_stops(t: &Tokens, scale: &[String]) -> Vec<Hsla> {
    let card = t.color("card");
    match scale {
        [] => vec![card, t.color("chart-2")],
        [one] => {
            let color = token_color(t, one);
            (0..7)
                .map(|i| mix_oklab(color, card, (12.0 + 88.0 * i as f32 / 6.0).round() / 100.0))
                .collect()
        }
        [first, rest @ ..] => {
            let first = token_color(t, first);
            let mut stops = vec![mix_oklab(first, card, 0.1), mix_oklab(first, card, 0.45), first];
            stops.extend(rest.iter().map(|token| token_color(t, token)));
            stops
        }
    }
}

/// The color `share` (0 to 1) of the way along `stops`, mixed between the two it falls between.
pub(crate) fn along(stops: &[Hsla], share: f32) -> Hsla {
    if stops.len() < 2 {
        return stops.first().copied().unwrap_or(transparent_black());
    }
    let share = share.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let i = (share.floor() as usize).min(stops.len() - 2);
    let f = share - i as f32;
    mix_oklab(stops[i + 1], stops[i], f)
}

/// Every how-many-th label of `count` fits in a row `unit` apart: the widest label and 30% more
/// over the room, rounded down, and one more, as ECharts' `interval: 'auto'`.
pub(crate) fn label_every(widest: f32, unit: f32) -> usize {
    ((widest * 1.3).max(7.0) / unit.max(f32::EPSILON)).floor() as usize + 1
}

/// One step of a scale, from its `value` up to the value of the next step, as `ChartStep` on the
/// web. It is a threshold of a gauge or a band of a bullet.
///
/// On a chart of categories, each step after the first is a dashed line at its value. The `value`
/// of the first step is ignored, because this step starts at the start of the axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartStep {
    pub value: Option<f64>,
    /// A color token. The default is the muted text color. The bands of a bullet without a color
    /// are shades of it, with the darkest first.
    pub color: Option<String>,
    /// The meaning of the step, such as Poor. The legend of a bullet shows it.
    pub label: Option<String>,
}

impl ChartStep {
    pub fn new(value: Option<f64>) -> Self {
        Self {
            value,
            ..Default::default()
        }
    }

    pub fn color(mut self, token: impl Into<String>) -> Self {
        self.color = Some(token.into());
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// A line down the chart at one category of `x`, as `ChartMark` on the web, such as the start of a
/// forecast or a release.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartMark {
    pub x: String,
    /// The meaning of the line, as text at its top.
    pub label: Option<String>,
    /// A color token. The default is the muted text color.
    pub color: Option<String>,
}

impl ChartMark {
    pub fn new(x: impl Into<String>) -> Self {
        Self {
            x: x.into(),
            ..Default::default()
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn color(mut self, token: impl Into<String>) -> Self {
        self.color = Some(token.into());
        self
    }
}

/// A line across the chart at one value, as `ChartTarget` on the web. It is a target or a
/// reference, and the value axis always includes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartTarget {
    pub value: f64,
    /// The meaning of the line, such as Target, before its value at the end of the line.
    pub label: Option<String>,
    /// A color token. The default is the muted text color.
    pub color: Option<String>,
}

impl ChartTarget {
    pub fn new(value: f64) -> Self {
        Self {
            value,
            ..Default::default()
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn color(mut self, token: impl Into<String>) -> Self {
        self.color = Some(token.into());
        self
    }
}

/// A dashed line across a plot at a value, already in its color and with its words: a step after
/// the first, a target, a threshold.
#[derive(Clone, Debug)]
pub(crate) struct Across {
    pub value: f64,
    pub color: Hsla,
    /// Written at the line's end, above it.
    pub text: Option<String>,
    /// Its value written short after `text`, by the chart's own writer.
    pub tick: bool,
    pub width: f32,
}

/// A dashed line down a plot at a category, already in its color, with its label at its top.
#[derive(Clone, Debug)]
pub(crate) struct Down {
    pub at: usize,
    pub color: Hsla,
    pub label: Option<String>,
}

/// The dash and gap a mark line is drawn with.
const DASH: (f32, f32) = (4.0, 4.0);

/// The room above a plot its marks' labels take, as the web's `markRoom`: the small text and 12
/// where a mark has a label, else 10.
pub(crate) fn mark_room(t: &Tokens, downs: &[Down]) -> f32 {
    if downs.iter().any(|d| d.label.is_some()) {
        len(t, "chart-text-size-small") + 12.0
    } else {
        10.0
    }
}

/// Lines across `plot` at their values (`y` places one), each dashed in its color, its words
/// written at its end above it in the small text, as ECharts' `insideEndTop`; one past the axis is
/// left out.
pub(crate) fn draw_across(
    painter: &Painter,
    t: &Tokens,
    plot: Rect,
    lines: &[Across],
    y: impl Fn(f64) -> Option<f32>,
    tick: impl Fn(f64) -> String,
) {
    for line in lines {
        let Some(at) = y(line.value) else { continue };
        if at < plot.top() - 0.5 || at > plot.bottom() + 0.5 {
            continue;
        }
        painter.dashed(
            &[pos2(plot.left(), at), pos2(plot.right(), at)],
            Stroke::new(line.width, line.color),
            DASH.0,
            DASH.1,
        );
        let text = match (&line.text, line.tick) {
            (Some(text), true) => Some(format!("{text} {}", tick(line.value))),
            (None, true) => Some(tick(line.value)),
            (text, false) => text.clone(),
        };
        if let Some(text) = text {
            painter.text(
                pos2(plot.right(), at - 5.0),
                Anchor::RightBottom,
                text,
                &small_font(t),
                line.color,
            );
        }
    }
}

/// Lines down `plot` at their categories (`x` places one), each dashed in its color with its label
/// over its top in the small text, as ECharts' markLine label at `end`.
pub(crate) fn draw_down(painter: &Painter, t: &Tokens, plot: Rect, lines: &[Down], x: impl Fn(usize) -> f32) {
    for line in lines {
        let at = x(line.at);
        painter.dashed(
            &[pos2(at, plot.bottom()), pos2(at, plot.top())],
            Stroke::new(1.0, line.color),
            DASH.0,
            DASH.1,
        );
        if let Some(label) = &line.label {
            painter.text(
                pos2(at, plot.top() - 5.0),
                Anchor::CenterBottom,
                label,
                &small_font(t),
                line.color,
            );
        }
    }
}

/// A figure on a line with none before or after it: a dot 5 across, as the line has nothing to join
/// it to.
pub(crate) fn lone_point(painter: &Painter, at: Pos2, color: Hsla) {
    painter.circle_filled(at, 2.5, color);
}

/// The axis pointer at a category of a plot of lines: a dashed line 1 wide in the muted ink.
pub(crate) fn pointer_line(painter: &Painter, t: &Tokens, x: f32, plot: Rect) {
    painter.dashed(
        &[pos2(x, plot.top()), pos2(x, plot.bottom())],
        Stroke::new(1.0, t.color("muted-foreground")),
        DASH.0,
        DASH.1,
    );
}

/// How strong a series is drawn while another one is emphasized, as the theme's `blur`: a line at
/// 20%, an area at 4% and a bar or a point at 25%; all of it otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Blur {
    pub line: f32,
    pub area: f32,
    pub mark: f32,
}

impl Blur {
    pub const NONE: Blur = Blur {
        line: 1.0,
        area: 1.0,
        mark: 1.0,
    };
    pub const BLURRED: Blur = Blur {
        line: 0.2,
        area: 0.04,
        mark: 0.25,
    };

    /// The blur of `name` while `hovered` is emphasized: none for it, or where none is.
    pub fn of(name: &str, hovered: Option<&str>) -> Blur {
        match hovered {
            Some(one) if one != name => Self::BLURRED,
            _ => Self::NONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::Rgba;

    use super::*;

    #[test]
    fn states_are_drawn_in_their_tokens() {
        assert_eq!(status_token("completed_with_errors"), "status-completed-with-errors");
        assert_eq!(status_token("failed"), "status-failed");
        assert_eq!(status_token("good"), "good");
        assert_eq!(status_token("neutral"), "faint");
    }

    #[test]
    fn a_token_the_theme_lacks_is_muted() {
        let t = Tokens::resolve(&sokkel_gpui::Appearance::default(), false, false);
        let muted = t.color("muted-foreground");
        assert_eq!(token_color(&t, "chart-9"), muted);
        assert_eq!(token_color(&t, "#ff0000"), muted);
        assert_eq!(token_color(&t, "nothing/50"), muted.opacity(0.5));
        assert_eq!(token_color(&t, "chart-2/45"), t.color_at("chart-2", 0.45));
    }

    #[test]
    fn only_another_series_is_blurred() {
        assert_eq!(Blur::of("a", None), Blur::NONE);
        assert_eq!(Blur::of("a", Some("a")), Blur::NONE);
        assert_eq!(Blur::of("a", Some("b")), Blur::BLURRED);
    }

    #[test]
    fn oklab_mixes_land_between_their_ends() {
        let (a, b): (Hsla, Hsla) = (gpui::rgb(0x0064c8).into(), gpui::white());
        let (whole, none) = (Rgba::from(mix_oklab(a, b, 1.0)), Rgba::from(mix_oklab(a, b, 0.0)));
        assert!((whole.b - 200.0 / 255.0).abs() < 0.005);
        assert!((none.r - 1.0).abs() < 0.005);
        let half = Rgba::from(mix_oklab(a, b, 0.5));
        assert!(half.r > 0.05 && half.r < 0.95);
    }
}
