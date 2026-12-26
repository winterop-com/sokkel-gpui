//! The loops that a new edge would close, after `cycles` of sokkel-ui-graph.

use std::collections::{HashMap, VecDeque};

use gpui::SharedString;

/// A step for the search for loops: its code, and the codes of the steps that it needs.
/// `PipelineStep` and `RunStep` have this trait.
pub trait StepNeeds {
    fn code(&self) -> &str;
    fn needs(&self) -> &[SharedString];
}

impl<S: AsRef<str>> StepNeeds for (S, Vec<SharedString>) {
    fn code(&self) -> &str {
        self.0.as_ref()
    }

    fn needs(&self) -> &[SharedString] {
        &self.1
    }
}

/// The loop that an edge from `source` to `target` would close. The result is the codes on the
/// shortest path from `target` to `source`. The new edge then closes the loop back to `target`.
///
/// It is `[source]` when the edge would connect a step to itself, and `None` when there is no loop.
pub fn cycle_path<S: StepNeeds>(steps: &[S], source: &str, target: &str) -> Option<Vec<SharedString>> {
    if source == target {
        return Some(vec![source.to_owned().into()]);
    }
    // what comes after each step, in the order the steps are given
    let mut after: HashMap<&str, Vec<&str>> = HashMap::new();
    for step in steps {
        for need in step.needs() {
            after.entry(need.as_str()).or_default().push(step.code());
        }
    }
    let mut from: HashMap<&str, Option<&str>> = HashMap::from([(target, None)]);
    let mut queue = VecDeque::from([target]);
    while let Some(at) = queue.pop_front() {
        if at == source {
            let mut path = Vec::new();
            let mut back = Some(at);
            while let Some(code) = back {
                path.push(code.to_owned().into());
                back = from.get(code).copied().flatten();
            }
            path.reverse();
            return Some(path);
        }
        for &next in after.get(at).into_iter().flatten() {
            if from.contains_key(next) {
                continue;
            }
            from.insert(next, Some(at));
            queue.push_back(next);
        }
    }
    None
}

/// Whether an edge from `source` to `target` would close a loop, because a path from `target` to
/// `source` already exists.
pub fn would_cycle<S: StepNeeds>(steps: &[S], source: &str, target: &str) -> bool {
    cycle_path(steps, source, target).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain() -> Vec<(&'static str, Vec<SharedString>)> {
        vec![
            ("fetch", vec![]),
            ("transform", vec!["fetch".into()]),
            ("validate", vec!["transform".into()]),
            ("upload", vec!["validate".into()]),
        ]
    }

    #[test]
    fn an_edge_back_up_a_chain_closes_the_loop_through_it() {
        assert_eq!(
            cycle_path(&chain(), "upload", "transform"),
            Some(vec!["transform".into(), "validate".into(), "upload".into()])
        );
    }

    #[test]
    fn an_edge_down_a_chain_closes_none() {
        assert_eq!(cycle_path(&chain(), "fetch", "upload"), None);
        assert!(!would_cycle(&chain(), "transform", "upload"));
    }

    #[test]
    fn an_edge_to_itself_is_a_loop_of_one() {
        assert_eq!(cycle_path(&chain(), "fetch", "fetch"), Some(vec!["fetch".into()]));
    }
}
