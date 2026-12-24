//! Every form the server serves, grouped by how it is filed: periodic reports, single events, and
//! programs with their registration and follow-ups.

use gpui::{Context, IntoElement, Window, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Cell, Column, Columns, ItemCard, PageHeader, Section, ShellPage, Table, TextExt, TextRole, Weight, col,
    tokens,
};

use crate::app::{Hand, Records};
use crate::data::forms::{Form, FormKind, PROGRAM_WATER, forms, question_count};
use crate::parts::{count, kind_badge};

pub fn draw(hand: &Hand, _: &mut Window, _: &mut Context<Records>) -> ShellPage {
    let (id, title, description) = PROGRAM_WATER;
    ShellPage::new()
        .child(
            PageHeader::new("header", "Forms")
                .description(
                    "The forms the server serves, grouped by how each is filed: counts for a place over a period, \
                     single events, and programs that register a household once and visit it after.",
                )
                .action(ApiLink::new("api", "/forms")),
        )
        .child(cards(FormKind::Periodic, hand))
        .child(cards(FormKind::Event, hand))
        .child(
            Section::new("programs", "Programs")
                .flat()
                .meta("1")
                .description(FormKind::Registration.note())
                .child(
                    Section::new(id, title)
                        .description(description)
                        .flush()
                        .child(program(id, title, hand)),
                ),
        )
}

fn cards(kind: FormKind, hand: &Hand) -> impl IntoElement + use<> {
    let of: Vec<&'static Form> = forms().iter().filter(|form| form.kind == kind).collect();
    let held = of.len();
    let cards = of.into_iter().map(|form| {
        let go = hand.go(format!("forms/{}", form.id));
        let card = ItemCard::new(form.id, form.title)
            .code(form.id)
            .description(form.description)
            .status(kind_badge("kind", form))
            .status(count(question_count(form), "question"))
            .on_select(move |_, window, cx| go(window, cx));
        match form.period {
            Some(period) => card.status(period.key()),
            None => card,
        }
    });
    Section::new(kind.group(), kind.group())
        .flat()
        .meta(held.to_string())
        .description(kind.note())
        .child(Columns::fitting("cards", 3, px(224.0)).gap(px(12.0)).children(cards))
}

/// The forms of a program, in the order a household meets them.
fn program(id: &'static str, title: &'static str, hand: &Hand) -> impl IntoElement + use<> {
    let of: Vec<&'static Form> = forms().iter().filter(|form| form.program == Some(id)).collect();
    let columns = [
        Column::drawn("form", "Form", |form: &&'static Form, window, cx| {
            let t = tokens(window, cx);
            let says = match form.kind {
                FormKind::Registration => "Registers the household once",
                _ if form.repeats => "Each visit is its own record",
                _ => "One record per household",
            };
            Cell::element(
                col()
                    .child(gpui::div().weight(&t, Weight::Medium).child(form.title))
                    .child(
                        gpui::div()
                            .text_role(&t, TextRole::Help)
                            .text_color(t.color("muted-foreground"))
                            .child(says),
                    ),
            )
        })
        .share(px(224.0), 1.0),
        Column::drawn("kind", "Kind", |form: &&'static Form, _, _| {
            Cell::element(kind_badge("kind", form))
        })
        .width(px(144.0)),
        Column::new("questions", "Questions", |form: &&'static Form| {
            question_count(form).to_string()
        })
        .width(px(96.0))
        .end(),
        Column::new("code", "Code", |form: &&'static Form| Cell::code(form.id)).width(px(128.0)),
    ];
    let open = hand.hear(|app, form: &&'static Form, _, _| app.go_to(&format!("forms/{}", form.id)));
    Table::new("program", title, of, |form| form.id.into(), columns)
        .named(|form| form.title)
        .list()
        .unframed()
        .auto_rows()
        .chevron()
        .on_open(open)
}
