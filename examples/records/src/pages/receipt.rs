//! A receipt: what arrived, what it is for, every answer and where it went. The same body stands on
//! a page of its own and in the sheet over the list.

use gpui::{App, Context, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::periods::PeriodWords;
use sokkel_gpui::{
    ApiLink, Banner, BannerTone, Button, Cell, CodeLanguage, Column, ConfirmDialog, ControlSize, DescriptionList,
    DialogClose, DialogConfirm, Fact, FactLayout, PageHeader, Section, ShellPage, SourceSheet, StackPlace, Table,
    TextExt, TextLink, TextRole, Timeline, TimelineEvent, Weight, col, icons, tokens,
};

use super::{GAP, lost, quiet};
use crate::app::{Hand, Records};
use crate::data::api::receipt_source;
use crate::data::backend::{Receipt, ReceiptState};
use crate::data::forms::{CountGrid, Form, cell_key, form_of, grid_cells};
use crate::data::geo::place_name;
use crate::parts::{answer_text, count, failed, kind_badge, on_day, section_trail, state_chip, told, when};

/// What is asked of the receipt shown.
#[derive(Default)]
pub struct Acts {
    /// Its raw record stands open.
    raw: bool,
}

/// The register's part: whether to withdraw is asked, or a request is on its way.
#[derive(Default)]
pub struct Register {
    /// The receipt asked about.
    asking: Option<String>,
    busy: bool,
}

/// An answer as its row: its key, the section it was asked in, the question and the answer.
struct Answer {
    id: &'static str,
    part: &'static str,
    label: &'static str,
    text: String,
}

/// The answers in the order the form asks them; a question left unanswered is not in the record,
/// so it is not here.
fn answers(form: &Form, receipt: &Receipt) -> Vec<Answer> {
    let asked = form.sections.iter().flat_map(|section| {
        let questions = section.questions.iter();
        questions.map(|question| Answer {
            id: question.id,
            part: section.title,
            label: question.label,
            text: answer_text(Some(question), receipt.answers.get(question.id)),
        })
    });
    asked.filter(|answer| !answer.text.is_empty()).collect()
}

/// How many questions a receipt answers, as its list of answers counts them.
fn answered(receipt: &Receipt) -> usize {
    match form_of(&receipt.form_id) {
        None => 0,
        Some(form) if form.grid.is_some() => receipt.answers.0.len(),
        Some(form) => answers(form, receipt).len(),
    }
}

pub fn foot(app: &Records, code: &str, cx: &App) -> Option<String> {
    let receipt = app.backend.receipt_of(code)?;
    Some(format!(
        "{} \u{b7} received {}",
        count(answered(receipt), "answer"),
        when(receipt.received_at, cx)
    ))
}

impl Records {
    pub fn send_on(&mut self, receipt: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.register.busy = true;
        let code = receipt.to_owned();
        let sent = code.clone();
        self.ask(
            move |backend, now| backend.forward(&sent, now),
            move |app, answer, window, cx| {
                app.register.busy = false;
                let refusal = app
                    .backend
                    .receipt_of(&code)
                    .and_then(|receipt| receipt.refusal.clone());
                match answer {
                    Ok(ReceiptState::Rejected) => failed("Refused by the register", refusal.unwrap_or_default()),
                    Ok(_) => told("Sent on", "The register took the record."),
                    Err(why) => failed("Not sent on", why.to_string()),
                }
                .show(window, cx);
            },
            window,
            cx,
        );
    }

    pub fn withdraw(&mut self, receipt: &str, note: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.register.busy = true;
        let code = receipt.to_owned();
        self.ask(
            move |backend, now| backend.withdraw(&code, note, now),
            |app, answer, window, cx| {
                app.register.busy = false;
                match answer {
                    Ok(()) => {
                        app.register.asking = None;
                        told("Withdrawn", "The register keeps the record, no longer active.")
                    }
                    Err(why) => failed("Not withdrawn", why.to_string()),
                }
                .show(window, cx);
            },
            window,
            cx,
        );
    }
}

/// What can be done with a receipt where it is now: send it on, or take it back out of the register.
pub fn action(app: &Records, receipt: &Receipt, hand: &Hand) -> Option<Button> {
    let code = receipt.receipt.clone();
    match receipt.state {
        ReceiptState::Received | ReceiptState::Rejected => {
            let again = receipt.state == ReceiptState::Rejected;
            let send = Button::new("send-on", if again { "Send on again" } else { "Send on" })
                .size(ControlSize::Sm)
                .icon(icons::SEND)
                .disabled(app.register.busy)
                .on_click(hand.press(move |app, window, cx| app.send_on(&code, window, cx)));
            Some(send)
        }
        ReceiptState::Forwarded => {
            let ask = Button::new("withdraw", "Withdraw")
                .size(ControlSize::Sm)
                .outline()
                .icon(icons::UNDO_2)
                .on_click(hand.press(move |app, _, _| app.register.asking = Some(code.clone())));
            Some(ask)
        }
        ReceiptState::Withdrawn => None,
    }
}

/// The question before a record is withdrawn, while it stands.
pub fn question(app: &Records, hand: &Hand) -> Option<ConfirmDialog> {
    let code = app.register.asking.clone()?;
    let act = hand.press(move |app, window, cx| app.withdraw(&code, "Taken back from the receipt.", window, cx));
    let confirm = DialogConfirm::new("Withdraw", act)
        .busy(app.register.busy)
        .busy_label("Withdrawing")
        .destructive();
    let question = ConfirmDialog::new("withdraw", "Withdraw this record from the register?", confirm)
        .detail(
            "The register keeps it, no longer active, and its counts leave every report. This cannot be sent on \
             again.",
        )
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.register.asking = None));
    Some(question)
}

/// A link in a list of facts.
fn link(id: &'static str, words: impl Into<SharedString>, path: String, hand: &Hand) -> TextLink {
    TextLink::new(id, words).on_click(hand.press(move |app, _, _| app.go_to(&path)))
}

pub fn body(app: &Records, receipt: &Receipt, hand: &Hand, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let form = form_of(&receipt.form_id);
    let refusal = receipt
        .refusal
        .as_ref()
        .filter(|_| receipt.state == ReceiptState::Rejected);
    let refused = refusal.map(|why| {
        let words = format!(
            "Refused by the register: {why} Change nothing here; file the record again once it is put right, or send \
             this one on again."
        );
        Banner::new("refused", words).tone(BannerTone::Critical)
    });
    let answered = answered(receipt);
    let given: gpui::AnyElement = match form {
        None => quiet(
            "The server no longer serves the form this record answers, so there are no questions to show.",
            window,
            cx,
        )
        .into_any_element(),
        Some(form) => match &form.grid {
            Some(grid) => counts(grid, receipt).into_any_element(),
            None => list(answers(form, receipt)).into_any_element(),
        },
    };
    let history = receipt.history.iter().enumerate().map(|(at, entry)| {
        let event = TimelineEvent::new(at, format!("{} by {}", entry.state.label(), entry.by))
            .at(when(entry.at, cx))
            .tone(match entry.state {
                ReceiptState::Received => "running",
                ReceiptState::Forwarded => "succeeded",
                ReceiptState::Rejected => "failed",
                ReceiptState::Withdrawn => "neutral",
            });
        match &entry.note {
            Some(note) => event.detail(note.clone()),
            None => event,
        }
    });
    col()
        .w_full()
        .gap(GAP)
        .children(refused)
        .child(received(receipt, form, answered, hand, cx))
        .child(filed_for(app, receipt, form, hand, cx))
        .child(
            Section::new("answers", "Answers")
                .flat()
                .meta(format!("{answered} answered"))
                .description(
                    "Every question the record answers, in the order the form asks them. A question left unanswered \
                     is not in the record.",
                )
                .child(given),
        )
        .child(
            Section::new("history", "History")
                .flat()
                .description("Where the record has been since it arrived.")
                .child(Timeline::new("events", history)),
        )
}

fn received(
    receipt: &Receipt,
    form: Option<&'static Form>,
    answered: usize,
    hand: &Hand,
    cx: &App,
) -> impl IntoElement + use<> {
    let of = match form {
        Some(form) => Fact::element("Form", link("form", form.title, format!("forms/{}", form.id), hand)),
        None => Fact::new("Form", receipt.form_id.clone()),
    };
    let by = match receipt.seed {
        Some(seed) => format!("Test data, seed {seed}"),
        None => "Entered by hand".into(),
    };
    Section::new("received", "Received")
        .description("The record as it arrived, not a view of what the register holds now.")
        .child(
            DescriptionList::new([
                Fact::new("Received", when(receipt.received_at, cx)),
                Fact::new("Receipt ID", receipt.receipt.clone()).code(),
                of,
                Fact::new("Answers", answered.to_string()).numeric(),
                Fact::new("Filed by", receipt.by.clone()),
                Fact::new("Identifier", by),
            ])
            .layout(FactLayout::Stacked)
            .two_columns(),
        )
}

fn filed_for(
    app: &Records,
    receipt: &Receipt,
    form: Option<&'static Form>,
    hand: &Hand,
    cx: &App,
) -> impl IntoElement + use<> {
    let place = link(
        "place",
        place_name(&receipt.place),
        format!("places/{}", receipt.place),
        hand,
    );
    let mut facts = vec![Fact::element("Place", place)];
    if let Some(period) = &receipt.period {
        let kind = form.and_then(|form| form.period);
        let words = PeriodWords::from_catalog(cx);
        let kind = kind.map(|kind| words.type_label(kind).to_owned());
        facts.push(Fact::new("Period", period.clone()).code());
        facts.push(Fact::new("Period type", kind.unwrap_or_default()));
    }
    if let Some(day) = &receipt.visit_date {
        facts.push(Fact::new("Visit date", on_day(day)));
    }
    if let Some(id) = &receipt.household_id {
        let home = app.backend.households.get(id);
        let name = home.map_or_else(|| id.clone(), |home| home.identifier.clone());
        facts.push(Fact::element(
            "Household",
            link("household", name, format!("people/{id}"), hand),
        ));
    }
    facts.push(Fact::element("State", state_chip("state", receipt.state.key(), cx)));
    Section::new("filed-for", "Filed for")
        .description("Where and when the record is for, read off the stored record.")
        .child(DescriptionList::new(facts).layout(FactLayout::Stacked).two_columns())
}

fn list(answers: Vec<Answer>) -> Table<Answer> {
    let columns = [
        Column::drawn("question", "Question", |answer: &Answer, window, cx| {
            let t = tokens(window, cx);
            Cell::element(
                col()
                    .child(
                        gpui::div()
                            .text_role(&t, TextRole::Help)
                            .text_color(t.color("muted-foreground"))
                            .child(answer.part),
                    )
                    .child(gpui::div().weight(&t, Weight::Medium).child(answer.label)),
            )
        })
        .share(px(192.0), 2.0),
        Column::new("key", "Key", |answer: &Answer| Cell::code(answer.id).muted()).width(px(144.0)),
        Column::new("answer", "Answer", |answer: &Answer| answer.text.clone())
            .share(px(128.0), 1.0)
            .stack(StackPlace::Primary),
    ];
    Table::new("list", "Answers", answers, |answer| answer.id.into(), columns)
        .named(|answer| answer.label)
        .list()
        .auto_rows()
}

/// The counts of a periodic report, as the grid they were entered in.
fn counts(grid: &CountGrid, receipt: &Receipt) -> impl IntoElement + use<> {
    let given = receipt.answers.clone();
    let cells = grid_cells(grid).into_iter().map(|cell| {
        let given = given.clone();
        let column = Column::new(
            cell.value.clone(),
            cell.label,
            move |row: &crate::data::forms::GridRow| {
                let count = given.number(&cell_key(row.id, &cell.value));
                count.map(locale_number).unwrap_or_default()
            },
        )
        .width(px(96.0))
        .end();
        match cell.band {
            Some(band) => column.band(band),
            None => column,
        }
    });
    let label = Column::new("label", "Question", |row: &crate::data::forms::GridRow| row.label).share(px(192.0), 1.0);
    let columns: Vec<_> = [label].into_iter().chain(cells).collect();
    Table::new("counts", "Answers", grid.rows.to_vec(), |row| row.id.into(), columns)
        .named(|row| row.label)
        .list()
        .group_by(|row| row.part)
        .stack_below(px(640.0))
}

pub fn draw(app: &Records, code: &str, hand: &Hand, window: &mut Window, cx: &mut Context<Records>) -> ShellPage {
    let trail = section_trail("Responses", "responses", hand);
    let Some(receipt) = app.backend.receipt_of(code) else {
        return lost(
            "Response",
            trail,
            format!("The server holds no response under the receipt {code}."),
        );
    };
    let form = form_of(&receipt.form_id);
    let raw = Button::new("raw", "Raw record")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::FILE_JSON)
        .on_click(hand.press(|app, _, _| {
            if let Some(acts) = app.holds::<Acts>() {
                acts.raw = true;
            }
        }));
    let header = PageHeader::new("header", form.map_or("Response", |form| form.title))
        .code(code.to_owned())
        .trail(trail)
        .action(ApiLink::new("api", format!("/responses/{code}")))
        .action(raw);
    let header = match form {
        Some(form) => header.meta(kind_badge("kind", form)),
        None => header,
    };
    let header = header.meta(state_chip("state", receipt.state.key(), cx));
    let header = match action(app, receipt, hand) {
        Some(action) => header.action(action),
        None => header,
    };
    let source = app.held_by::<Acts>().is_some_and(|acts| acts.raw).then(|| {
        raw_record(
            app,
            serde_json::to_string_pretty(&receipt_source(receipt)).unwrap_or_default(),
            "The record exactly as the server stored it.",
            hand,
        )
        .on_close(hand.act(|app, _, _| {
            if let Some(acts) = app.holds::<Acts>() {
                acts.raw = false;
            }
        }))
    });
    ShellPage::new()
        .child(header)
        .child(body(app, receipt, hand, window, cx))
        .children(source)
}

/// A record as the server stores it, in a sheet as wide as the person last dragged one.
pub fn raw_record(app: &Records, source: String, says: &'static str, hand: &Hand) -> SourceSheet {
    SourceSheet::new("raw", "Raw record", source)
        .language(CodeLanguage::Json)
        .description(says)
        .size(px(app.prefs.source_width))
        .on_size(hand.hear(|app, to: &gpui::Pixels, _, _| app.prefs.source_width = f32::from(*to)))
}
