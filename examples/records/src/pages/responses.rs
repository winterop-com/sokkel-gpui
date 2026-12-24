//! Every response the server stored, filtered by its state and form, the chosen one open in a sheet
//! beside the list.

use gpui::{App, ClipboardItem, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Button, Cell, Column, ControlSize, DetailSheet, FilterChip, InputState, PageHeader, RowAction,
    SearchField, Segment, Segmented, SelectOption, ShellPage, Sort, Table, Toast, icons, row, tokens,
};
use tidevann_shared::Frame;

use super::{goes, hear, receipt};
use crate::app::{Hand, Records};
use crate::data::backend::{Receipt, ReceiptState, STATES};
use crate::data::forms::{form_of, forms, is_answered};
use crate::data::geo::place_name;
use crate::parts::{count, failed, kind_badge, state_chip, state_dot, when};

/// What the list narrows to and the response open beside it.
pub struct Listing {
    query: Entity<InputState>,
    forms: Vec<SharedString>,
    opened: Option<SharedString>,
    reading: bool,
}

impl Listing {
    pub fn new(window: &mut Window, cx: &mut Context<Records>) -> Self {
        Self {
            query: Frame::input(window, cx),
            forms: Vec::new(),
            opened: None,
            reading: false,
        }
    }

    fn shows(&self, receipt: &Receipt, asked: &str) -> bool {
        let words = format!("{} {} {}", receipt.receipt, title(receipt), place_name(&receipt.place));
        (self.forms.is_empty() || self.forms.iter().any(|form| *form == receipt.form_id))
            && words.to_lowercase().contains(asked)
    }
}

fn title(receipt: &Receipt) -> String {
    form_of(&receipt.form_id).map_or_else(|| receipt.form_id.clone(), |form| form.title.to_owned())
}

fn answers(receipt: &Receipt) -> usize {
    let given = receipt.answers.0.iter();
    given.filter(|(_, value)| is_answered(Some(value))).count()
}

fn columns() -> [Column<Receipt>; 7] {
    [
        Column::new("form", "Form", |receipt: &Receipt| Cell::text(title(receipt)).strong())
            .share(px(160.0), 1.0)
            .sort(title),
        Column::drawn("received", "Received", |receipt: &Receipt, _, cx| {
            Cell::text(when(receipt.received_at, cx))
        })
        .width(px(200.0))
        .sort(|receipt| receipt.received_at as f64),
        Column::drawn("kind", "Kind", |receipt: &Receipt, _, _| {
            form_of(&receipt.form_id).map_or_else(Cell::missing, |form| Cell::element(kind_badge("kind", form)))
        })
        .width(px(144.0)),
        Column::new("place", "Place", |receipt: &Receipt| place_name(&receipt.place))
            .width(px(144.0))
            .sort(|receipt| place_name(&receipt.place)),
        Column::drawn("state", "State", |receipt: &Receipt, _, cx| {
            Cell::element(state_chip("state", receipt.state.key(), cx))
        })
        .width(px(112.0))
        .sort(|receipt| receipt.state.key()),
        Column::new("answers", "Answers", |receipt: &Receipt| answers(receipt).to_string())
            .width(px(88.0))
            .end()
            .sort(|receipt| answers(receipt) as f64),
        Column::new("receipt", "Receipt", |receipt: &Receipt| {
            Cell::code(receipt.receipt[..12].to_owned()).muted()
        })
        .width(px(144.0)),
    ]
}

fn actions(receipt: &Receipt, hand: &Hand) -> Vec<RowAction> {
    let code = receipt.receipt.clone();
    let mut actions = vec![
        RowAction::new("Open the full page", hand.go(format!("responses/{code}"))).icon(icons::ARROW_UP_RIGHT),
        RowAction::new("Copy the receipt ID", {
            let code = code.clone();
            move |window: &mut Window, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                Toast::new("Copied").description(code.clone()).show(window, cx);
            }
        })
        .icon(icons::COPY),
    ];
    match receipt.state {
        ReceiptState::Received | ReceiptState::Rejected => {
            let send = hand.act(move |app, window, cx| app.send_on(&code, window, cx));
            actions.push(RowAction::new("Send on", send).icon(icons::SEND).apart());
        }
        ReceiptState::Forwarded => {
            let back = hand.act(move |app, window, cx| app.withdraw(&code, "Taken back from the list.", window, cx));
            actions.push(
                RowAction::new("Withdraw", back)
                    .icon(icons::UNDO_2)
                    .destructive()
                    .apart(),
            );
        }
        ReceiptState::Withdrawn => {}
    }
    actions
}

impl Records {
    fn read_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(listing) = self.holds::<Listing>() {
            listing.reading = true;
        }
        self.ask(
            |backend, _| backend.list(),
            |app, answer, window, cx| {
                if let Some(listing) = app.holds::<Listing>() {
                    listing.reading = false;
                }
                match answer {
                    Ok(all) => {
                        Toast::new("Read again").description(format!("{} on the server.", count(all, "response")))
                    }
                    Err(why) => failed("Not read", why.to_string()),
                }
                .show(window, cx);
            },
            window,
            cx,
        );
    }
}

pub fn draw(
    app: &Records,
    state: Option<&str>,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Records>,
) -> ShellPage {
    let page = ShellPage::new().fill();
    let Some(listing) = app.held_by::<Listing>() else {
        return page;
    };
    let t = tokens(window, cx);
    let state = state.and_then(ReceiptState::from_key);
    let all = app.backend.receipts.rows();
    let asked = listing.query.read(cx).value().trim().to_lowercase();
    let mut shown = all.to_vec();
    shown.retain(|receipt| state.is_none_or(|state| receipt.state == state) && listing.shows(receipt, &asked));

    let waiting = app.waiting();
    let api = match state {
        Some(state) => format!("/responses?state={}", state.key()),
        None => "/responses".into(),
    };
    let header = PageHeader::new("header", "Responses")
        .description("Every record the server stored, and where each one is now.")
        .action(ApiLink::new("api", api))
        .action(
            Button::new("reload", "Reload")
                .size(ControlSize::Sm)
                .outline()
                .icon(icons::REFRESH_CW)
                .turning(listing.reading)
                .disabled(listing.reading)
                .on_click(hand.press(|app, window, cx| app.read_again(window, cx))),
        )
        .action(
            Button::new("send-on", "Send on")
                .size(ControlSize::Sm)
                .icon(icons::SEND)
                .reason((waiting == 0).then(|| "Nothing waits to be sent on.".into()))
                .on_click(hand.press(|app, window, cx| app.send_all_on(window, cx))),
        );
    let segments = STATES.map(|state| {
        Segment::new(state.key(), state.label())
            .count(app.held(state))
            .dot(state_dot(state, &t))
    });
    let segments = [Segment::new("all", "All").count(all.len())]
        .into_iter()
        .chain(segments);
    let states = Segmented::new("state", "State", segments)
        .value(SharedString::from(state.map_or("all", ReceiptState::key)))
        .on_change(hand.hear(|app, to: &SharedString, _, _| match to.as_ref() {
            "all" => app.go_to("responses"),
            state => app.go_to(&format!("responses/in/{state}")),
        }));
    let of_form = FilterChip::new("form", "Form")
        .multiple()
        .options(forms().iter().map(|form| SelectOption::new(form.id, form.title)))
        .selected(listing.forms.clone())
        .on_select(hear(hand, |listing: &mut Listing, forms: &[SharedString]| {
            listing.forms = forms.to_vec();
        }));
    let acts = hand.clone();
    let table = Table::new(
        "responses",
        "Responses",
        shown,
        |receipt: &Receipt| receipt.receipt.clone().into(),
        columns(),
    )
    .named(title)
    .search(SearchField::new(&listing.query).placeholder("Search"))
    .toolbar(of_form)
    .on_open(hear(hand, |listing: &mut Listing, receipt: &Receipt| {
        listing.opened = Some(receipt.receipt.clone().into());
    }))
    .opened(listing.opened.clone())
    .actions(move |receipt| actions(receipt, &acts))
    .total(all.len())
    .default_sort(Sort::down("received"))
    .fill();
    let table = if all.is_empty() {
        table.empty(
            "The server has stored no response yet. One arrives here the moment a form is filed: open a form and \
             submit it.",
        )
    } else {
        table
    };
    let open = listing.opened.as_ref().and_then(|code| app.backend.receipt_of(code));
    page.child(header)
        .child(row().child(states))
        .child(table)
        .children(open.map(|receipt| sheet(app, receipt, hand, window, cx)))
}

/// The response chosen, over the list.
fn sheet(app: &Records, receipt: &Receipt, hand: &Hand, window: &Window, cx: &App) -> DetailSheet {
    let code = &receipt.receipt;
    let sheet = DetailSheet::new("receipt", title(receipt)).code(code.clone());
    let sheet = match form_of(&receipt.form_id) {
        Some(form) => sheet.item(kind_badge("kind", form)),
        None => sheet,
    };
    let sheet = sheet
        .item(state_chip("state", receipt.state.key(), cx))
        .item(goes(
            "page",
            "Open the full page",
            icons::ARROW_UP_RIGHT,
            format!("responses/{code}"),
            hand,
        ))
        .item(ApiLink::new("api", format!("/responses/{code}")))
        .size(px(app.prefs.response_width))
        .on_size(hand.hear(|app, to: &gpui::Pixels, _, _| app.prefs.response_width = f32::from(*to)))
        .on_close(hand.act(|app, _, _| {
            if let Some(listing) = app.holds::<Listing>() {
                listing.opened = None;
            }
        }))
        .child(receipt::body(app, receipt, hand, window, cx));
    match receipt::action(app, receipt, hand) {
        Some(action) => sheet.action(action),
        None => sheet,
    }
}
