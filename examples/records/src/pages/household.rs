//! One registered household: who it is, what it told the survey, its place in the program, and
//! every visit filed for it.

use gpui::{App, Context, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Banner, BannerTone, Button, ConfirmDialog, ControlSize, DescriptionList, DialogClose, DialogConfirm, Fact,
    FactLayout, LinkedText, PageHeader, Section, ShellPage, TermWidth, TextLink, Unfoldable, col, icons, zone,
};

use super::households::enrolled;
use super::receipt::raw_record;
use super::{goes, hear, lost, quiet};
use crate::app::{Hand, Records};
use crate::data::api::household_json;
use crate::data::backend::{Household, HouseholdStatus, Receipt};
use crate::data::forms::{AnswerValue, PROGRAM_WATER, form_of, questions_of};
use crate::data::geo::place_name;
use crate::parts::{answer_text, count, count_as, failed, on_day, section_trail, state_chip, told, when};

/// What is asked of the household shown: its raw record, or to take it out of the register.
#[derive(Default)]
pub struct Asked {
    raw: bool,
    removing: bool,
    busy: bool,
}

fn visits<'a>(app: &'a Records, id: &str) -> Vec<&'a Receipt> {
    let mut events = app.backend.events_of(id);
    events.retain(|event| event.form_id != "FRM-ENROLL");
    events
}

pub fn foot(app: &Records, id: &str, cx: &App) -> Option<String> {
    let home = app.backend.households.get(id)?;
    let registered = zone(cx).day_at(home.registered_at).medium();
    Some(format!(
        "{} \u{b7} registered {registered}",
        count(visits(app, id).len(), "visit")
    ))
}

impl Records {
    fn remove_household(&mut self, home: &Household, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(asked) = self.holds::<Asked>() {
            asked.busy = true;
        }
        let (id, identifier) = (home.id.clone(), home.identifier.clone());
        let page = self.frame.path.clone();
        self.ask(
            move |backend, _| backend.remove_household(&id),
            move |app, answer, window, cx| {
                if let Some(asked) = app.holds::<Asked>() {
                    asked.busy = false;
                }
                match answer {
                    Ok(()) => {
                        if app.frame.path == page {
                            app.go_to("people");
                        }
                        told(
                            "Household removed",
                            format!("{identifier} is no longer in the register; its records stay on the server."),
                        )
                    }
                    Err(why) => failed("Not removed", why.to_string()),
                }
                .show(window, cx);
            },
            window,
            cx,
        );
    }
}

pub fn draw(app: &Records, id: &str, hand: &Hand, window: &mut Window, cx: &mut Context<Records>) -> ShellPage {
    let trail = section_trail("Households", "people", hand);
    let Some(home) = app.backend.households.get(id) else {
        return lost("Household", trail, format!("No household is registered under {id}."));
    };
    let visits = visits(app, id);
    ShellPage::new()
        .child(header(home, hand, cx).trail(trail))
        .children(twins(app, home, hand))
        .child(identifier(app, home, hand, cx))
        .child(told_survey(home))
        .child(program(home, visits.len(), cx))
        .child(filed(&visits, hand, window, cx))
        .children(asked(app, home, hand))
}

fn header(home: &Household, hand: &Hand, cx: &App) -> PageHeader {
    let left = home.status == HouseholdStatus::Completed;
    let ask = |id: &'static str, label: &'static str, icon, put: fn(&mut Asked)| {
        Button::new(id, label)
            .size(ControlSize::Sm)
            .outline()
            .icon(icon)
            .on_click(hand.press(move |app, _, _| {
                if let Some(asked) = app.holds::<Asked>() {
                    put(asked);
                }
            }))
    };
    let record = |id: &'static str, label: &'static str, icon, form: &str, why: &'static str| {
        let go = hand.go(format!("forms/{form}/for/{}", home.id));
        Button::new(id, label)
            .size(ControlSize::Sm)
            .icon(icon)
            .reason(left.then(|| SharedString::from(why)))
            .on_click(move |_, window, cx| go(window, cx))
    };
    let leaves = "The household has left the survey.";
    let closed = "The household has left the survey, so it takes no more visits.";
    PageHeader::new("header", home.identifier.clone())
        .code(home.id.clone())
        .meta(state_chip("state", home.status.key(), cx))
        .meta(count_as(home.size as usize, "person", "people"))
        .meta(place_name(&home.site))
        .action(ApiLink::new(
            "api",
            format!("/households?identifier={}", home.identifier),
        ))
        .action(ask("raw", "Raw record", icons::FILE_JSON, |asked| asked.raw = true))
        .action(ask("remove", "Remove", icons::TRASH_2, |asked| asked.removing = true))
        .action(record("exit", "Exit interview", icons::DOOR_OPEN, "FRM-EXIT", leaves).outline())
        .action(record(
            "visit",
            "Record a visit",
            icons::CLIPBOARD_PLUS,
            "FRM-HOME",
            closed,
        ))
}

/// The other households with the same identifier, which the register refuses.
fn twins(app: &Records, home: &Household, hand: &Hand) -> Option<impl IntoElement + use<>> {
    let all = app.backend.households.rows().iter();
    let twins: Vec<&Household> = all
        .filter(|one| one.identifier == home.identifier && one.id != home.id)
        .collect();
    if twins.is_empty() {
        return None;
    }
    let carry = match twins.len() {
        1 => "Another household carries".to_owned(),
        others => format!("{others} other households carry"),
    };
    let before = format!("{carry} the same identifier: ");
    let after = ". The register refuses the second registration; remove the one registered by mistake.";
    let ids: Vec<&str> = twins.iter().map(|twin| twin.id.as_ref()).collect();
    let said = format!("{before}{}{after}", ids.join(", "));
    let words = LinkedText::new("twins").text(before);
    let words = twins.iter().enumerate().fold(words, |words, (at, twin)| {
        let path = format!("people/{}", twin.id);
        let words = if at > 0 { words.text(", ") } else { words };
        words.link(twin.id.clone(), hand.press(move |app, _, _| app.go_to(&path)))
    });
    Some(Banner::element("twins", said, words.text(after)).tone(BannerTone::Critical))
}

fn facts(facts: impl IntoIterator<Item = Fact>) -> DescriptionList {
    DescriptionList::new(facts).layout(FactLayout::Stacked).two_columns()
}

fn identifier(app: &Records, home: &Household, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let link = |id: &'static str, words: String, path: String| {
        TextLink::new(id, words).on_click(hand.press(move |app, _, _| app.go_to(&path)))
    };
    let place = |id: &'static str, place: &str| link(id, place_name(place), format!("places/{place}"));
    let events = app.backend.events_of(&home.id);
    let registration = match events.iter().find(|event| event.form_id == "FRM-ENROLL") {
        Some(event) => {
            let path = format!("responses/{}", event.receipt);
            Fact::element(
                "Registration",
                link("registration", event.receipt[..12].to_owned(), path),
            )
        }
        None => Fact::new("Registration", "Not on this server"),
    };
    Section::new("identifier", "Identifier")
        .description("What names the household. The server gave it when the registration was filed.")
        .child(facts([
            Fact::new("Identifier", home.identifier.clone()).code(),
            Fact::new("Registered", when(home.registered_at, cx)),
            Fact::element("Region", place("region", &home.region)),
            Fact::element("Site", place("site", &home.site)),
            registration,
        ]))
}

fn told_survey(home: &Household) -> impl IntoElement + use<> {
    let label = |id: &str| enrolled(id).map_or("", |question| question.label);
    let source = AnswerValue::Text(home.source.clone());
    Section::new("told", "What the household told the survey")
        .description("The answers the registration holds, as the server stores them.")
        .child(facts([
            Fact::new(label("born"), home.born.to_string()).numeric(),
            Fact::new(label("size"), home.size.to_string()).numeric(),
            Fact::new(label("source"), answer_text(enrolled("source"), Some(&source))),
            Fact::new(
                label("treats"),
                match home.treats {
                    None => "Not answered",
                    Some(true) => "Yes",
                    Some(false) => "No",
                },
            ),
        ]))
}

fn program(home: &Household, visits: usize, cx: &App) -> impl IntoElement + use<> {
    let taken = match home.status {
        HouseholdStatus::Completed => "Not taken: the household has left the survey.",
        HouseholdStatus::Active => "Taken: each visit is its own record.",
    };
    Section::new("program", "Program")
        .description("The program the household is registered in.")
        .child(facts([
            Fact::new("Program", PROGRAM_WATER.1),
            Fact::element("State", state_chip("state", home.status.key(), cx)),
            Fact::new("Visits", visits.to_string()).numeric(),
            Fact::new("New visits", taken),
        ]))
}

/// Every visit, the newest open.
fn filed(visits: &[&Receipt], hand: &Hand, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let section = Section::new("visits", "Visits")
        .flat()
        .meta(visits.len().to_string())
        .description("Every visit filed for the household, newest first. Each opens to its answers.");
    if visits.is_empty() {
        let none = "No visit has been filed for this household yet. Record one with Record a visit.";
        return section.child(quiet(none, window, cx));
    }
    let visits = visits.iter().enumerate().map(|(at, visit)| {
        let form = form_of(&visit.form_id);
        let title = form.map_or(visit.form_id.as_str(), |form| form.title);
        let day = match &visit.visit_date {
            Some(day) => on_day(day),
            None => when(visit.received_at, cx),
        };
        let answers = form.into_iter().flat_map(questions_of).filter_map(|question| {
            let text = answer_text(Some(question), visit.answers.get(question.id));
            (!text.is_empty()).then(|| Fact::new(question.label, text))
        });
        let open = goes(
            "receipt",
            "Open the receipt",
            icons::ARROW_UP_RIGHT,
            format!("responses/{}", visit.receipt),
            hand,
        );
        Unfoldable::new(SharedString::from(visit.id.clone()), format!("{title}, {day}"))
            .default_open(at == 0)
            .aside(state_chip("state", visit.state.key(), cx))
            .child(
                col()
                    .w_full()
                    .gap(px(8.0))
                    .child(DescriptionList::new(answers).term_width(TermWidth::Fixed(px(256.0))))
                    .child(gpui::div().flex().child(open.ghost())),
            )
    });
    section.child(col().w_full().gap(px(8.0)).children(visits))
}

/// The raw record or the question before the household is removed, while either stands.
fn asked(app: &Records, home: &Household, hand: &Hand) -> Option<gpui::AnyElement> {
    let asked = app.held_by::<Asked>()?;
    if asked.raw {
        let source = serde_json::to_string_pretty(&household_json(home)).unwrap_or_default();
        let sheet = raw_record(app, source, "The household exactly as the server stores it.", hand);
        let close = hand.act(|app, _, _| {
            if let Some(asked) = app.holds::<Asked>() {
                asked.raw = false;
            }
        });
        return Some(sheet.on_close(close).into_any_element());
    }
    asked.removing.then(|| {
        let gone = home.clone();
        let remove = hand.press(move |app, window, cx| app.remove_household(&gone, window, cx));
        let confirm = DialogConfirm::new("Remove", remove)
            .busy(asked.busy)
            .busy_label("Removing")
            .destructive();
        ConfirmDialog::new("remove", format!("Remove {}?", home.identifier), confirm)
            .detail(
                "The household leaves the register and takes no more visits. The records filed for it stay on the \
                 server.",
            )
            .on_close(hear(hand, |asked: &mut Asked, _: &DialogClose| asked.removing = false))
            .into_any_element()
    })
}
