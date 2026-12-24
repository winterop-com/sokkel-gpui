//! What can be done to runs and jobs from anywhere in the console: every page, row menu and command
//! asks first and says what happened the same way.

use gpui::{AnyElement, App, Window, prelude::*};
use sokkel_gpui::{ConfirmDialog, DialogConfirm, Toast, ToastKind};

use crate::console::{Console, Hand};
use crate::model::{By, OpenRuns, Run, Status};

impl Console {
    /// Opens a run beside the page or on its own, as the person prefers.
    pub fn open(&mut self, id: &str) {
        if self.prefs().open_runs == OpenRuns::Page {
            self.held = None;
            self.go(&format!("runs/{id}"));
        } else {
            self.held = Some(id.to_owned());
            self.panel_shown = true;
        }
    }

    /// The run shown beside the page, if any.
    pub fn opened(&self) -> Option<&String> {
        self.held.as_ref().filter(|_| self.panel_shown)
    }

    pub fn run_now(&mut self, job: &str, window: &mut Window, cx: &mut App) {
        let Some(job) = self.backend.job(job).cloned() else {
            return;
        };
        let run = self.backend.start_run(&job, self.me(), None, self.now());
        self.stand();
        Toast::new(format!("{} queued", job.name))
            .kind(ToastKind::Info)
            .description(format!("{}, started by you", run.id))
            .show(window, cx);
        self.open(&run.id);
    }

    pub fn retry(&mut self, id: &str, window: &mut Window, cx: &mut App) {
        let Some(run) = self.backend.run(id).cloned() else {
            return;
        };
        let Some(job) = self.backend.job(&run.job).cloned() else {
            Toast::new("The job is gone")
                .kind(ToastKind::Error)
                .description(format!("{} was deleted.", run.job))
                .show(window, cx);
            return;
        };
        let next = self.backend.retry_run(&run, &job, self.me(), self.now());
        self.stand();
        Toast::new(format!("{} queued again", job.name))
            .kind(ToastKind::Info)
            .description(format!("{} retries {}", next.id, run.id))
            .show(window, cx);
        self.open(&next.id);
    }

    /// Cancels the runs going among `ids`, asking first when the person wants that.
    pub fn cancel(&mut self, ids: &[String], window: &mut Window, cx: &mut App) {
        let going = |id: &&String| self.run(id).is_some_and(|run| run.live());
        let some: Vec<String> = ids.iter().filter(going).cloned().collect();
        if some.is_empty() {
            return;
        }
        if self.prefs().confirm_cancel {
            self.cancelling = some;
        } else {
            self.cancel_now(&some, window, cx);
        }
    }

    fn cancel_now(&mut self, ids: &[String], window: &mut Window, cx: &mut App) {
        let (me, now) = (self.me(), self.now());
        for id in ids {
            self.backend.cancel_run(id, me, now);
        }
        self.stand();
        let title = match ids.len() {
            1 => "Run cancelled".to_owned(),
            count => format!("{count} runs cancelled"),
        };
        Toast::new(title).description(ids.join(", ")).show(window, cx);
    }

    pub fn toggle_pause(&mut self, job: &str, window: &mut Window, cx: &mut App) {
        let Some(job) = self.backend.save_job(job, |job| job.paused = !job.paused) else {
            return;
        };
        let (what, detail) = if job.paused {
            ("paused", "Its schedule starts no runs until it is resumed.")
        } else {
            ("resumed", "Its schedule runs again.")
        };
        Toast::new(format!("{} {what}", job.name))
            .description(detail)
            .show(window, cx);
    }

    fn delete_job(&mut self, id: &str, window: &mut Window, cx: &mut App) {
        let name = self.backend.job(id).map_or(id.to_owned(), |job| job.name.clone());
        self.backend.delete_job(id, self.me(), self.now());
        self.stand();
        Toast::new(format!("{name} deleted"))
            .description(format!("{id} and its schedule are gone."))
            .show(window, cx);
        self.go("jobs");
    }

    pub fn sign_out(&mut self) {
        self.settings = None;
        self.set_prefs(|prefs| prefs.user = None);
    }

    /// Says a run settled, where the person wants to hear of it.
    pub(crate) fn tell(&self, run: &Run, window: &mut Window, cx: &mut App) {
        let prefs = self.prefs();
        let name = self.backend.job(&run.job).map_or(&run.job, |job| &job.name);
        let mine = run.by == By::Person(self.me()) && prefs.notify_mine;
        if run.state == Status::Failed && (prefs.notify_failures || mine) {
            let error = run.error.as_deref().unwrap_or("a step failed");
            Toast::new(format!("{name} failed"))
                .kind(ToastKind::Error)
                .description(format!("{}: {error}", run.id))
                .show(window, cx);
        } else if run.state == Status::Succeeded && mine {
            Toast::new(format!("{name} succeeded"))
                .kind(ToastKind::Success)
                .description(format!("{}, started by you", run.id))
                .show(window, cx);
        }
    }

    /// The question that stands over the page, if any.
    pub(crate) fn questions(&self, hand: &Hand) -> Option<AnyElement> {
        if let Some(first) = self.cancelling.first() {
            let (question, label) = match self.cancelling.len() {
                1 => (format!("Cancel {first}?"), "Cancel run"),
                count => (format!("Cancel {count} runs?"), "Cancel runs"),
            };
            let cancel = hand.press(|console, window, cx| {
                let ids = std::mem::take(&mut console.cancelling);
                console.cancel_now(&ids, window, cx);
            });
            let dialog = ConfirmDialog::new("cancel-runs", question, DialogConfirm::new(label, cancel).destructive())
                .detail("The step running now stops, and the steps after it are skipped.")
                .cancel_label("Keep running")
                .on_close(hand.hear(|console, _, _, _| console.cancelling.clear()));
            return Some(dialog.into_any_element());
        }
        if let Some(id) = &self.deleting {
            let delete = hand.press(|console, window, cx| {
                if let Some(id) = console.deleting.take() {
                    console.delete_job(&id, window, cx);
                }
            });
            let confirm = DialogConfirm::new("Delete job", delete).destructive();
            let dialog = ConfirmDialog::new("delete-job", format!("Delete {id}?"), confirm)
                .detail("Its runs going now are cancelled and its schedule stops. Its past runs stay in the history.")
                .on_close(hand.hear(|console, _, _, _| console.deleting = None));
            return Some(dialog.into_any_element());
        }
        self.resetting.then(|| {
            let reset = hand.press(|console, window, cx| console.reset(window, cx));
            let confirm = DialogConfirm::new("Reset", reset).destructive();
            ConfirmDialog::new("reset-demo", "Reset the demo data?", confirm)
                .detail("Everything changed since the demo started is put back, and the page loads again.")
                .on_close(hand.hear(|console, _, _, _| console.resetting = false))
                .into_any_element()
        })
    }
}
