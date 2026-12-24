//! The invoices of the range and the segment, filtered, sorted and saved as views, each with what
//! can be done about it.

use std::rc::Rc;

use gpui::{AnyElement, App, ClipboardItem, Context, SharedString, Window, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Cell, Chip, Column, ConfirmDialog, DialogClose, DialogConfirm, Filter, FilterBar, FilterField, FilterOperator,
    FilterType, FilterValue, RowAction, SavedView, SavedViews, SearchField, SelectOption, Table, TableLayout, Toast,
    ToastKind, filter_rows, icons,
};

use super::{revenue_header, turn};
use crate::app::{Analytics, Hand};
use crate::days::{named, short_day};
use crate::dialogs::Asked;
use crate::model::{BillKind, Invoice, InvoiceStatus, InvoiceView, ListSetup, Money, PAID, Plan, REGIONS, Region};
use crate::parts::{plan_column, view_bar};
use crate::reads::Reads;

pub const STATES: [InvoiceStatus; 4] = [
    InvoiceStatus::Paid,
    InvoiceStatus::Open,
    InvoiceStatus::Failed,
    InvoiceStatus::Refunded,
];

fn stands(status: InvoiceStatus) -> &'static str {
    match status {
        InvoiceStatus::Paid => "Paid",
        InvoiceStatus::Open => "Open",
        InvoiceStatus::Failed => "Failed",
        InvoiceStatus::Refunded => "Refunded",
    }
}

fn bills(kind: BillKind) -> &'static str {
    match kind {
        BillKind::Renewal => "A month",
        BillKind::Upgrade => "A new plan",
        BillKind::Seats => "Seats added",
    }
}

/// One of a few, by its id.
pub fn set(id: &'static str) -> FilterValue {
    FilterValue::Set(vec![id.into()])
}

/// Numbers are asked for by their bounds first, not by both ends.
pub const BOUNDS: [FilterOperator; 3] = [FilterOperator::AtLeast, FilterOperator::AtMost, FilterOperator::Between];

fn fields(money: Money) -> Vec<FilterField<Invoice>> {
    let rate = money.0.rate();
    let kinds = [BillKind::Renewal, BillKind::Upgrade, BillKind::Seats];
    vec![
        FilterField::new("status", "State", FilterType::Set, |one: &Invoice| set(one.status.id()))
            .options(STATES.map(|status| SelectOption::new(status.id(), stands(status))))
            .icon(icons::CIRCLE_DOT),
        FilterField::new("plan", "Plan", FilterType::Set, |one: &Invoice| set(one.plan.id()))
            .options(PAID.map(|plan| SelectOption::new(plan.id(), Plan::name(plan))))
            .icon(icons::LAYERS),
        FilterField::new("region", "Region", FilterType::Set, |one: &Invoice| {
            set(one.region.id())
        })
        .options(REGIONS.map(|region| SelectOption::new(region.id(), Region::name(region))))
        .icon(icons::EARTH),
        FilterField::new("kind", "For", FilterType::Set, |one: &Invoice| set(one.kind.id()))
            .options(kinds.map(|kind| SelectOption::new(kind.id(), bills(kind))))
            .icon(icons::LAYERS),
        FilterField::new("amount", "Amount", FilterType::Number, move |one: &Invoice| {
            FilterValue::Number(one.amount as f64 * rate)
        })
        .operators(BOUNDS)
        .unit(money.0.code())
        .icon(icons::BANKNOTE),
        FilterField::new("date", "Date", FilterType::Date, |one: &Invoice| {
            FilterValue::Day(named(one.day))
        })
        .icon(icons::CALENDAR_DAYS),
    ]
}

/// A column of where the invoices stand.
pub fn state_column() -> Column<Invoice> {
    let draw = |one: &Invoice, _: &mut Window, cx: &mut App| {
        Cell::element(Chip::status("state", one.status.id(), cx).no_dot())
    };
    Column::drawn("status", "State", draw).width(px(112.0))
}

fn columns(reads: &Rc<Reads>) -> Vec<Column<Invoice>> {
    let money = reads.money;
    let team = |reads: &Rc<Reads>| {
        let reads = reads.clone();
        move |one: &Invoice| SharedString::from(reads.billed(one).name.clone())
    };
    let (name, by_name) = (team(reads), team(reads));
    vec![
        Column::new("id", "Invoice", |one: &Invoice| Cell::code(one.id.clone()))
            .width(px(160.0))
            .sort(|one| one.id.clone()),
        Column::new("team", "Team", name).share(px(160.0), 1.0).sort(by_name),
        plan_column(|one: &Invoice| one.plan).sort(|one| one.plan.id()),
        Column::new("kind", "For", |one: &Invoice| Cell::text(bills(one.kind)).muted())
            .width(px(120.0))
            .sort(|one| one.kind.id()),
        Column::new("region", "Region", |one: &Invoice| one.region.name())
            .width(px(144.0))
            .sort(|one| one.region.id()),
        Column::new("date", "Date", |one: &Invoice| short_day(one.day))
            .width(px(104.0))
            .sort(|one| one.at as f64),
        state_column().sort(|one| one.status.id()),
        Column::new("amount", "Amount", move |one: &Invoice| money.whole(one.amount as f64))
            .width(px(112.0))
            .end()
            .sort(|one| one.amount as f64),
    ]
}

fn views(app: &Analytics, hand: &Hand) -> SavedViews<ListSetup> {
    let views = app.invoice_views.rows().iter().map(|view| {
        let shown = SavedView::new(view.id.clone(), view.name.clone(), view.state.clone());
        if view.locked { shown.locked() } else { shown }
    });
    let chosen = app.invoice_views.get(&app.invoices.view);
    let chosen = chosen.map(|view| SharedString::from(view.id.clone()));
    let (saves, renames) = (hand.clone(), hand.clone());
    SavedViews::new("views", views, chosen, app.invoices.setup.clone())
        .on_change(hand.hear(|app, view: &SavedView<ListSetup>, _, _| app.open_view(&view.id)))
        .on_save(hand.hear(|app, view: &SavedView<ListSetup>, _, _| {
            let state = view.state.clone();
            app.invoice_views.update(&view.id, |kept| kept.state = state).ok();
        }))
        .on_save_new(move |state, name, window, cx| {
            let (state, name) = (state.clone(), name.to_string());
            let save = saves.act(move |app, _, _| {
                let made = app.invoice_views.create(|id| InvoiceView {
                    id,
                    name: name.clone(),
                    state: state.clone(),
                    locked: false,
                });
                if let Ok(made) = made {
                    app.invoices.view = made.id;
                }
            });
            save(window, cx);
        })
        .on_rename(move |view, name, window, cx| {
            let (id, name) = (view.id.clone(), name.to_string());
            let rename = renames.act(move |app, _, _| {
                app.invoice_views.update(&id, |kept| kept.name.clone_from(&name)).ok();
            });
            rename(window, cx);
        })
        .on_delete(hand.hear(|app, view: &SavedView<ListSetup>, _, _| {
            app.invoice_views.remove(&view.id).ok();
            app.open_view("all");
        }))
}

type Act = fn(&mut Analytics, &Invoice, &mut Window, &mut Context<Analytics>);

/// What can be done about an invoice; on a listing also the way to its team and its number.
pub fn actions(invoice: &Invoice, listed: Option<&str>, hand: &Hand) -> Vec<RowAction> {
    use InvoiceStatus::*;
    let act = |label: &'static str, stands: &[InvoiceStatus], else_why: &'static str, act: Act| {
        let own = invoice.clone();
        let act = hand.act(move |app, window, cx| act(app, &own, window, cx));
        let why = (!stands.contains(&invoice.status)).then(|| else_why.into());
        RowAction::new(label, act).reason(why)
    };
    let team = listed.map(|team| {
        let number = SharedString::from(invoice.id.clone());
        let copy = move |window: &mut Window, cx: &mut App| {
            cx.write_to_clipboard(ClipboardItem::new_string(number.to_string()));
            Toast::new("Copied").description(number.clone()).show(window, cx);
        };
        [
            RowAction::new("Open team", hand.go(format!("customers/{team}"))).icon(icons::EXTERNAL_LINK),
            RowAction::new("Copy number", copy).icon(icons::COPY),
        ]
    });
    let again = act(
        "Charge again",
        &[Failed, Open],
        "It is not waiting for a payment.",
        |app, invoice, window, cx| {
            let paid = app.charge_again(invoice, cx) == Paid;
            let money = Money(app.prefs.currency).whole(invoice.amount as f64);
            let note = if paid {
                Toast::new(format!("{} paid", invoice.id))
                    .kind(ToastKind::Success)
                    .description(format!("The card went through for {money}."))
            } else {
                Toast::new(format!("{} declined again", invoice.id))
                    .kind(ToastKind::Error)
                    .description("The card was declined. Try again later.")
            };
            note.show(window, cx);
        },
    );
    let again = again.icon(icons::ROTATE_CCW);
    let again = if listed.is_some() { again.apart() } else { again };
    let own = [
        again,
        act(
            "Mark paid",
            &[Open, Failed],
            "It is not waiting for a payment.",
            |app, invoice, window, cx| {
                app.say_invoice(invoice, Paid, window, cx);
            },
        ),
        act(
            "Refund",
            &[Paid],
            "Only a paid invoice is paid back.",
            |app, invoice, _, _| {
                app.asked = Some(Asked::Refund(invoice.clone()));
            },
        )
        .icon(icons::UNDO_2)
        .destructive(),
    ];
    team.into_iter().flatten().chain(own).collect()
}

/// The question before an invoice is paid back.
pub fn refunding(app: &Analytics, invoice: &Invoice, hand: &Hand) -> ConfirmDialog {
    let own = invoice.clone();
    let refund = hand.press(move |app, window, cx| {
        app.asked = None;
        app.say_invoice(&own, InvoiceStatus::Refunded, window, cx);
    });
    let refund = DialogConfirm::new("Refund", refund).destructive();
    let money = Money(app.prefs.currency).whole(invoice.amount as f64);
    let team = app.billed(invoice);
    ConfirmDialog::new("refund", format!("Refund {}?", invoice.id), refund)
        .detail(format!("{money} goes back to {team}, and leaves the revenue."))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None))
}

pub fn draw(app: &Analytics, reads: &Rc<Reads>, hand: &Hand, cx: &App) -> [AnyElement; 4] {
    let listing = &app.invoices;
    let money = reads.money;
    let fields = Rc::new(fields(money));
    let query = listing.search.read(cx).value().trim().to_lowercase();
    let shown = reads
        .invoices_shown
        .read((listing.setup.filters.clone(), query), |(filters, query)| {
            let all = reads.invoices();
            if filters.is_empty() && query.is_empty() {
                return all;
            }
            let rows = filter_rows(&all, filters, &fields).into_iter().filter(|one| {
                let words = format!("{} {}", one.id, reads.billed(one).name);
                words.to_lowercase().contains(query)
            });
            Rc::new(rows.cloned().collect())
        });
    let paid = shown.iter().filter(|one| one.status == InvoiceStatus::Paid);
    let paid: i64 = paid.map(|one| one.amount).sum();

    let bar = FilterBar::new("filters", fields)
        .filters(listing.setup.filters.clone())
        .on_change(hand.hear(|app, filters: &[Filter], _, _| app.invoices.setup.filters = filters.to_vec()));
    let (menus, opens) = (reads.clone(), reads.clone());
    let (acts, goes) = (hand.clone(), hand.clone());
    let table = Table::new(
        "invoices",
        "Invoices",
        shown,
        |one: &Invoice| one.id.clone().into(),
        columns(reads),
    )
    .fill()
    .min_width(px(896.0))
    .search(SearchField::new(&listing.search).placeholder("Search"))
    .toolbar(bar)
    .layout(listing.setup.layout.clone())
    .on_layout(hand.hear(|app, layout: &TableLayout, _, _| app.invoices.setup.layout = layout.clone()))
    .actions(move |one| actions(one, Some(&menus.billed(one).id), &acts))
    .on_open(move |one, window, cx| goes.go(format!("customers/{}", opens.billed(one).id))(window, cx))
    .foot(format!(
        "{} paid of these, {}",
        money.whole(paid as f64),
        reads.view.range.said()
    ))
    .row_words(|rows| {
        let word = if rows == 1 { "invoice" } else { "invoices" };
        format!("{} {word}", locale_number(rows as f64))
    })
    .empty("No invoice in this range matches.");
    [
        revenue_header().action(turn("invoices", hand)).into_any_element(),
        view_bar(reads, hand).into_any_element(),
        views(app, hand).into_any_element(),
        table.into_any_element(),
    ]
}

impl Analytics {
    /// Sets the invoices up as a saved view does.
    pub fn open_view(&mut self, id: &str) {
        self.invoices.view = id.to_owned();
        self.invoices.setup = self
            .invoice_views
            .get(id)
            .map(|view| view.state.clone())
            .unwrap_or_default();
    }

    /// The name of the team an invoice bills.
    fn billed(&self, invoice: &Invoice) -> &str {
        self.world().map_or("the team", |world| &world.teams[invoice.team].name)
    }

    /// Puts an invoice where the person says, and says so in the corner.
    fn say_invoice(&mut self, invoice: &Invoice, status: InvoiceStatus, window: &mut Window, cx: &mut Context<Self>) {
        self.set_invoice(invoice, status, cx);
        let money = Money(self.prefs.currency).whole(invoice.amount as f64);
        Toast::new(format!("{} {}", invoice.id, stands(status).to_lowercase()))
            .description(format!("{}, {money}", self.billed(invoice)))
            .show(window, cx);
    }
}
