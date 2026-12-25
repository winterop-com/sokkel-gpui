//! What is done with the watch's tasks, and the cards they are drawn as.

use gpui::{Context, SharedString};
use sokkel_gpui::{Fact, TaskAction, TaskCard, TaskEnd, TaskState, TrackGlyph, icons};
use sokkel_gpui_tracking::Track;

use crate::app::{Hand, Harbor, name_of};
use crate::data::{Deed, End, Task};
use crate::dialogs::Asked;

/// What a move of a task to a state says in the log.
fn said(state: TaskState) -> &'static str {
    match state {
        TaskState::Pending => "Reopened",
        TaskState::Executing => "Started",
        TaskState::Paused => "Paused",
        TaskState::Done => "Completed",
        TaskState::Failed => "Cancelled",
    }
}

impl Harbor {
    pub fn open_tasks(&self) -> impl Iterator<Item = &Task> {
        self.tasks.rows().iter().filter(|task| task.is_open())
    }

    /// Moves a task to a state, now, and logs it.
    pub fn move_task(&mut self, id: &str, state: TaskState, cx: &mut Context<Self>) {
        let now = self.now();
        let answer = self.tasks.update(id, |task| {
            task.state = state;
            if state == TaskState::Executing {
                task.started_at.get_or_insert(now);
            }
            task.ended_at = (!task.is_open()).then_some(now);
        });
        if let Some(task) = self.frame.follow(answer, cx) {
            self.log_task(&task, said(state), cx);
        }
    }

    /// Logs what was done to a task, against its target.
    pub fn log_task(&mut self, task: &Task, done: &str, cx: &mut Context<Self>) {
        let kind = task.kind.label().to_lowercase();
        let words = format!("{done} {kind} {}, by {}", task.code, task.from.name);
        let to = task.to.clone();
        self.log(Some((to.track, to.kind)), to.name, Deed::Task(words.into()), cx);
    }
}

/// What can be done with a task as its state allows.
fn actions(task: &Task, hand: &Hand) -> Vec<TaskAction> {
    let to = |label: &'static str, state: TaskState| {
        let id = task.id.clone();
        TaskAction::new(label, hand.act(move |app, _, cx| app.move_task(&id, state, cx)))
    };
    let start = |label| to(label, TaskState::Executing).icon(icons::PLAY).primary();
    let complete = || to("Complete", TaskState::Done).icon(icons::CHECK);
    let edited = task.clone();
    let edit = hand.act(move |app, window, cx| app.asked = Some(Asked::task(Some(&edited), None, window, cx)));
    let edit = TaskAction::new("Edit", edit).icon(icons::PENCIL);
    let cancel = to("Cancel", TaskState::Failed)
        .icon(icons::X)
        .destructive()
        .confirm(format!("Cancel {} {}?", task.kind.label(), task.code))
        .confirm_detail("The task stops and is marked failed.")
        .confirm_label("Cancel task");
    match task.state {
        TaskState::Pending => vec![start("Start"), edit, cancel],
        TaskState::Executing => {
            let pause = to("Pause", TaskState::Paused).icon(icons::PAUSE);
            vec![complete().primary(), pause, edit, cancel]
        }
        TaskState::Paused => vec![start("Resume"), complete(), edit, cancel],
        TaskState::Done | TaskState::Failed => vec![to("Reopen", TaskState::Pending).icon(icons::PLAY)],
    }
}

/// One end of a task, in the affiliation the picture gives it now.
fn end(end: &End, tracks: &[Track]) -> TaskEnd {
    let track = tracks.iter().find(|track| track.id == end.track);
    let glyph = TrackGlyph::new(end.kind)
        .affiliation(track.map(|track| track.affiliation))
        .heading(track.and_then(|track| track.heading).map(|heading| heading as f32));
    let name = track
        .and_then(|track| track.label.clone())
        .unwrap_or_else(|| end.name.clone());
    TaskEnd::new(name).glyph(glyph)
}

/// A task as a card, with what can be done with it and a way to its target on the map. One about
/// `picked` is drawn as chosen.
pub fn card(app: &Harbor, task: &Task, tracks: &[Track], picked: Option<&SharedString>, hand: &Hand) -> TaskCard {
    let target = task.to.track.clone();
    let gone = !tracks.iter().any(|track| track.id == target);
    let show = TaskAction::new("Show on map", hand.act(move |app, _, _| app.show_track(target.clone())))
        .icon(icons::CROSSHAIR)
        .reason(gone.then(|| format!("{} is not in the picture now.", task.to.name).into()));
    let note = (!task.note.is_empty()).then(|| Fact::new("Note", task.note.clone()));
    let facts = [
        Some(Fact::new("Priority", task.priority.label())),
        Some(Fact::new("Set by", task.by.clone())),
        note,
    ];
    let card = TaskCard::new(SharedString::from(task.id.clone()), task.kind.label(), task.state)
        .code(task.code.clone())
        .started_at(task.started_at)
        .ended_at(task.ended_at)
        .now(app.now())
        .from(end(&task.from, tracks))
        .to(end(&task.to, tracks))
        .selected(picked.is_some_and(|picked| task.is_about(picked)))
        .facts(facts.into_iter().flatten());
    let every = actions(task, hand).into_iter().chain([show]);
    every.fold(card, TaskCard::action)
}

/// What a track is called where a task names it.
pub fn end_of(track: &Track) -> End {
    End {
        track: track.id.clone(),
        name: name_of(track),
        kind: track.kind,
    }
}
