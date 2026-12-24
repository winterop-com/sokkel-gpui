//! The registered households, searched by identifier and filtered by region, water source and
//! state, each opening its own page.

use gpui::{App, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Button, Cell, Column, ControlSize, FilterChip, InputState, PageHeader, SearchField, SelectOption,
    ShellPage, Table, icons, row,
};
use tidevann_shared::Frame;

use super::hear;
use crate::app::{Hand, Records};
use crate::data::backend::Household;
use crate::data::forms::{AnswerValue, Question, form_of, questions_of};
use crate::data::geo::place_name;
use crate::parts::{answer_text, state_chip};

/// What the list narrows to.
pub struct Listing {
    query: Entity<InputState>,
    regions: Vec<SharedString>,
    sources: Vec<SharedString>,
    states: Vec<SharedString>,
}

impl Listing {
    pub fn new(window: &mut Window, cx: &mut Context<Records>) -> Self {
        Self {
            query: Frame::input(window, cx),
            regions: Vec::new(),
            sources: Vec::new(),
            states: Vec::new(),
        }
    }

    fn shows(&self, home: &Household, asked: &str) -> bool {
        let among = |chosen: &[SharedString], value: &str| chosen.is_empty() || chosen.iter().any(|one| one == value);
        home.identifier.to_lowercase().contains(asked)
            && among(&self.regions, &home.region)
            && among(&self.sources, &home.source)
            && among(&self.states, home.status.key())
    }
}

/// A question of the registration, by its id.
pub fn enrolled(id: &str) -> Option<&'static Question> {
    questions_of(form_of("FRM-ENROLL")?).find(|question| question.id == id)
}

/// A household with how many visits were filed for it.
#[derive(Clone)]
struct Line {
    home: Household,
    visits: usize,
}

fn source(line: &Line) -> String {
    answer_text(enrolled("source"), Some(&AnswerValue::Text(line.home.source.clone())))
}

fn columns() -> [Column<Line>; 8] {
    [
        Column::new("identifier", "Identifier", |line: &Line| {
            Cell::code(line.home.identifier.clone())
        })
        .width(px(160.0))
        .sort(|line| line.home.identifier.clone()),
        Column::new("region", "Region", |line: &Line| place_name(&line.home.region))
            .width(px(128.0))
            .sort(|line| place_name(&line.home.region)),
        Column::new("site", "Site", |line: &Line| place_name(&line.home.site))
            .share(px(128.0), 1.0)
            .sort(|line| place_name(&line.home.site)),
        Column::new("size", "People", |line: &Line| line.home.size.to_string())
            .width(px(80.0))
            .end()
            .sort(|line| line.home.size as f64),
        Column::new("source", "Water source", source)
            .width(px(160.0))
            .sort(|line| line.home.source.clone()),
        Column::new("visits", "Visits", |line: &Line| line.visits.to_string())
            .width(px(80.0))
            .end()
            .sort(|line| line.visits as f64),
        Column::drawn("registered", "Registered", |line: &Line, _, cx: &mut App| {
            Cell::text(sokkel_gpui::zone(cx).day_at(line.home.registered_at).medium())
        })
        .width(px(128.0))
        .sort(|line| line.home.registered_at as f64),
        Column::drawn("status", "State", |line: &Line, _, cx| {
            Cell::element(state_chip("state", line.home.status.key(), cx))
        })
        .width(px(112.0))
        .sort(|line| line.home.status.key()),
    ]
}

pub fn draw(app: &Records, hand: &Hand, cx: &mut Context<Records>) -> ShellPage {
    let page = ShellPage::new().fill();
    let Some(listing) = app.held_by::<Listing>() else {
        return page;
    };
    let query = listing.query.read(cx).value();
    let query = query.trim();
    let homes = app.backend.households.rows();
    let shown = homes.iter().filter(|home| listing.shows(home, &query.to_lowercase()));
    let mut shown: Vec<Line> = shown
        .map(|home| {
            let events = app.backend.events_of(&home.id);
            Line {
                home: home.clone(),
                visits: events.iter().filter(|event| event.form_id != "FRM-ENROLL").count(),
            }
        })
        .collect();
    shown.sort_by_key(|line| std::cmp::Reverse(line.home.registered_at));

    let register = hand.go("forms/FRM-ENROLL");
    let header = PageHeader::new("header", "Households")
        .description(
            "The households the water survey follows. One row is one registered household, named by the identifier \
             the server gave it.",
        )
        .action(ApiLink::new(
            "api",
            if query.is_empty() {
                "/households".to_owned()
            } else {
                format!("/households?identifier={query}")
            },
        ))
        .action(
            Button::new("register", "Register")
                .size(ControlSize::Sm)
                .icon(icons::USER_PLUS)
                .on_click(move |_, window, cx| register(window, cx)),
        );
    let mut regions: Vec<&str> = homes.iter().map(|home| home.region.as_str()).collect();
    regions.sort_unstable();
    regions.dedup();
    let facet = |id: &'static str,
                 name: &'static str,
                 options: Vec<SelectOption>,
                 chosen: &[SharedString],
                 put: fn(&mut Listing, Vec<SharedString>)| {
        FilterChip::new(id, name)
            .multiple()
            .options(options)
            .selected(chosen.to_vec())
            .on_select(hear(hand, move |listing: &mut Listing, chosen: &[SharedString]| {
                put(listing, chosen.to_vec());
            }))
    };
    let regions = regions
        .into_iter()
        .map(|region| SelectOption::new(region.to_owned(), place_name(region)));
    let sources = enrolled("source").map_or(&[][..], |question| question.options).iter();
    let sources = sources.map(|option| SelectOption::new(option.value, option.label));
    let states = ["active", "completed"].map(|state| SelectOption::new(state, state));
    let filters = row()
        .flex_wrap()
        .gap(px(8.0))
        .child(facet(
            "region",
            "Region",
            regions.collect(),
            &listing.regions,
            |listing, to| listing.regions = to,
        ))
        .child(facet(
            "source",
            "Water source",
            sources.collect(),
            &listing.sources,
            |listing, to| {
                listing.sources = to;
            },
        ))
        .child(facet(
            "state",
            "State",
            states.into(),
            &listing.states,
            |listing, to| listing.states = to,
        ));
    let table = Table::new(
        "households",
        "Households",
        shown,
        |line: &Line| line.home.id.clone().into(),
        columns(),
    )
    .named(|line| line.home.identifier.clone())
    .search(SearchField::new(&listing.query).placeholder("Identifier"))
    .toolbar(filters)
    .on_open(hand.hear(|app, line: &Line, _, _| app.go_to(&format!("people/{}", line.home.id))))
    .chevron()
    .empty(if homes.is_empty() {
        "No household is registered yet. Register one with the household registration form."
    } else {
        "No household matches the search and the filters."
    })
    .fill();
    page.child(header).child(table)
}
