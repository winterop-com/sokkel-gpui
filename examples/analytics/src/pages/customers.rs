//! Every team: where it stands, what it pays and paid in the range, and who looks after it; a press
//! opens its page.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, App, Entity, SharedString, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    AvatarSize, Cell, Chip, Column, Filter, FilterBar, FilterField, FilterType, FilterValue, InputState, PageHeader,
    PersonAvatar, SearchField, SelectOption, Sort, Table, filter_rows, icons, row,
};

use super::invoices::{BOUNDS, set};
use crate::app::{Analytics, Hand};
use crate::days::{counted, day_of, named, short_day};
use crate::metrics::Segment;
use crate::model::{COUNTRIES, InvoiceStatus, Money, PEOPLE, PLANS, Plan, REGIONS, Region, Standing, TeamStatus};
use crate::parts::{plan_column, view_bar};
use crate::reads::Reads;
use crate::view::Span;
use crate::world::{World, standing};

/// How the teams are listed: filtered, sorted, and what is looked for.
pub struct Listing {
    pub search: Entity<InputState>,
    pub filters: Vec<Filter>,
    pub sort: Option<Sort>,
}

impl Listing {
    pub fn new(search: Entity<InputState>) -> Self {
        Self {
            search,
            filters: Vec::new(),
            sort: Some(Sort::down("mrr")),
        }
    }
}

/// A team with where it stands now and what it paid in the range.
#[derive(Clone)]
pub struct Customer {
    pub id: SharedString,
    pub name: SharedString,
    pub country: &'static str,
    pub region: Region,
    pub owner: &'static str,
    pub created: i64,
    pub signed_up: i64,
    pub now: Standing,
    pub paid: i64,
}

/// The segment's teams at the world's moment.
pub fn read(world: &World, segment: Segment, span: &Span) -> Vec<Customer> {
    let mut paid: HashMap<usize, i64> = HashMap::new();
    for invoice in &world.invoices {
        if (span.from..span.to).contains(&invoice.at) && invoice.status == InvoiceStatus::Paid {
            *paid.entry(invoice.team).or_default() += invoice.amount;
        }
    }
    let rows = world.teams.iter().enumerate().filter_map(|(at, team)| {
        let now = standing(team, world.now, &world.zone);
        let within = segment.region.is_none_or(|region| team.region == region)
            && segment.plan.is_none_or(|plan| now.plan == plan);
        within.then(|| Customer {
            id: team.id.clone().into(),
            name: team.name.clone().into(),
            country: COUNTRIES
                .iter()
                .find(|country| country.name == team.country)
                .map_or("", |country| country.name),
            region: team.region,
            owner: team.owner.name(),
            created: team.created,
            signed_up: day_of(team.created, &world.zone),
            now,
            paid: paid.get(&at).copied().unwrap_or(0),
        })
    });
    rows.collect()
}

pub fn state(status: TeamStatus) -> &'static str {
    match status {
        TeamStatus::Active => "active",
        TeamStatus::Dormant => "dormant",
        TeamStatus::Churned => "churned",
    }
}

fn fields(money: Money) -> Vec<FilterField<Customer>> {
    let rate = money.0.rate();
    let states = [("active", "Active"), ("dormant", "Dormant"), ("churned", "Churned")];
    let itself = |name: &'static str| SelectOption::new(name, name);
    vec![
        FilterField::new("plan", "Plan", FilterType::Set, |row: &Customer| set(row.now.plan.id()))
            .options(PLANS.map(|plan| SelectOption::new(plan.id(), Plan::name(plan))))
            .icon(icons::LAYERS),
        FilterField::new("status", "State", FilterType::Set, |row: &Customer| {
            set(state(row.now.status))
        })
        .options(states.map(|(id, label)| SelectOption::new(id, label)))
        .icon(icons::CIRCLE_DOT),
        FilterField::new("region", "Region", FilterType::Set, |row: &Customer| {
            set(row.region.id())
        })
        .options(REGIONS.map(|region| SelectOption::new(region.id(), Region::name(region))))
        .icon(icons::EARTH),
        FilterField::new("country", "Country", FilterType::Set, |row: &Customer| set(row.country))
            .options(COUNTRIES.iter().map(|country| itself(country.name)))
            .icon(icons::FLAG),
        FilterField::new("owner", "Looked after by", FilterType::Set, |row: &Customer| {
            set(row.owner)
        })
        .options(PEOPLE.map(|person| itself(person.name())))
        .icon(icons::USER_ROUND),
        FilterField::new("seats", "Seats", FilterType::Number, |row: &Customer| {
            FilterValue::Number(row.now.seats as f64)
        })
        .operators(BOUNDS)
        .icon(icons::USERS),
        FilterField::new("mrr", "MRR", FilterType::Number, move |row: &Customer| {
            FilterValue::Number(row.now.mrr as f64 * rate)
        })
        .operators(BOUNDS)
        .unit(money.0.code())
        .icon(icons::BANKNOTE),
        FilterField::new("signedUp", "Signed up", FilterType::Date, |row: &Customer| {
            FilterValue::Day(named(row.signed_up))
        })
        .icon(icons::CALENDAR_DAYS),
    ]
}

fn columns(money: Money) -> [Column<Customer>; 9] {
    [
        Column::new("team", "Team", |row: &Customer| row.name.clone())
            .share(px(176.0), 1.0)
            .sort(|row| row.name.clone()),
        plan_column(|row: &Customer| row.now.plan).sort(|row| row.now.plan as usize as f64),
        Column::drawn("status", "State", |row: &Customer, _, cx| {
            Cell::element(Chip::status("state", state(row.now.status), cx).no_dot())
        })
        .width(px(112.0))
        .sort(|row| state(row.now.status)),
        Column::new("seats", "Seats", |row: &Customer| row.now.seats.to_string())
            .width(px(72.0))
            .end()
            .sort(|row| row.now.seats as f64),
        Column::new("mrr", "MRR", move |row: &Customer| money.whole(row.now.mrr as f64))
            .width(px(96.0))
            .end()
            .sort(|row| row.now.mrr as f64),
        Column::new("paid", "Paid in range", move |row: &Customer| {
            Cell::text(money.whole(row.paid as f64)).muted()
        })
        .width(px(136.0))
        .end()
        .sort(|row| row.paid as f64),
        Column::new("country", "Country", |row: &Customer| row.country)
            .width(px(144.0))
            .sort(|row| row.country),
        Column::new("owner", "Looked after by", |one: &Customer| {
            let avatar = PersonAvatar::new(one.owner).size(AvatarSize::Xxs);
            Cell::element(row().items_center().gap(px(4.0)).child(avatar).child(one.owner))
        })
        .width(px(152.0))
        .sort(|row| row.owner),
        Column::new("signedUp", "Signed up", |row: &Customer| short_day(row.signed_up))
            .width(px(116.0))
            .sort(|row| row.created as f64),
    ]
}

pub fn draw(app: &Analytics, reads: &Rc<Reads>, hand: &Hand, cx: &App) -> [AnyElement; 3] {
    let listing = &app.customers;
    let all = reads.customers();
    let fields = Rc::new(fields(reads.money));
    let query = listing.search.read(cx).value().trim().to_lowercase();
    let shown = reads
        .customers_shown
        .read((listing.filters.clone(), query), |(filters, query)| {
            if filters.is_empty() && query.is_empty() {
                return all.clone();
            }
            let rows = filter_rows(&all, filters, &fields).into_iter().filter(|row| {
                let words = format!("{} {}", row.name, row.country);
                words.to_lowercase().contains(query)
            });
            Rc::new(rows.cloned().collect())
        });
    let paying = all.iter().filter(|row| row.now.mrr > 0).count();
    let count = format!(
        "{}, {} paying",
        counted(all.len(), "team"),
        locale_number(paying as f64)
    );

    let bar = FilterBar::new("filters", fields)
        .filters(listing.filters.clone())
        .on_change(hand.hear(|app, filters: &[Filter], _, _| app.customers.filters = filters.to_vec()));
    let goes = hand.clone();
    let table = Table::new(
        "customers",
        "Customers",
        shown,
        |row: &Customer| row.id.clone(),
        columns(reads.money),
    )
    .named(|row| row.name.clone())
    .fill()
    .min_width(px(960.0))
    .search(SearchField::new(&listing.search).placeholder("Search"))
    .toolbar(bar)
    .sort(listing.sort.clone())
    .on_sort(hand.hear(|app, sort: &Option<Sort>, _, _| app.customers.sort = sort.clone()))
    .on_open(move |row, window, cx| goes.go(format!("customers/{}", row.id))(window, cx))
    .foot(format!("Paid in range: {}", reads.view.range.said()))
    .row_words(|rows| counted(rows, "team"))
    .empty("No team matches.");
    [
        PageHeader::new("header", "Customers").count(count).into_any_element(),
        view_bar(reads, hand).into_any_element(),
        table.into_any_element(),
    ]
}
