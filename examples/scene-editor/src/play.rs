//! Playing the scene, after the web's `play.ts`: each object's script started from where the object
//! stands, then its `update` called on every frame. The scene as edited is left as it was; Stop puts
//! the view back.
//!
//! Each call takes the wall clock it happens at, as the console writes it, and gives back the lines
//! it tells the console. All the scripts of one frame share one bound on their work.

use std::collections::HashMap;
use std::rc::Rc;

use sokkel_gpui::numbers::to_fixed;
use sokkel_gpui::{LogLevel, LogLine};

use crate::console::line;
use crate::lua::{LuaError, Pose, Program, Run, Work, Xyz, parse};
use crate::model::{Script, Thing, round_vector};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState {
    Stopped,
    Playing,
    Paused,
}

impl PlayState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Playing => "playing",
            Self::Paused => "paused",
        }
    }
}

/// How long one step moves the scene on while it is paused, in seconds.
pub const STEP: f64 = 1.0 / 30.0;

#[derive(Debug)]
struct Running {
    id: String,
    script: String,
    /// The words its prints are said under: the script and the object.
    source: String,
    run: Run,
}

fn pose_of(thing: &Thing) -> Pose {
    Pose {
        position: Xyz::of(thing.position),
        rotation: Xyz::of(thing.rotation),
        scale: Xyz::of(thing.scale),
    }
}

fn said(error: &LuaError) -> String {
    format!("line {}: {}", error.line, error.message)
}

/// The scene at play, after the web's `usePlayer`.
#[derive(Debug)]
pub struct Player {
    pub state: PlayState,
    /// The objects as play has moved them, or none while stopped.
    pub posed: Option<Vec<Thing>>,
    /// Seconds of scene time since play began.
    pub time: f64,
    running: Vec<Running>,
    base: Vec<Thing>,
    clock: f64,
    /// What the scripts printed since the console was last told.
    printed: Vec<LogLine>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            state: PlayState::Stopped,
            posed: None,
            time: 0.0,
            running: Vec::new(),
            base: Vec::new(),
            clock: 0.0,
            printed: Vec::new(),
        }
    }
}

impl Player {
    /// Whether the scene is playing or paused.
    pub fn playing(&self) -> bool {
        self.state != PlayState::Stopped
    }

    fn heard(&mut self, which: usize, stamp: &str) {
        let one = &mut self.running[which];
        for text in one.run.printed.drain(..) {
            self.printed.push(line(LogLevel::Info, &one.source, text, stamp));
        }
    }

    fn show(&mut self) {
        let poses: HashMap<&str, Pose> = self.running.iter().map(|one| (one.id.as_str(), one.run.pose)).collect();
        self.posed = Some(
            self.base
                .iter()
                .map(|thing| match poses.get(thing.id.as_str()) {
                    None => thing.clone(),
                    Some(pose) => Thing {
                        position: round_vector(pose.position.array()),
                        rotation: round_vector(pose.rotation.array()),
                        scale: round_vector(pose.scale.array()),
                        ..thing.clone()
                    },
                })
                .collect(),
        );
        self.time = self.clock;
    }

    fn advance(&mut self, dt: f64, stamp: &str) -> Vec<LogLine> {
        self.clock += dt;
        let mut work = Work::default();
        let mut failed = Vec::new();
        let mut at = 0;
        while at < self.running.len() {
            self.running[at].run.time = self.clock;
            let result = self.running[at].run.update(dt, &mut work);
            self.heard(at, stamp);
            match result {
                Ok(()) => at += 1,
                Err(error) => {
                    let one = self.running.remove(at);
                    let name = name_of(&self.base, &one.id);
                    failed.push(line(
                        LogLevel::Error,
                        &one.script,
                        format!("{}; stopped on {name}", said(&error)),
                        stamp,
                    ));
                }
            }
        }
        let mut lines = std::mem::take(&mut self.printed);
        lines.extend(failed);
        self.show();
        lines
    }

    fn start(&mut self, things: &[Thing], scripts: &[Script], stamp: &str) -> Vec<LogLine> {
        self.base = things.to_vec();
        self.clock = 0.0;
        let mut lines = vec![line(
            LogLevel::Info,
            "scene",
            format!("Playing with {} objects", things.len()),
            stamp,
        )];
        let mut work = Work::default();
        let mut programs: HashMap<&str, Option<Rc<Program>>> = HashMap::new();
        self.running.clear();
        self.printed.clear();
        for thing in things {
            let Some(id) = &thing.script else {
                continue;
            };
            let Some(script) = scripts.iter().find(|script| &script.id == id) else {
                lines.push(line(
                    LogLevel::Warning,
                    &thing.name,
                    format!("Its script {id} is not in the project"),
                    stamp,
                ));
                continue;
            };
            let program = programs
                .entry(script.id.as_str())
                .or_insert_with(|| match parse(&script.source) {
                    Ok(program) => Some(program),
                    Err(error) => {
                        lines.push(line(LogLevel::Error, &script.name, said(&error), stamp));
                        None
                    }
                });
            let Some(program) = program.clone() else {
                continue;
            };
            self.running.push(Running {
                id: thing.id.clone(),
                script: script.name.clone(),
                source: format!("{} ({})", script.name, thing.name),
                run: Run::new(program, pose_of(thing)),
            });
            let at = self.running.len() - 1;
            let result = self.running[at].run.start(&mut work);
            self.heard(at, stamp);
            if let Err(error) = result {
                self.running.pop();
                lines.push(line(
                    LogLevel::Error,
                    &script.name,
                    format!("{}; not started on {}", said(&error), thing.name),
                    stamp,
                ));
            }
        }
        lines.append(&mut self.printed);
        self.show();
        lines
    }

    pub fn play(&mut self, things: &[Thing], scripts: &[Script], stamp: &str) -> Vec<LogLine> {
        let lines = if self.state == PlayState::Stopped {
            self.start(things, scripts, stamp)
        } else {
            Vec::new()
        };
        self.state = PlayState::Playing;
        lines
    }

    pub fn pause(&mut self) {
        if self.state == PlayState::Playing {
            self.state = PlayState::Paused;
        }
    }

    pub fn stop(&mut self, stamp: &str) -> Vec<LogLine> {
        if self.state == PlayState::Stopped {
            return Vec::new();
        }
        self.state = PlayState::Stopped;
        self.running.clear();
        self.posed = None;
        self.time = 0.0;
        vec![line(
            LogLevel::Info,
            "scene",
            format!(
                "Stopped after {} s; the scene is back as edited",
                to_fixed(self.clock, 1)
            ),
            stamp,
        )]
    }

    pub fn step(&mut self, things: &[Thing], scripts: &[Script], time_scale: f64, stamp: &str) -> Vec<LogLine> {
        if self.state == PlayState::Playing {
            return Vec::new();
        }
        let mut lines = if self.state == PlayState::Stopped {
            self.start(things, scripts, stamp)
        } else {
            Vec::new()
        };
        self.state = PlayState::Paused;
        lines.extend(self.advance(STEP * time_scale, stamp));
        lines
    }

    /// What the canvas calls on each frame while playing, with the seconds since the one before.
    pub fn frame(&mut self, seconds: f64, time_scale: f64, stamp: &str) -> Vec<LogLine> {
        self.advance(seconds.min(0.1) * time_scale, stamp)
    }
}

fn name_of(things: &[Thing], id: &str) -> String {
    things
        .iter()
        .find(|thing| thing.id == id)
        .map_or_else(|| id.to_owned(), |thing| thing.name.clone())
}
