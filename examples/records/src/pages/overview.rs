//! What waits for review: the responses by state, the forms a record starts from, and the server
//! behind both.

use gpui::{Context, IntoElement, Window, prelude::*, px};
use sokkel_gpui::{
    Button, Chip, Columns, ControlSize, DescriptionList, Fact, FactLayout, ItemCard, Moved, PageHeader, Section,
    ServerState, ShellPage, SortableGrid, SortableItem, Stat, StatusColor, StatusLook, icons, tokens,
};

use super::{ARROW, goes};
use crate::app::{Hand, Records};
use crate::data::backend::{ReceiptState, SERVER, STATES};
use crate::data::forms::{Form, question_count};
use crate::parts::{count, kind_badge, state_dot};

pub fn draw(app: &Records, hand: &Hand, window: &mut Window, cx: &mut Context<Records>) -> ShellPage {
    let waiting = app.waiting();
    let send = match waiting {
        0 => "Send on".to_owned(),
        waiting => format!("Send on {waiting}"),
    };
    let send = Button::new("send-on", send)
        .size(ControlSize::Sm)
        .icon(icons::SEND)
        .disabled(waiting == 0)
        .on_click(hand.press(|app, window, cx| app.send_all_on(window, cx)));
    ShellPage::new()
        .child(
            PageHeader::new("header", "Overview")
                .description(
                    "What the server holds right now: the responses not yet sent on to the register, the forms a \
                     record starts from, and the server behind both.",
                )
                .action(send),
        )
        .child(responses(app, hand, window, cx))
        .child(start(app, hand))
        .child(server(app, hand))
}

fn responses(app: &Records, hand: &Hand, window: &Window, cx: &Context<Records>) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let tiles = STATES.map(|state| {
        let held = app.held(state);
        let go = hand.go(format!("responses/in/{}", state.key()));
        let tile = Stat::new(state.key(), state.label(), held.to_string())
            .tile()
            .dot(state_dot(state, &t))
            .note(state.note())
            .on_select(move |_, window, cx| go(window, cx));
        if state == ReceiptState::Received && held > 0 {
            tile.emphasis().large()
        } else {
            tile
        }
    });
    Section::new("responses", "Responses")
        .flat()
        .description("Every response the server stored, and where each one is now. Each tile opens the list of them.")
        .child(Columns::fitting("states", 4, px(120.0)).gap(px(12.0)).children(tiles))
}

fn start(app: &Records, hand: &Hand) -> impl IntoElement + use<> {
    let forms = app.backend.in_order();
    let cards = forms.iter().map(|form| {
        let (form, hand) = (*form, hand.clone());
        SortableItem::new(form.id, form.title, move |_, _, _| card(form, &hand))
    });
    let order: Vec<String> = forms.iter().map(|form| form.id.to_owned()).collect();
    let moved = hand.hear(move |app, moved: &Moved, _, _| {
        let mut order = order.clone();
        let form = order.remove(moved.from);
        order.insert(moved.to, form);
        app.backend.form_order = order;
    });
    Section::new("start", "Start a record")
        .flat()
        .meta(forms.len().to_string())
        .description(
            "Every form the server serves is one you can fill in and file. A registration registers a household for \
             the follow-ups under it. Drag a form to put the ones you file most first.",
        )
        .action(goes("all-forms", "All forms", ARROW, "forms", hand))
        .child(
            SortableGrid::new("forms", "Forms to start a record from", cards)
                .min_item_width(px(224.0))
                .on_move(moved),
        )
}

fn card(form: &Form, hand: &Hand) -> ItemCard {
    let go = hand.go(format!("forms/{}", form.id));
    ItemCard::new(form.id, form.title)
        .code(form.id)
        .status(kind_badge("kind", form))
        .status(count(question_count(form), "question"))
        .on_select(move |_, window, cx| go(window, cx))
}

fn server(app: &Records, hand: &Hand) -> impl IntoElement + use<> {
    let (words, color) = match app.server {
        ServerState::Up => ("answering", StatusColor::Succeeded),
        ServerState::Down => ("not answering", StatusColor::Failed),
        _ => ("checking", StatusColor::Queued),
    };
    Section::new("server", "This server")
        .action(goes("offers", "What this server offers", ARROW, "server", hand))
        .child(
            DescriptionList::new([
                Fact::new("Name", SERVER.name),
                Fact::new("Version", SERVER.version).code(),
                Fact::new("Address", SERVER.base).code(),
                Fact::element("State", Chip::look("state", StatusLook::new(words, color))),
            ])
            .layout(FactLayout::Stacked)
            .two_columns(),
        )
}
