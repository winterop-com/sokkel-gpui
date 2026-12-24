//! Makes a job: its name and code, its project and owner, its steps from a starter, and when it
//! runs.

use gpui::{App, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ControlField, Dialog, DialogConfirm, Fielded, InputEvent, InputState, Segment, Segmented, SelectField,
    SelectOption, TextField, TextareaState, TimeField, Toast, ToastKind, Typed, col,
};
use tidevann_shared::Demo as _;

use crate::backend::{NewJob, STARTERS, Starter};
use crate::console::{Console, Hand};
use crate::model::{Cadence, PEOPLE, PROJECTS, Person, Project, Schedule, counted, day_of};
use crate::schedule::CADENCES;

pub const MANUAL: &str = "manual";

/// The cadences a schedule picks among, and none.
pub fn cadences() -> impl Iterator<Item = (&'static str, &'static str)> {
    let each = CADENCES.iter().map(|one| (one.value.value(), one.label));
    [(MANUAL, "Manual only")].into_iter().chain(each)
}

pub fn cadence_of(value: &str) -> Option<Cadence> {
    CADENCES.iter().map(|one| one.value).find(|one| one.value() == value)
}

/// The dialog's fields as they are filled in.
pub struct NewJobForm {
    name: Entity<InputState>,
    code: Entity<InputState>,
    description: Entity<TextareaState>,
    /// The code follows the name until it is typed itself.
    coded: bool,
    project: Project,
    owner: Person,
    starter: Starter,
    cadence: Option<Cadence>,
    at: Option<SharedString>,
    tried: bool,
}

/// A job's code from its name: `Weekly cleanup` is `weekly-cleanup`.
fn code_of(name: &str) -> String {
    let words = name.to_lowercase();
    let words = words.split(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit());
    words.filter(|word| !word.is_empty()).collect::<Vec<_>>().join("-")
}

impl NewJobForm {
    pub fn new(owner: Person, window: &mut Window, cx: &mut Context<Console>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let code = cx.new(|cx| InputState::new(window, cx));
        name.update(cx, |name, cx| name.focus(window, cx));
        cx.subscribe_in(&name, window, |console, name, event, window, cx| {
            let Some(form) = &console.new_job else { return };
            if matches!(event, InputEvent::Change) && !form.coded {
                let code = code_of(&name.read(cx).value());
                form.code
                    .clone()
                    .update(cx, |input, cx| input.set_value(code, window, cx));
            }
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&code, window, |console, code, event, _, cx| {
            let typed = code.read(cx).value();
            if let Some(form) = &mut console.new_job
                && matches!(event, InputEvent::Change)
            {
                form.coded = typed != code_of(&form.name.read(cx).value());
                cx.notify();
            }
        })
        .detach();
        Self {
            name,
            code,
            description: cx.new(|cx| TextareaState::new(window, cx)),
            coded: false,
            project: Project::Harbor,
            owner,
            starter: Starter::Pipeline,
            cadence: Some(Cadence::Daily),
            at: Some("03:00".into()),
            tried: false,
        }
    }

    fn name_error(&self, cx: &App) -> Option<&'static str> {
        self.name
            .read(cx)
            .value()
            .trim()
            .is_empty()
            .then_some("A job needs a name.")
    }

    fn code_error(&self, console: &Console, cx: &App) -> Option<&'static str> {
        let code = self.code.read(cx).value();
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if code.is_empty() {
            Some("A job needs a code.")
        } else if !code.starts_with(|c: char| c.is_ascii_lowercase()) || !code.chars().all(plain) {
            Some("A code is lowercase letters, figures and dashes.")
        } else if console.backend.job(&code).is_some() {
            Some("A job has this code already.")
        } else {
            None
        }
    }

    fn at_error(&self) -> Option<&'static str> {
        (self.cadence.is_some() && self.at.is_none()).then_some("A schedule needs a time.")
    }
}

fn make(console: &mut Console, window: &mut Window, cx: &mut Context<Console>) {
    let Some(form) = &console.new_job else { return };
    let wrong = [form.name_error(cx), form.code_error(console, cx), form.at_error()];
    if wrong.iter().any(Option::is_some) {
        if let Some(form) = &mut console.new_job {
            form.tried = true;
        }
        return;
    }
    let at = form.at.clone().unwrap_or("00:00".into());
    let fields = NewJob {
        id: form.code.read(cx).value().to_string(),
        name: form.name.read(cx).value().trim().to_owned(),
        description: form.description.read(cx).value().trim().to_owned(),
        project: form.project,
        owner: form.owner,
        starter: form.starter,
        schedule: form
            .cadence
            .map(|cadence| Schedule::new(cadence, &at, &day_of(console.now()))),
    };
    match console.backend.create_job(fields) {
        Ok(job) => {
            let steps = counted(job.steps.len() as i64, "step");
            Toast::new(format!("{} made", job.name))
                .kind(ToastKind::Success)
                .description(format!("{}, {steps}", job.id))
                .show(window, cx);
            console.new_job = None;
            console.go(&format!("jobs/{}", job.id));
        }
        Err(why) => {
            Toast::new("Could not make the job")
                .kind(ToastKind::Error)
                .description(why)
                .show(window, cx);
        }
    }
}

pub fn draw(console: &Console, form: &NewJobForm, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let tried = |error: Option<&'static str>| error.filter(|_| form.tried);
    let edit = |put: fn(&mut NewJobForm, &str)| {
        hand.hear(move |console, value: &SharedString, _, _| {
            if let Some(form) = &mut console.new_job {
                put(form, value);
            }
        })
    };
    let words = |word: &'static str| SelectOption::new(word, word);
    let project = Segmented::new(
        "project",
        "Project",
        PROJECTS.map(|project| Segment::new(project.word(), project.word())),
    )
    .value(SharedString::from(form.project.word()))
    .fill()
    .on_change(edit(|form, value| {
        let picked = PROJECTS.into_iter().find(|project| project.word() == value);
        form.project = picked.unwrap_or(form.project);
    }));
    let owner = SelectField::new("owner", "Owner", PEOPLE.map(|person| words(person.word())))
        .value(SharedString::from(form.owner.word()))
        .on_change(edit(|form, value| {
            form.owner = Person::from_word(value).unwrap_or(form.owner);
        }));
    let starters = STARTERS.iter().enumerate();
    let chosen = starters.clone().find(|(_, one)| one.value == form.starter);
    let starter = SelectField::new(
        "starter",
        "Steps",
        starters.map(|(at, one)| SelectOption::new(at.to_string(), one.label)),
    )
    .value(chosen.map(|(at, _)| SharedString::from(at.to_string())))
    .on_change(edit(|form, value| {
        let picked = value.parse().ok().and_then(|at: usize| STARTERS.get(at));
        form.starter = picked.map_or(form.starter, |one| one.value);
    }));
    let cadence = SelectField::new(
        "cadence",
        "Runs",
        cadences().map(|(value, label)| SelectOption::new(value, label)),
    )
    .value(SharedString::from(form.cadence.map_or(MANUAL, Cadence::value)))
    .on_change(edit(|form, value| form.cadence = cadence_of(value)));
    let at = form.cadence.is_some().then(|| {
        TimeField::new("at", "At")
            .zone("UTC")
            .step(15)
            .required(true)
            .error(tried(form.at_error()))
            .value(form.at.clone())
            .on_change(hand.hear(|console, at: &Option<SharedString>, _, _| {
                if let Some(form) = &mut console.new_job {
                    form.at = at.clone();
                }
            }))
    });
    Dialog::new("new-job", "New job")
        .description("Its steps start from a starter; its schedule and settings change on its page.")
        .confirm(DialogConfirm::new("Make job", hand.press(make)))
        .on_close(hand.hear(|console, _, _, _| console.new_job = None))
        .child(
            col()
                .gap(px(16.0))
                .child(TextField::new(&form.name, "Name").error(tried(form.name_error(cx))))
                .child(
                    TextField::new(&form.code, "Code")
                        .hint("in links and the API")
                        .mono()
                        .error(tried(form.code_error(console, cx))),
                )
                .child(TextField::area(&form.description, "Description").rows(2))
                .child(ControlField::new("project-field", "Project", project))
                .child(owner)
                .child(starter)
                .child(cadence)
                .children(at),
        )
}
