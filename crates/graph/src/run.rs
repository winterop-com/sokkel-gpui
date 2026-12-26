//! A run of a pipeline as a graph. Each step shows its progress, and the edges show the path of the
//! run.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, ElementId, SharedString, Window, prelude::*};

use crate::canvas::{GraphCanvas, GraphOptioned, GraphOptions};
use crate::cycles::StepNeeds;
use crate::edge::{EdgeMotion, EdgeTone, GraphLink};
use crate::node::{GraphNode, GraphNodeWords, format_duration};

/// How long a handover's pulse takes to settle.
const PULSE: Duration = Duration::from_millis(600);

/// The states a run has not reached yet, whose edges are drawn quiet.
fn ahead(status: &str) -> bool {
    matches!(status, "queued" | "pending" | "waiting" | "skipped" | "cancelled")
}

/// The states in which a step has an output to hand on.
fn produced(status: &str) -> bool {
    matches!(status, "succeeded" | "completed_with_errors")
}

/// The states in which a step can still read what an edge brings it.
fn reading(status: &str) -> bool {
    matches!(status, "pending" | "queued" | "waiting" | "running")
}

/// One step of a run: the step of the pipeline, with its progress.
#[derive(Clone)]
pub struct RunStep {
    node: GraphNode,
    needs: Vec<SharedString>,
    duration_ms: Option<f64>,
}

impl RunStep {
    /// A step with a code. `status` is a run state, or a state that the app added with
    /// `set_statuses`.
    pub fn new(code: impl Into<SharedString>, status: impl Into<SharedString>) -> Self {
        Self {
            node: GraphNode::new(code).status(status),
            needs: Vec::new(),
            duration_ms: None,
        }
    }

    /// The codes of the steps before this one.
    pub fn needs(mut self, needs: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.needs = needs.into_iter().map(Into::into).collect();
        self
    }

    pub fn duration_ms(mut self, ms: impl Into<Option<f64>>) -> Self {
        self.duration_ms = ms.into();
        self
    }

    /// The progress, from 0 to 1, along the bottom of the box.
    pub fn progress(mut self, share: impl Into<Option<f32>>) -> Self {
        if let Some(share) = share.into() {
            self.node = self.node.progress(share);
        }
        self
    }

    fn status(&self) -> &str {
        self.node.status.as_deref().unwrap_or_default()
    }
}

impl RunStep {
    pub(crate) fn node(&self) -> &GraphNode {
        &self.node
    }
}

impl GraphNodeWords for RunStep {
    fn node_mut(&mut self) -> &mut GraphNode {
        &mut self.node
    }
}

impl StepNeeds for RunStep {
    fn code(&self) -> &str {
        &self.node.code
    }

    fn needs(&self) -> &[SharedString] {
        &self.needs
    }
}

/// An edge of a run, from the states of its two ends.
///
/// - Its color is that of the last state of its source.
/// - It is dashed to a step that was skipped.
/// - It moves while its source has made its output and its target still runs.
///
/// `handing` is a source that just made its output. It sends one pulse to each step that can still
/// read it.
pub fn run_link(
    source: (impl Into<SharedString>, Option<&str>),
    target: (impl Into<SharedString>, Option<&str>),
    handing: bool,
) -> GraphLink {
    let (from, to) = (source.1, target.1);
    let mut link = GraphLink::new(source.0, target.0).dashed(to == Some("skipped"));
    link.tone = match to {
        Some("running") => EdgeTone::Strong,
        Some(status) if ahead(status) => EdgeTone::Quiet,
        _ => EdgeTone::Plain,
    };
    link.tint = from
        .filter(|status| !ahead(status) && *status != "running")
        .map(|status| SharedString::from(status.to_owned()));
    if from.is_some_and(produced) && to.is_some_and(reading) {
        link.motion = match (handing, to) {
            (true, _) => Some(EdgeMotion::Pulse),
            (_, Some("running")) => Some(EdgeMotion::Flowing),
            _ => None,
        };
    }
    link
}

/// The steps that have just produced their output, and when: in the state seen before they had
/// not. One not seen before has handed nothing over, so opening a finished run pulses nothing, and
/// neither does another run shown in its place: one where a step seen before is gone, or stands at
/// a state it had left.
#[derive(Default)]
struct Handovers {
    before: Option<HashMap<SharedString, SharedString>>,
    handing: HashSet<SharedString>,
    since: Option<Instant>,
}

impl Handovers {
    fn see(&mut self, steps: &[RunStep], now: Instant) {
        let states = steps
            .iter()
            .map(|step| (step.node.code.clone(), step.node.status.clone().unwrap_or_default()));
        let states: HashMap<_, _> = states.collect();
        if self.before.as_ref() == Some(&states) {
            return;
        }
        let other = |before: &HashMap<SharedString, SharedString>| {
            before.iter().any(|(code, was)| {
                let back = |now: &SharedString| produced(was) && reading(now);
                states.get(code).is_none_or(back)
            })
        };
        let other = self.before.as_ref().is_some_and(other);
        if other {
            (self.before, self.since) = (None, None);
        }
        if let Some(before) = self.before.replace(states) {
            let fresh = steps.iter().filter(|step| {
                let was = before.get(&step.node.code);
                was.is_some_and(|was| !produced(was)) && produced(step.status())
            });
            let fresh: HashSet<_> = fresh.map(|step| step.node.code.clone()).collect();
            if !fresh.is_empty() {
                (self.handing, self.since) = (fresh, Some(now));
            }
        }
    }

    /// How far the pulse has settled, 1 when none is under way.
    fn pulse(&self, now: Instant) -> f32 {
        self.since.map_or(1.0, |since| {
            (now.duration_since(since).as_secs_f32() / PULSE.as_secs_f32()).min(1.0)
        })
    }
}

/// A run of a pipeline. The box of each step has the color of its state, its duration and its
/// progress, and the items of a fan-out. The edges show the path of the run ([`run_link`]).
///
/// The boxes keep room for a duration and for the words in `reserve`, so a new state of a step
/// moves no node. If an app shows one run after another, each must have its own id.
#[derive(IntoElement)]
pub struct RunGraph {
    id: ElementId,
    steps: Vec<RunStep>,
    selected: Option<SharedString>,
    format: Rc<dyn Fn(f64) -> String>,
    options: GraphOptions,
}

impl RunGraph {
    pub fn new(id: impl Into<ElementId>, steps: impl IntoIterator<Item = RunStep>) -> Self {
        Self {
            id: id.into(),
            steps: steps.into_iter().collect(),
            selected: None,
            format: Rc::new(format_duration),
            options: GraphOptions::default(),
        }
    }

    pub fn selected(mut self, code: impl Into<Option<SharedString>>) -> Self {
        self.selected = code.into();
        self
    }

    /// Writes the milliseconds of a step, in place of [`format_duration`].
    pub fn format_duration(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Rc::new(format);
        self
    }
}

impl GraphOptioned for RunGraph {
    fn options_mut(&mut self) -> &mut GraphOptions {
        &mut self.options
    }
}

impl RenderOnce for RunGraph {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let seen = window.use_keyed_state((self.id.clone(), "handovers"), cx, |_, _| Handovers::default());
        let (pulse, handing) = seen.update(cx, |seen, _| {
            seen.see(&self.steps, now);
            let pulse = seen.pulse(now);
            (
                pulse,
                if pulse < 1.0 {
                    seen.handing.clone()
                } else {
                    HashSet::new()
                },
            )
        });
        let still = cx.reduce_motion();
        let status: HashMap<_, _> = self.steps.iter().map(|step| (&step.node.code, step.status())).collect();
        let links = self.steps.iter().flat_map(|step| {
            step.needs.iter().map(|need| {
                run_link(
                    (need.clone(), status.get(need).copied()),
                    (step.node.code.clone(), Some(step.status())),
                    !still && handing.contains(need),
                )
            })
        });
        let links: Vec<_> = links.collect();
        let format = self.format;
        let nodes = self.steps.into_iter().map(|step| match step.duration_ms {
            Some(ms) => step.node.duration(format(ms)),
            None => step.node,
        });
        GraphCanvas::new(self.id, nodes, links)
            .selected(self.selected)
            .pulse(1.0 - (1.0 - pulse).powi(3))
            .options(self.options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(from: &str, to: &str, handing: bool) -> GraphLink {
        run_link(("a", Some(from)), ("b", Some(to)), handing)
    }

    #[test]
    fn an_edge_says_where_the_run_went() {
        let fed = link("succeeded", "running", false);
        assert_eq!((fed.tone, fed.motion), (EdgeTone::Strong, Some(EdgeMotion::Flowing)));
        assert_eq!(fed.tint.as_deref(), Some("succeeded"));
        let ahead = link("running", "queued", false);
        assert_eq!((ahead.tone, ahead.tint, ahead.motion), (EdgeTone::Quiet, None, None));
        let skipped = link("failed", "skipped", true);
        assert_eq!((skipped.dashed, skipped.motion), (Some(true), None));
        assert_eq!(link("succeeded", "queued", true).motion, Some(EdgeMotion::Pulse));
        assert_eq!(link("succeeded", "succeeded", true).motion, None);
    }

    #[test]
    fn a_step_pulses_once_as_it_produces() {
        let now = Instant::now();
        let run = |status: &'static str| [RunStep::new("fetch", status)];
        let mut seen = Handovers::default();
        seen.see(&run("succeeded"), now);
        assert_eq!(seen.pulse(now), 1.0, "a finished run opened pulses nothing");
        seen.see(&run("running"), now);
        seen.see(&run("succeeded"), now);
        assert!(seen.handing.contains("fetch"));
        assert_eq!((seen.pulse(now), seen.pulse(now + PULSE)), (0.0, 1.0));
    }

    #[test]
    fn another_run_in_its_place_pulses_nothing() {
        let now = Instant::now();
        let run =
            |fetch: &'static str, check: &'static str| [RunStep::new("fetch", fetch), RunStep::new("check", check)];
        let mut seen = Handovers::default();
        seen.see(&run("succeeded", "running"), now);
        seen.see(&run("queued", "succeeded"), now);
        assert_eq!(seen.pulse(now), 1.0, "a step is back where it had been");
        seen.see(
            &[RunStep::new("load", "succeeded"), RunStep::new("check", "succeeded")],
            now,
        );
        assert_eq!(seen.pulse(now), 1.0, "a step is gone");
        let mut grown = Handovers::default();
        grown.see(&[RunStep::new("fetch", "running")], now);
        grown.see(&run("succeeded", "queued"), now);
        assert_eq!(grown.pulse(now), 0.0, "a run may gain a step");
    }
}
