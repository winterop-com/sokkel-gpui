//! Uses every story as a person does: each tab stop gets Enter, and each named element gets a click. A story must
//! not panic, and the focus must not stay on an element that is not drawn anymore.
//!
//! `ONLY=rail` takes the stories whose name contains "rail". `SHARD=1/4` takes a part of them.

use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
    time::{Duration, Instant},
};

use sokkel_gpui::{Appearance, Scheme};
use sokkel_gpui_testkit::Stage;
use storybook::{Story, stories};

/// The most stops and elements of one story that are pressed.
const MOST: usize = 40;
const TIME: Duration = Duration::from_secs(20);

fn main() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let shard = std::env::var("SHARD").unwrap_or_else(|_| "1/1".into());
    let (part, parts) = shard.split_once('/').expect("SHARD is 1/4");
    let (part, parts): (usize, usize) = (part.parse().unwrap(), parts.parse().unwrap());
    let all: Vec<Story> = stories::all()
        .into_iter()
        .filter(|story| only.split_whitespace().all(|word| story.slug().contains(word)))
        .enumerate()
        .filter(|(i, _)| i % parts == part - 1)
        .map(|(_, story)| story)
        .collect();
    let (count, mut found) = (all.len(), Vec::new());
    for story in all {
        for (how, press) in [("keys", keys as fn(&Story, &mut Vec<String>)), ("pointer", pointer)] {
            let mut said = Vec::new();
            let done = catch_unwind(AssertUnwindSafe(|| press(&story, &mut said)));
            found.extend(said.into_iter().map(|what| format!("{} [{how}] {what}", story.slug())));
            if done.is_err() {
                found.push(format!("{} [{how}] PANIC, see above", story.slug()));
            }
        }
    }
    for line in &found {
        println!("FOUND {line}");
    }
    println!("{count} stories pressed, {} found", found.len());
    std::process::exit(i32::from(!found.is_empty()));
}

fn open(story: &Story) -> Stage {
    let look = Appearance {
        scheme: Scheme::Light,
        ..Default::default()
    };
    let mut stage = Stage::new(story.size, story.phone, look, story.build);
    stage.activate();
    stage
}

/// The focus is on an element that is not drawn, so no element gets the keys.
fn lost(stage: &mut Stage) -> bool {
    stage.update(|window, cx| window.focused(cx).is_some_and(|on| !on.is_rendered(window)))
}

fn names(stage: &mut Stage) -> BTreeSet<String> {
    stage.names().into_iter().map(|(name, _)| name).collect()
}

/// What went away, to tell which element was pressed.
fn gone(before: &BTreeSet<String>, stage: &mut Stage) -> String {
    let after = names(stage);
    let gone: Vec<_> = before.difference(&after).take(4).cloned().collect();
    format!("gone: {gone:?}")
}

fn keys(story: &Story, said: &mut Vec<String>) {
    let mut stage = open(story);
    let began = Instant::now();
    for stop in 1..=MOST {
        if began.elapsed() > TIME {
            break;
        }
        stage.keys("tab");
        if stage.update(|window, cx| window.focused(cx).is_none()) {
            break;
        }
        let before = names(&mut stage);
        for key in ["enter", "down", "escape"] {
            stage.keys(key);
            if lost(&mut stage) {
                said.push(format!(
                    "stop {stop}, {key}: the focus is lost, {}",
                    gone(&before, &mut stage)
                ));
                break;
            }
        }
    }
}

fn pointer(story: &Story, said: &mut Vec<String>) {
    let mut stage = open(story);
    let began = Instant::now();
    let mut done = BTreeSet::new();
    for _ in 0..MOST {
        let next = stage
            .names()
            .into_iter()
            .map(|(name, _)| name)
            .find(|name| !done.contains(name));
        let Some(name) = next.filter(|_| began.elapsed() < TIME) else {
            break;
        };
        done.insert(name.clone());
        let before = names(&mut stage);
        stage.click(&name);
        if lost(&mut stage) {
            said.push(format!(
                "click on {name:?}: the focus is lost, {}",
                gone(&before, &mut stage)
            ));
        }
    }
}
