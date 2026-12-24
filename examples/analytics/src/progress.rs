//! Where the goals people set stand, as the web's `Goals.tsx` reads them: how far along each is,
//! whether it is on pace, and its line toward the target.

use crate::days::{short_day, start_of};
use crate::metrics::{Figures, Segment};
use crate::model::{Goal, Metric};
use crate::world::World;

/// A goal's figure at each of the moments, which come in order: a level such as MRR then, or a
/// sum such as revenue since the goal began.
pub fn figures(world: &World, goal: &Goal, moments: &[i64]) -> Vec<f64> {
    let figures = Figures::new(world);
    let segment = Segment {
        plan: goal.plan,
        region: goal.region,
    };
    if !goal.metric.sums() {
        let level = figures.levels(segment, moments);
        let read = match goal.metric {
            Metric::Mrr => level.mrr,
            Metric::Paying => level.paying,
            _ => level.active,
        };
        return read.into_iter().map(|v| v as f64).collect();
    }
    let mut sum = 0.0;
    let mut last = start_of(goal.start, &world.zone);
    moments
        .iter()
        .map(|&at| {
            if at > last {
                sum += if goal.metric == Metric::Revenue {
                    figures.revenue(segment, last, at) as f64
                } else {
                    figures.flows(segment, last, at).signups as f64
                };
                last = at;
            }
            sum
        })
        .collect()
}

/// Where a goal stands: where it began, where it is, how far along, where it should be by now,
/// and its line from start to due.
pub struct Progress {
    pub began: f64,
    pub current: f64,
    pub share: f64,
    pub projected: f64,
    pub on_track: bool,
    pub done: bool,
    pub over: bool,
    pub labels: Vec<String>,
    pub actual: Vec<Option<f64>>,
    pub pace: Vec<f64>,
}

pub fn progress(world: &World, goal: &Goal) -> Progress {
    let (first, last) = (goal.start, goal.due);
    let (from, to) = (start_of(first, &world.zone), start_of(last + 1, &world.zone));
    let now = world.now.clamp(from, to.max(from));
    let step = if last - first > 120 { 7 } else { 1 };
    let days: Vec<i64> = (first..=last).step_by(step as usize).collect();
    let ends: Vec<i64> = days
        .iter()
        .filter(|&&day| start_of(day, &world.zone) <= world.now)
        .map(|&day| start_of(day + step, &world.zone).min(now))
        .collect();
    let mut moments = vec![from];
    moments.extend(&ends);
    moments.push(now);
    let read = figures(world, goal, &moments);
    let began = if goal.metric.sums() { 0.0 } else { read[0] };
    let current = *read.last().unwrap_or(&0.0);
    let share = if goal.target == began {
        1.0
    } else {
        (current - began) / (goal.target - began)
    };
    let elapsed = ((now - from) as f64 / (to - from) as f64).clamp(0.0, 1.0);
    let expected = began + (goal.target - began) * elapsed;
    let projected = if elapsed == 0.0 {
        current
    } else {
        began + (current - began) / elapsed
    };
    let count = days.len();
    Progress {
        began,
        current,
        share,
        projected,
        on_track: current >= expected,
        done: current >= goal.target,
        over: world.now > to,
        labels: days.iter().map(|&d| short_day(d)).collect(),
        actual: (0..count)
            .map(|i| read.get(i + 1).copied().filter(|_| i < ends.len()))
            .collect(),
        pace: (0..count)
            .map(|i| began + (goal.target - began) * ((i + 1) as f64 / count as f64).min(1.0))
            .collect(),
    }
}
