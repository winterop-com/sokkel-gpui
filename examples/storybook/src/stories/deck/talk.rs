//! Tidevann's talk: how the harbor project's nightly-export moved from a cron line to the scheduler.

use gpui::{IntoElement, div, prelude::*, relative};
use sokkel_gpui::{TextExt, TextRole, col, row, tokens};
use sokkel_gpui_presentation::{
    ComparisonSlide, DeckCaption, DeckCue, DeckSlide, PictureSlide, QuoteSlide, Slide, SlideView, StatementSlide,
    StepsSlide, TitleSlide,
};

use super::harbor::{HARBOR, harbor};

/// The four steps nightly-export runs, in order.
pub const EXPORT_STEPS: [&str; 4] = ["Fetch", "Transform", "Validate", "Upload"];
/// The talk's three chapters, by the slide each starts at.
pub const TALK_CHAPTERS: [(&str, usize); 3] = [("The problem", 0), ("The move", 2), ("Since the move", 5)];

pub fn title() -> TitleSlide {
    TitleSlide::new("Nightly-export moves to the scheduler")
        .kicker("Harbor · Tidevann")
        .subtitle("How the harbor project's export left a cron line behind")
}

pub fn problem() -> StatementSlide {
    StatementSlide::new("One cron line on one host ran the whole export.").kicker("The problem")
}

pub fn the_move() -> ComparisonSlide {
    ComparisonSlide::new(
        "A cron line on one host, no retries, no log",
        "A scheduled job on the worker, retried twice, every run logged",
    )
    .kicker("The move")
    .headline("Same job, new home")
}

pub fn steps() -> StepsSlide {
    StepsSlide::new(EXPORT_STEPS)
        .kicker("Nightly-export · 02:00")
        .headline("Four steps, every night")
}

pub fn picture() -> PictureSlide {
    PictureSlide::new(harbor())
        .alt(HARBOR)
        .kicker("Harbor project")
        .headline("Where the export lands")
}

pub fn figure() -> StatementSlide {
    StatementSlide::new("of nightly runs done before six")
        .kicker("Since the move")
        .figure("99.8%")
        .detail("412 nights on the scheduler")
}

pub fn quote() -> QuoteSlide {
    QuoteSlide::new("We stopped watching the export. It just runs.")
        .kicker("From the harbor team")
        .name("Grace Lind")
        .role("Harbor project")
}

/// The app's own drawing on a slide, its lengths and words through the slide's scale.
#[derive(IntoElement)]
struct Bars;

impl RenderOnce for Bars {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let (t, view) = (tokens(window, cx), SlideView::of(cx));
        let jobs = [
            ("nightly-export", 132.0),
            ("sync-inventory", 340.0),
            ("rebuild-index", 60.0),
            ("send-digest", 31.0),
        ];
        let bars = jobs.map(|(job, runs)| {
            row()
                .gap(view.px(16.0))
                .child(div().w(view.px(180.0)).flex_none().child(job))
                .child(
                    div()
                        .flex_1()
                        .h(view.px(44.0))
                        .child(div().h_full().w(relative(runs / 340.0)).bg(t.color("chart-1"))),
                )
                .child(div().w(view.px(60.0)).flex_none().text_right().child(runs.to_string()))
        });
        col()
            .size_full()
            .justify_center()
            .gap(view.px(20.0))
            .text_role(&t, TextRole::Body)
            .text_size(view.px(18.0))
            .line_height(view.px(28.0))
            .children(bars)
    }
}

pub fn chart() -> Slide {
    Slide::new().kicker("Runs").headline("Every run, by job").body(Bars)
}

pub fn talk() -> Vec<DeckSlide> {
    vec![
        DeckSlide::new(|_, _, _| title())
            .title("Nightly-export moves to the scheduler")
            .notes("Open with the night it failed twice and Ada ran it by hand before the morning."),
        DeckSlide::new(|_, _, _| problem())
            .title("The problem")
            .notes("Nobody had touched the host in two years. Nothing told us when a run failed."),
        DeckSlide::new(|_, _, _| the_move())
            .title("Before and after")
            .steps(2)
            .notes("Show the before first. The after comes in on the next press."),
        DeckSlide::new(|_, _, _| steps())
            .title("Four steps, every night")
            .steps(EXPORT_STEPS.len())
            .notes("One press per step. Validate is the one that used to fail silently."),
        DeckSlide::new(|_, _, _| picture())
            .title("Where the export lands")
            .steps(2)
            .notes("The archive sits with the harbor team; they read it first thing."),
        DeckSlide::new(|_, _, _| figure())
            .title("On time")
            .notes("One late night, during the worker upgrade in May."),
        DeckSlide::new(|_, _, _| chart())
            .title("Every run, by job")
            .notes("Failed runs now show up here, not in an inbox."),
        DeckSlide::new(|_, _, _| quote()).title("We stopped watching the export"),
    ]
}

/// The talk as an explainer: the moment of the narration each slide and step shows at, over 64
/// seconds times `share`.
pub fn cues(share: f64) -> Vec<DeckCue> {
    let cues = [
        (0.0, 0, 0),
        (6.0, 1, 0),
        (12.0, 2, 0),
        (17.0, 2, 1),
        (22.0, 3, 0),
        (25.0, 3, 1),
        (28.0, 3, 2),
        (31.0, 3, 3),
        (35.0, 4, 0),
        (38.0, 4, 1),
        (44.0, 5, 0),
        (50.0, 6, 0),
        (57.0, 7, 0),
    ];
    cues.map(|(start, slide, step)| DeckCue::new(start * share, slide, step))
        .into()
}

pub fn captions(share: f64) -> Vec<DeckCaption> {
    let said = [
        (0.0, 5.5, "This is how the harbor project's nightly export moved."),
        (6.0, 11.5, "For two years, one cron line on one host ran all of it."),
        (12.0, 16.5, "So we gave the same job a new home."),
        (17.0, 21.5, "On the worker it retries twice, and every run is logged."),
        (22.0, 24.5, "Every night at two, it fetches,"),
        (25.0, 27.5, "transforms,"),
        (28.0, 30.5, "validates,"),
        (31.0, 34.5, "and uploads."),
        (35.0, 43.5, "The files land in the harbor's archive by morning."),
        (44.0, 49.5, "Since the move, almost every run is done before six."),
        (50.0, 56.5, "Failed runs now show up here, not in an inbox."),
        (57.0, 64.0, "As Grace put it: we stopped watching the export."),
    ];
    said.map(|(start, end, text)| DeckCaption::new(start * share, end * share, text))
        .into()
}

/// The explainer's chapters, each starting at its first slide's cue.
pub fn timed_chapters() -> Vec<(&'static str, f64)> {
    let cues = cues(1.0);
    let starts = |slide| {
        cues.iter()
            .find(|cue| cue.stop.slide == slide)
            .map_or(0.0, |cue| cue.start)
    };
    TALK_CHAPTERS.map(|(title, slide)| (title, starts(slide))).into()
}

/// The narration's loudness, made up: words with breaths between them.
pub fn levels() -> Vec<f32> {
    let level = |nth: usize| {
        let nth = nth as f32;
        let word = (nth * 0.9).sin().abs() * 0.6 + (nth * 2.3).cos().abs() * 0.4;
        let breath = (nth * 0.17).sin().abs().max(0.15);
        word * breath
    };
    (0..96).map(level).collect()
}
