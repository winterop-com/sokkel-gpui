//! The pulls, as the web's `engine/downloads.ts` runs them: a few at a time as the preferences
//! allow, the rest queued; each at the speed its source gives, shared under the bandwidth limit;
//! paused, resumed, cancelled and tried again; refused when the disk has no room. A finished pull
//! lands in the library with its files.

use super::{Engine, Notice, Task};
use crate::data::catalog::{CatalogEntry, Variant, entry_of, model_id};
use crate::data::disk::usage_of;
use crate::data::format::{MB, bytes};
use crate::data::model::{Download, DownloadState, Level, LogSource, Source};
use crate::data::seed::model_of;

/// How often the pulls move along.
const TICK: i64 = 400;

/// Bytes a second each source gives one pull, before the limit.
fn source_speed(source: Source) -> f64 {
    match source {
        Source::Hub => 92.0 * MB,
        Source::Runner => 640.0 * MB,
        Source::Desktop => 480.0 * MB,
    }
}

/// How fast a source gives a pull at a moment: it wanders a little, as a network does.
pub fn speed_of(download: &Download, now: i64) -> f64 {
    let phase = (download.started % 997) as f64 / 997.0;
    let now = now as f64;
    let wander = 0.18 * (now / 1700.0 + phase * 6.0).sin() + 0.06 * (now / 430.0 + phase * 11.0).sin();
    source_speed(download.source) * (0.82 + wander)
}

impl Engine {
    /// The pull of an entry's variant under way, waiting or paused, if there is one.
    pub fn active_pull(&self, entry: &str, quant: &str) -> Option<&Download> {
        let mut pulls = self.downloads.rows().iter();
        pulls.find(|one| one.entry == entry && one.quant == quant && one.state.going())
    }

    /// Starts pulling an entry's variant, or says why it cannot.
    pub fn pull(&mut self, entry: &CatalogEntry, variant: &Variant) -> Result<(), String> {
        if self.model(&model_id(&entry.name, &variant.quant)).is_some() {
            return Err(format!("{} {} is already in the library.", entry.name, variant.quant));
        }
        if self.active_pull(&entry.id, &variant.quant).is_some() {
            return Ok(());
        }
        let now = self.now;
        self.downloads
            .create(|id| Download {
                id,
                entry: entry.id.clone(),
                quant: variant.quant.clone(),
                name: entry.name.clone(),
                publisher: entry.publisher.clone(),
                source: entry.source,
                format: variant.format,
                size: variant.size,
                done: 0.0,
                speed: 0.0,
                state: DownloadState::Queued,
                started: now,
                ended: None,
                error: None,
            })
            .ok();
        let said = format!(
            "queued {} {} ({}) from {}",
            entry.name,
            variant.quant,
            bytes(variant.size),
            entry.source.label()
        );
        self.log(Level::Info, LogSource::Pull, said);
        self.arm_pulls();
        Ok(())
    }

    pub fn pause_pull(&mut self, id: &str) {
        self.change_pull(id, |one| {
            one.state = DownloadState::Paused;
            one.speed = 0.0;
        });
    }

    pub fn resume_pull(&mut self, id: &str) {
        self.change_pull(id, |one| {
            one.state = DownloadState::Queued;
            one.error = None;
        });
        self.arm_pulls();
    }

    pub fn cancel_pull(&mut self, id: &str) {
        let now = self.now;
        let cancelled = self.downloads.update(id, |one| {
            one.state = DownloadState::Cancelled;
            one.speed = 0.0;
            one.done = 0.0;
            one.ended = Some(now);
        });
        if let Ok(one) = cancelled {
            let said = format!("cancelled {} {}; its partial files were removed", one.name, one.quant);
            self.log(Level::Info, LogSource::Pull, said);
        }
    }

    pub fn retry_pull(&mut self, id: &str) {
        let now = self.now;
        self.change_pull(id, |one| {
            one.state = DownloadState::Queued;
            one.done = 0.0;
            one.speed = 0.0;
            one.error = None;
            one.ended = None;
            one.started = now;
        });
        self.arm_pulls();
    }

    /// Takes the pulls that ended (landed, cancelled or failed) off the list.
    pub fn clear_ended(&mut self) {
        let ended = self.downloads.rows().iter().filter(|one| one.state.ended());
        for id in ended.map(|one| one.id.clone()).collect::<Vec<_>>() {
            self.downloads.remove(&id).ok();
        }
    }

    fn change_pull(&mut self, id: &str, change: impl FnOnce(&mut Download)) {
        self.downloads.update(id, change).ok();
    }

    /// Has the pulls move along at the next beat of [`TICK`], counted from the start as the web's
    /// interval is; nothing is asked for while none runs or waits.
    pub(super) fn arm_pulls(&mut self) {
        let moving = |one: &Download| matches!(one.state, DownloadState::Running | DownloadState::Queued);
        let armed = self.queue.iter().any(|(_, _, task)| *task == Task::Pull);
        if !armed && self.downloads.rows().iter().any(moving) {
            self.after(TICK - (self.now - self.started).rem_euclid(TICK), Task::Pull);
        }
    }

    pub(super) fn move_pulls(&mut self) {
        let now = self.now;
        let rows = self.downloads.rows().to_vec();
        let mut running: Vec<Download> = rows
            .iter()
            .filter(|one| one.state == DownloadState::Running)
            .cloned()
            .collect();
        // waiting pulls start, oldest first, as slots free up
        let mut waiting: Vec<&Download> = rows.iter().filter(|one| one.state == DownloadState::Queued).collect();
        waiting.sort_by_key(|one| one.started);
        for one in waiting {
            if running.len() as f64 >= self.prefs.parallel {
                break;
            }
            let usage = usage_of(&self.prefs.root, self.models.rows(), &rows);
            if usage.free < one.size - one.done {
                let error = format!(
                    "Not enough room on {}: {} needed, {} free.",
                    usage.disk.name,
                    bytes(one.size - one.done),
                    bytes(usage.free)
                );
                let said = format!("{} {}: {error}", one.name, one.quant);
                self.change_pull(&one.id, |row| {
                    row.state = DownloadState::Failed;
                    row.error = Some(error);
                    row.ended = Some(now);
                    row.speed = 0.0;
                });
                self.log(Level::Error, LogSource::Pull, said);
                continue;
            }
            self.change_pull(&one.id, |row| row.state = DownloadState::Running);
            let said = format!("pulling {} {} from {}", one.name, one.quant, one.source.label());
            self.log(Level::Info, LogSource::Pull, said);
            running.push(one.clone());
        }
        let limit = if self.prefs.bandwidth > 0.0 {
            self.prefs.bandwidth * MB / running.len().max(1) as f64
        } else {
            f64::INFINITY
        };
        for one in running {
            let speed = speed_of(&one, now).min(limit);
            let done = one.size.min(one.done + speed * TICK as f64 / 1000.0);
            if done < one.size {
                self.change_pull(&one.id, |row| {
                    row.done = done;
                    row.speed = speed;
                });
            } else {
                self.land(&one);
            }
        }
        self.arm_pulls();
    }

    fn land(&mut self, one: &Download) {
        let now = self.now;
        let found = entry_of(&one.entry).and_then(|entry| {
            let variant = entry.variants.iter().find(|each| each.quant == one.quant)?;
            Some((entry, variant))
        });
        let Some((entry, variant)) = found else {
            self.change_pull(&one.id, |row| {
                row.state = DownloadState::Failed;
                row.error = Some("The source no longer lists this model.".to_owned());
                row.ended = Some(now);
                row.speed = 0.0;
            });
            return;
        };
        let model = model_of(entry, variant, one.source, now);
        let said = format!(
            "{} {} is in the library ({}, {} files)",
            one.name,
            one.quant,
            bytes(model.size),
            model.files.len()
        );
        // a model already there, as from a pull of the same variant from elsewhere, is kept once
        if self.model(&model.id).is_none() {
            self.models.insert([model]).ok();
        }
        let done = self.downloads.update(&one.id, |row| {
            row.state = DownloadState::Done;
            row.done = row.size;
            row.speed = 0.0;
            row.ended = Some(now);
        });
        self.log(Level::Info, LogSource::Pull, said);
        self.notices.extend(done.ok().map(Notice::Pulled));
    }
}
