//! Takes every story's picture and compares it with the saved one.
//!
//! `make snap ONLY=button` takes the ones whose name holds "button"; `UPDATE_SNAPSHOTS=1` saves
//! what was drawn. Look at a picture before saving it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Instant;

use sokkel_gpui::{Appearance, Scheme, set_now};
use sokkel_gpui_testkit::{Stage, compare};
use storybook::{Act, Story, stories};

/// The time in every picture, 2026-12-31 12:00 UTC. With the clock of the computer, a date such as "Dec 3" gets its year
/// when a new year starts.
const NOW: i64 = 1_798_718_400_000;

fn main() {
    // cargo's own flags are not names to look for
    let only: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let only = only
        .into_iter()
        .chain(std::env::var("ONLY").ok().filter(|o| !o.is_empty()))
        .flat_map(|words| words.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let mut shots: Vec<(String, Story, Scheme, Option<Act>)> = Vec::new();
    for story in stories::all() {
        let slug = story.slug();
        shots.push((slug.clone(), story.clone(), Scheme::Light, None));
        if story.dark {
            shots.push((format!("{slug}_dark"), story.clone(), Scheme::Dark, None));
        }
        for (name, act) in story.acts.clone() {
            shots.push((
                format!("{slug}_{}", name.replace(' ', "_")),
                story.clone(),
                Scheme::Light,
                Some(act),
            ));
        }
    }
    let mut names: Vec<&str> = shots.iter().map(|(name, ..)| name.as_str()).collect();
    names.sort_unstable();
    if let Some(pair) = names.windows(2).find(|pair| pair[0] == pair[1]) {
        eprintln!("two stories are both named {}", pair[0]);
        std::process::exit(1);
    }
    shots.retain(|(name, ..)| only.is_empty() || only.iter().any(|o| name.contains(o.as_str())));

    let start = Instant::now();
    let count = shots.len();
    let mut failed = Vec::new();
    let mut slowest = Vec::new();
    for (name, story, scheme, act) in shots {
        let began = Instant::now();
        let path = folder.join(story.family).join(format!("{name}.png"));
        let drawn = catch_unwind(AssertUnwindSafe(|| {
            let mut stage = Stage::new(
                story.size,
                story.phone,
                Appearance {
                    scheme,
                    ..Default::default()
                },
                |window, cx| {
                    set_now(Some(NOW), cx);
                    (story.build)(window, cx)
                },
            );
            if let Some(act) = act {
                act(&mut stage);
            }
            stage.image()
        }));
        match drawn {
            Ok(image) => {
                if let Err(difference) = compare(&path, &image) {
                    failed.push(format!("{name}: {difference:?}"));
                }
            }
            Err(_) => failed.push(format!("{name}: panicked, see above")),
        }
        slowest.push((began.elapsed().as_millis(), name));
    }
    println!(
        "{count} pictures in {:.1} s, {} differ",
        start.elapsed().as_secs_f32(),
        failed.len()
    );
    if std::env::var_os("TIMES").is_some() {
        slowest.sort_unstable();
        for (ms, name) in slowest.iter().rev().take(25) {
            println!("  {ms} ms  {name}");
        }
    }
    for line in &failed {
        println!("  {line}");
    }
    if !failed.is_empty() {
        std::process::exit(1);
    }
}
