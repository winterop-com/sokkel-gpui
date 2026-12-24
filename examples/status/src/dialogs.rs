//! What the board asks before it changes something: a new incident, the pager handed over, a
//! deploy, and a maintenance window. Each says why it cannot be confirmed yet.

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::dates::at_clock;
use sokkel_gpui::{
    Columns, ControlField, DateTimeField, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded, InputEvent,
    InputState, Issue, Segment, Segmented, SelectField, SelectOption, SwitchField, TextField, TextareaState, Typed,
    col, now, today, zone,
};
use tidevann_shared::Demo as _;

use crate::board::{Board, Hand, ME};
use crate::data::{
    Deploy, DeployState, Handover, Incident, Maintenance, PEOPLE, SEVERITIES, SITES, Service, Severity, State, Update,
    is_version, next_code, next_version,
};
use crate::live::Health;
use crate::pages::public::service_boxes;
use crate::parts::people;

const EVERYWHERE: &str = "everywhere";

/// The dialog that stands open, as it is filled in.
pub enum Asked {
    Incident(NewIncident),
    HandOver(HandOver),
    Deploy(NewDeploy),
    Maintenance(NewWindow),
}

fn input(words: &str, focused: bool, window: &mut Window, cx: &mut Context<Board>) -> Entity<InputState> {
    let input = cx.new(|cx| InputState::new(window, cx));
    input.update(cx, |input, cx| {
        input.set_value(words.to_owned(), window, cx);
        if focused {
            input.focus(window, cx);
        }
    });
    cx.subscribe(&input, |_, _, event, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
    .detach();
    input
}

fn area(words: &str, window: &mut Window, cx: &mut Context<Board>) -> Entity<TextareaState> {
    let area = cx.new(|cx| TextareaState::new(window, cx));
    area.update(cx, |area, cx| area.set_value(words.to_owned(), window, cx));
    cx.observe(&area, |_, _, cx| cx.notify()).detach();
    area
}

fn typed(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().to_owned()
}

fn written(area: &Entity<TextareaState>, cx: &App) -> String {
    area.read(cx).value().trim().to_owned()
}

/// Opens an incident by hand: what is wrong, how bad, what it touches, who takes it and what the
/// status page says first.
pub struct NewIncident {
    title: Entity<InputState>,
    severity: Severity,
    services: Vec<&'static str>,
    place: SharedString,
    assignee: SharedString,
    message: Entity<TextareaState>,
    public: bool,
}

impl NewIncident {
    pub fn new(on_call: &str, service: Option<&'static str>, window: &mut Window, cx: &mut Context<Board>) -> Self {
        Self {
            title: input("", true, window, cx),
            severity: Severity::Minor,
            services: service.into_iter().collect(),
            place: EVERYWHERE.into(),
            assignee: on_call.to_owned().into(),
            message: area("We are looking into it.", window, cx),
            public: true,
        }
    }

    fn why(&self, cx: &App) -> Option<SharedString> {
        if typed(&self.title, cx).is_empty() {
            Some("Say what is wrong first.".into())
        } else if self.services.is_empty() && self.place == EVERYWHERE {
            Some("Tick a service or pick a site it touches.".into())
        } else if written(&self.message, cx).is_empty() {
            Some("Write the first update.".into())
        } else {
            None
        }
    }

    fn submit(board: &mut Board, window: &mut Window, cx: &mut Context<Board>) {
        let Some(Asked::Incident(form)) = board.asked.take() else {
            return;
        };
        let at = now(cx);
        let update = Update {
            at,
            state: State::Investigating,
            message: written(&form.message, cx),
            by: ME.into(),
        };
        let (title, code) = (typed(&form.title, cx), next_code(board.incidents.rows()));
        let answer = board.incidents.create(|id| Incident {
            id,
            code,
            title,
            severity: form.severity,
            state: State::Investigating,
            services: form.services.iter().map(|id| (*id).to_owned()).collect(),
            sites: Some(form.place.to_string())
                .filter(|place| place != EVERYWHERE)
                .into_iter()
                .collect(),
            assignee: form.assignee.to_string(),
            opened: at,
            resolved: None,
            updates: vec![update],
            public: form.public,
            cause: None,
        });
        if let Some(made) = board.saved(answer, window, cx) {
            board.go(&format!("incidents/{}", made.id));
        }
    }

    fn draw(&self, board: &Board, hand: &Hand, window: &Window, cx: &App) -> Dialog {
        let t = sokkel_gpui::tokens(window, cx);
        let severities = SEVERITIES.map(|one| {
            let health = if one == Severity::Minor {
                Health::Degraded
            } else {
                Health::Outage
            };
            Segment::new(one.word(), one.label()).dot(t.color(health.color()))
        });
        let severity = Segmented::new("severity-choice", "Severity", severities)
            .value(SharedString::from(self.severity.word()))
            .on_change(edit(hand, |form: &mut Self, word: &SharedString| {
                form.severity = Severity::of(word).unwrap_or(form.severity);
            }));
        let places = [SelectOption::new(EVERYWHERE, "Everywhere")]
            .into_iter()
            .chain(SITES.iter().map(|site| SelectOption::new(site.id, site.city)));
        let place = SelectField::new("where", "Where", places)
            .value(self.place.clone())
            .on_change(edit(hand, |form: &mut Self, place: &SharedString| {
                form.place = place.clone()
            }));
        let mut assignee = SelectField::new("assignee", "Assignee", people(PEOPLE))
            .value(self.assignee.clone())
            .on_change(edit(hand, |form: &mut Self, name: &SharedString| {
                form.assignee = name.clone()
            }));
        if self.assignee == board.on_call_now() {
            assignee = assignee.hint("on call");
        }
        let public = SwitchField::new("public", "Show on the status page")
            .checked(self.public)
            .on_change(edit(hand, |form: &mut Self, shown: &bool| form.public = *shown));
        Dialog::new("new-incident", "New incident")
            .width(DialogWidth::Lg)
            .description("It opens as investigating, with your first update.")
            .confirm(DialogConfirm::new("Open incident", hand.press(Self::submit)).reason(self.why(cx)))
            .child(
                col()
                    .gap(px(16.0))
                    .child(TextField::new(&self.title, "What is wrong").placeholder("Slow exports from storage"))
                    .child(ControlField::new(
                        "severity",
                        "Severity",
                        gpui::div().flex().child(severity),
                    ))
                    .child(service_boxes(
                        "Services it touches",
                        &self.services,
                        hand,
                        |board| match &mut board.asked {
                            Some(Asked::Incident(form)) => Some(&mut form.services),
                            _ => None,
                        },
                    ))
                    .child(
                        Columns::fitting("who", 2, px(160.0))
                            .gap(px(16.0))
                            .child(place)
                            .child(assignee),
                    )
                    .child(TextField::area(&self.message, "First update").rows(3))
                    .child(public),
            )
    }
}

/// Hands the pager to someone else: who takes it, what they need to know, and whether the open
/// incidents go with it.
pub struct HandOver {
    to: SharedString,
    note: Entity<TextareaState>,
    /// Whether the open incidents go along.
    moves: bool,
}

/// The person after another in the team's order.
fn next_person(name: &str) -> &'static str {
    let at = PEOPLE.iter().position(|one| *one == name).map_or(0, |at| at + 1);
    PEOPLE[at % PEOPLE.len()]
}

impl HandOver {
    pub fn new(on_call: &str, window: &mut Window, cx: &mut Context<Board>) -> Self {
        Self {
            to: next_person(on_call).into(),
            note: area("", window, cx),
            moves: true,
        }
    }

    fn held(board: &Board) -> impl Iterator<Item = &Incident> {
        board.open().filter(|row| row.assignee == board.on_call_now())
    }

    fn submit(board: &mut Board, window: &mut Window, cx: &mut Context<Board>) {
        let Some(Asked::HandOver(form)) = board.asked.take() else {
            return;
        };
        let (at, to, note) = (now(cx), form.to.to_string(), written(&form.note, cx));
        let from = board.on_call_now().to_owned();
        let held: Vec<String> = Self::held(board).map(|row| row.id.clone()).collect();
        let answer = board.on_call.update("now", |now| {
            (now.person, now.since, now.note) = (to.clone(), at, note.clone());
        });
        board.saved(answer, window, cx);
        let given = to.clone();
        let answer = board.handovers.create(|id| Handover { id, at, from, to, note });
        board.saved(answer, window, cx);
        for id in held.iter().filter(|_| form.moves) {
            board.update_incident(id, |row| row.assignee.clone_from(&given), window, cx);
        }
    }

    fn draw(&self, board: &Board, hand: &Hand) -> Dialog {
        let from = board.on_call_now();
        let codes: Vec<&str> = Self::held(board).map(|row| row.code.as_str()).collect();
        let others = PEOPLE.into_iter().filter(|name| *name != from);
        let why = (self.to == from).then(|| format!("{from} is on call already.").into());
        let to = SelectField::new("to", "To", people(others))
            .value(self.to.clone())
            .on_change(edit(hand, |form: &mut Self, name: &SharedString| {
                form.to = name.clone()
            }));
        let moves = SwitchField::new(
            "moves",
            match codes.len() {
                1 => format!("Give {} the open incident", self.to),
                open => format!("Give {} the {open} open incidents", self.to),
            },
        )
        .explain(match codes.is_empty() {
            true => format!("{from} has no open incident."),
            false => codes.join(", "),
        })
        .checked(self.moves && !codes.is_empty())
        .disabled(codes.is_empty())
        .on_change(edit(hand, |form: &mut Self, on: &bool| form.moves = *on));
        Dialog::new("hand-over-dialog", "Hand over on call")
            .description(format!("{from} is on call now."))
            .confirm(DialogConfirm::new("Hand over", hand.press(Self::submit)).reason(why))
            .child(
                col()
                    .gap(px(16.0))
                    .child(to)
                    .child(
                        TextField::area(&self.note, "Note")
                            .rows(3)
                            .description("What they need to know: what is open, what to watch."),
                    )
                    .child(moves),
            )
    }
}

/// Deploys a new version of a service: it runs for a few seconds, slowing the service a little,
/// then succeeds.
pub struct NewDeploy {
    service: &'static Service,
    running: String,
    version: Entity<InputState>,
    note: Entity<InputState>,
}

impl NewDeploy {
    pub fn new(service: &'static Service, running: String, window: &mut Window, cx: &mut Context<Board>) -> Self {
        Self {
            service,
            version: input(&next_version(&running), true, window, cx),
            note: input("", false, window, cx),
            running,
        }
    }

    fn why(&self, cx: &App) -> Option<SharedString> {
        let version = typed(&self.version, cx);
        if !is_version(&version) {
            Some("Write the version as v1.2.3.".into())
        } else if version == self.running {
            Some(format!("{version} is running already.").into())
        } else {
            None
        }
    }

    fn submit(board: &mut Board, window: &mut Window, cx: &mut Context<Board>) {
        let Some(Asked::Deploy(form)) = board.asked.take() else {
            return;
        };
        let at = now(cx);
        let answer = board.deploys.create(|id| Deploy {
            id,
            service: form.service.id.into(),
            version: typed(&form.version, cx),
            at,
            by: ME.into(),
            state: DeployState::Running,
            note: typed(&form.note, cx),
        });
        board.saved(answer, window, cx);
    }

    fn draw(&self, hand: &Hand, cx: &App) -> Dialog {
        Dialog::new("deploy-dialog", format!("Deploy {}", self.service.id))
            .description(format!("{} is running now.", self.running))
            .confirm(DialogConfirm::new("Deploy", hand.press(Self::submit)).reason(self.why(cx)))
            .child(
                col()
                    .gap(px(16.0))
                    .child(TextField::new(&self.version, "Version").mono())
                    .child(TextField::new(&self.note, "What it changes").placeholder("A fix for a slow validate step")),
            )
    }
}

/// Schedules a window a service is taken down for work. While it runs the service is in
/// maintenance, here and on the status page.
pub struct NewWindow {
    service: &'static Service,
    title: Entity<InputState>,
    starts: Option<i64>,
    ends: Option<i64>,
    /// What stands wrong in the two fields.
    issues: [bool; 2],
}

impl NewWindow {
    /// Tomorrow from two to three in the night.
    pub fn new(service: &'static Service, window: &mut Window, cx: &mut Context<Board>) -> Self {
        let (tomorrow, zone) = (today(cx).plus(1), zone(cx));
        Self {
            service,
            title: input("", true, window, cx),
            starts: Some(at_clock(tomorrow, 2 * 60, &zone)),
            ends: Some(at_clock(tomorrow, 3 * 60, &zone)),
            issues: [false; 2],
        }
    }

    fn why(&self, cx: &App) -> Option<SharedString> {
        let why = match (self.starts, self.ends) {
            _ if typed(&self.title, cx).is_empty() => "Say what the work is.",
            (None, _) | (_, None) => "Pick when it starts and ends.",
            _ if self.issues.contains(&true) => "Put the times right first.",
            (Some(starts), Some(ends)) if ends <= starts => "It has to end after it starts.",
            _ => return None,
        };
        Some(why.into())
    }

    fn submit(board: &mut Board, window: &mut Window, cx: &mut Context<Board>) {
        let Some(Asked::Maintenance(form)) = board.asked.take() else {
            return;
        };
        let (Some(starts), Some(ends)) = (form.starts, form.ends) else {
            return;
        };
        let answer = board.maintenance.create(|id| Maintenance {
            id,
            service: form.service.id.into(),
            title: typed(&form.title, cx),
            starts,
            ends,
            by: ME.into(),
            cancelled: false,
        });
        board.saved(answer, window, cx);
    }

    fn draw(&self, hand: &Hand, cx: &App) -> Dialog {
        let zone = zone(cx);
        let field = |at: usize, label: &'static str, value: Option<i64>, least: i64| {
            DateTimeField::new(label, label)
                .step(15)
                .required(true)
                .min(sokkel_gpui::wall_clock(least, &zone))
                .on_issue(edit(hand, move |form: &mut Self, issue: &Option<Issue>| {
                    form.issues[at] = issue.is_some();
                }))
                .instant(
                    zone.clone(),
                    value,
                    edit(hand, move |form: &mut Self, moment: &Option<i64>| match at {
                        0 => form.starts = *moment,
                        _ => form.ends = *moment,
                    }),
                )
        };
        let now = now(cx);
        Dialog::new(
            "maintenance-dialog",
            format!("Schedule maintenance of {}", self.service.id),
        )
        .description("The status page lists it ahead, and shows it while it runs.")
        .confirm(DialogConfirm::new("Schedule", hand.press(Self::submit)).reason(self.why(cx)))
        .child(
            col()
                .gap(px(16.0))
                .child(TextField::new(&self.title, "What the work is").placeholder("Moving to larger disks"))
                .child(
                    Columns::fitting("times", 2, px(224.0))
                        .gap(px(16.0))
                        .child(field(0, "Starts", self.starts, now))
                        .child(field(1, "Ends", self.ends, self.starts.unwrap_or(now))),
                ),
        )
    }
}

/// A form a dialog fills in.
trait Form: 'static {
    fn of(asked: &mut Asked) -> Option<&mut Self>;
}

macro_rules! forms {
    ($($form:ident in $asked:ident),*) => {
        $(impl Form for $form {
            fn of(asked: &mut Asked) -> Option<&mut Self> {
                match asked {
                    Asked::$asked(form) => Some(form),
                    _ => None,
                }
            }
        })*
    };
}

forms!(NewIncident in Incident, HandOver in HandOver, NewDeploy in Deploy, NewWindow in Maintenance);

/// Puts what a field gives into the form that stands open.
fn edit<F: Form, V: ToOwned + ?Sized>(
    hand: &Hand,
    put: impl Fn(&mut F, &V) + 'static,
) -> impl Fn(&V, &mut Window, &mut App) + 'static
where
    V::Owned: 'static,
{
    hand.hear(move |board, value: &V, _, _| {
        if let Some(form) = board.asked.as_mut().and_then(F::of) {
            put(form, value);
        }
    })
}

pub fn draw(board: &Board, asked: &Asked, hand: &Hand, window: &Window, cx: &App) -> AnyElement {
    let dialog = match asked {
        Asked::Incident(form) => form.draw(board, hand, window, cx),
        Asked::HandOver(form) => form.draw(board, hand),
        Asked::Deploy(form) => form.draw(hand, cx),
        Asked::Maintenance(form) => form.draw(hand, cx),
    };
    dialog
        .on_close(hand.hear(|board, _: &DialogClose, _, _| board.asked = None))
        .into_any_element()
}
