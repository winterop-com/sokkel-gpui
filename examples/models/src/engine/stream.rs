//! Answers as they are written, as the web's `engine/stream.ts` writes them: each one loads its
//! model if it must, waits out the time the model takes to read the prompt, then comes word by word
//! at the model's pace until it ends, is stopped, or fails. The conversation or the comparison it
//! belongs to keeps the answer once it ends.

use serde::Serialize;
use sokkel_gpui::numbers::to_fixed;

use super::generate::{Ask, pieces, plan, tokens};
use super::runner::Waits;
use super::{Engine, Task};
use crate::data::model::{Level, LogSource, Usage};
use crate::js::{fixed, number_to_string};

/// How often an answer is written on.
const BEAT: i64 = 45;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Its model is on the way into memory.
    Loading,
    /// The model reads the prompt.
    Waiting,
    Streaming,
    Done,
    Stopped,
    Failed,
}

/// An answer being written.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Live {
    pub model: String,
    pub phase: Phase,
    pub reasoning: String,
    pub text: String,
    pub input: f64,
    pub output: f64,
    /// When it was asked, when its first token came and when it ended.
    pub asked: i64,
    pub first: Option<i64>,
    pub ended: Option<i64>,
    pub rate: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

impl Live {
    pub(super) fn new(model: &str, asked: i64) -> Self {
        Self {
            model: model.to_owned(),
            phase: Phase::Loading,
            reasoning: String::new(),
            text: String::new(),
            input: 0.0,
            output: 0.0,
            asked,
            first: None,
            ended: None,
            rate: 0.0,
            note: None,
            problem: None,
        }
    }
}

/// The usage an answer ended with, or has so far at `now`.
pub fn usage_of(answer: &Live, now: i64) -> Usage {
    let until = answer.ended.unwrap_or(now);
    let writing = answer.first.map_or(0, |first| until - first);
    let rate = if writing > 0 {
        (answer.output / writing as f64) * 1000.0
    } else {
        answer.rate
    };
    Usage {
        input: answer.input,
        output: answer.output,
        first_token: answer.first.map_or(0, |first| first - answer.asked) as f64,
        rate: fixed(rate, 1),
        latency: (until - answer.asked) as f64,
        note: answer.note.clone(),
    }
}

/// What keeps an answer once it ends.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Keeper {
    /// A version of a message in a conversation.
    Message {
        conversation: String,
        message: String,
        at: usize,
    },
    /// A column of a comparison.
    Column { comparison: String, index: usize },
}

/// An answer's pen: what it is to write and how far it has come.
pub(super) struct Writer {
    key: String,
    keeper: Keeper,
    ask: Ask,
    stopping: bool,
    /// Its model answers, so the runner holds on to it.
    begun: bool,
    pieces: Vec<String>,
    /// How many of the pieces are the thinking before the answer.
    thinking: usize,
    at: usize,
    wait_until: i64,
}

impl Engine {
    /// Every answer being written, by the key its owner gave it.
    pub fn live(&self) -> &[(String, Live)] {
        &self.live
    }

    /// The answer under `key`, if one is being written.
    pub fn live_of(&self, key: &str) -> Option<&Live> {
        self.live.iter().find(|(one, _)| one == key).map(|(_, live)| live)
    }

    /// Whether any answer is being written for a key that starts with `prefix`.
    pub fn writing(&self, prefix: &str) -> bool {
        self.live.iter().any(|(key, _)| key.starts_with(prefix))
    }

    fn live_mut(&mut self, key: &str) -> Option<&mut Live> {
        self.live.iter_mut().find(|(one, _)| one == key).map(|(_, live)| live)
    }

    /// Writes the answer to `ask` under `key`, and hands it to `keeper` once it ends, stopped or
    /// failed.
    pub(super) fn answer(&mut self, key: String, ask: Ask, keeper: Keeper) {
        let model = ask.model.clone();
        self.live.retain(|(one, _)| *one != key);
        self.writers.retain(|one| one.key != key);
        self.live.push((key.clone(), Live::new(&model.id, self.now)));
        self.writers.push(Writer {
            key: key.clone(),
            keeper,
            ask,
            stopping: false,
            begun: false,
            pieces: Vec::new(),
            thinking: 0,
            at: 0,
            wait_until: 0,
        });
        match self.ensure_loaded(&model, Waits::Answer(key.clone())) {
            Ok(true) => self.answer_loaded(&key, Ok(())),
            Ok(false) => {}
            Err(problem) => self.answer_loaded(&key, Err(problem)),
        }
    }

    /// The model of the answer under `key` is in memory, or could not be loaded.
    pub(super) fn answer_loaded(&mut self, key: &str, outcome: Result<(), String>) {
        let now = self.now;
        // stopped while its model loaded, it has ended already
        let Some(writer) = self.writers.iter_mut().find(|one| one.key == key) else {
            return;
        };
        if let Err(problem) = outcome {
            return self.end(key, |live| {
                live.phase = Phase::Failed;
                live.problem = Some(problem);
            });
        }
        if writer.stopping {
            return self.end(key, |live| live.phase = Phase::Stopped);
        }
        let planned = plan(&writer.ask);
        writer.pieces = pieces(&planned.reasoning);
        writer.thinking = writer.pieces.len();
        writer.pieces.extend(pieces(&planned.text));
        writer.wait_until = now + planned.prefill as i64;
        writer.begun = true;
        let model = writer.ask.model.id.clone();
        if let Some(live) = self.live_mut(key) {
            live.phase = Phase::Waiting;
            live.input = planned.input;
            live.rate = planned.rate;
            live.note = planned.note;
        }
        self.mark_busy(&model, true);
        self.after(BEAT, Task::Write(key.to_owned()));
    }

    /// One beat of an answer.
    pub(super) fn write_on(&mut self, key: &str) {
        let now = self.now;
        let Some(writer) = self.writers.iter_mut().find(|one| one.key == key) else {
            return;
        };
        if writer.stopping {
            return self.end(key, |live| {
                live.phase = Phase::Stopped;
                live.note = None;
            });
        }
        if now >= writer.wait_until {
            let Some((_, live)) = self.live.iter_mut().find(|(one, _)| one == key) else {
                return;
            };
            live.phase = Phase::Streaming;
            let first = *live.first.get_or_insert(now);
            let due = live.rate * (now - first) as f64 / 1000.0;
            while live.output < due
                && let Some(piece) = writer.pieces.get(writer.at)
            {
                let written = if writer.at < writer.thinking {
                    &mut live.reasoning
                } else {
                    &mut live.text
                };
                written.push_str(piece);
                live.output += tokens(piece);
                writer.at += 1;
            }
            if writer.at == writer.pieces.len() {
                let output = live.output;
                let said = format!(
                    "{} answered {} tokens at {} tok/s",
                    writer.ask.model.name,
                    number_to_string(output),
                    to_fixed(output / (now - first).max(1) as f64 * 1000.0, 1)
                );
                self.log(Level::Info, LogSource::Chat, said);
                return self.end(key, |live| live.phase = Phase::Done);
            }
        }
        self.after(BEAT, Task::Write(key.to_owned()));
    }

    /// Ends the answer under `key` and has its owner keep it.
    fn end(&mut self, key: &str, change: impl FnOnce(&mut Live)) {
        let now = self.now;
        let live = self.live.iter().position(|(one, _)| one == key);
        let writer = self.writers.iter().position(|one| one.key == key);
        let (Some(live), Some(writer)) = (live, writer) else {
            return;
        };
        let (_, mut live) = self.live.remove(live);
        let writer = self.writers.remove(writer);
        change(&mut live);
        live.ended = Some(now);
        if writer.begun {
            self.mark_busy(&writer.ask.model.id, false);
            self.answered_with(&writer.ask.model.id);
        }
        self.keep(&writer.keeper, &live);
    }

    /// Stops the answer under `key`, keeping what it has written. Stopped while its model loads it
    /// ends at once; the load carries on, as a runner's does.
    pub fn stop_answer(&mut self, key: &str) {
        let loading = self.live_of(key).is_some_and(|live| live.phase == Phase::Loading);
        if loading {
            return self.end(key, |live| live.phase = Phase::Stopped);
        }
        if let Some(writer) = self.writers.iter_mut().find(|one| one.key == key) {
            writer.stopping = true;
        }
    }

    /// The runner stops: every answer stops with it.
    pub(super) fn stop_every_answer(&mut self) {
        for writer in &mut self.writers {
            writer.stopping = true;
        }
        for (_, live) in &mut self.live {
            if matches!(live.phase, Phase::Loading | Phase::Waiting) {
                live.problem = Some("The runner stopped before the answer began.".to_owned());
            }
        }
    }
}
