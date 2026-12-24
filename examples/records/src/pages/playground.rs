//! Send one request to the demo server and read what it answers: the same backend the app reads,
//! through its API.

use std::time::Duration;

use gpui::{App, Context, Entity, Pixels, Task, Window, prelude::*, px};
use sokkel_gpui::{
    ApiAnswer, ApiPlayground, ApiPlaygroundState, ApiRequest, ApiSent, PageHeader, ShellPage, now, today,
};
use tidevann_shared::backend::LATENCY;

use crate::app::{Hand, Records};
use crate::data::api::{answer, hints_for, presets};
use crate::data::backend::{ReceiptState, SERVER};

/// How many requests are kept.
const KEPT: usize = 20;

/// The builder as the page opens: the last request sent.
pub fn start(app: &Records, window: &mut Window, cx: &mut Context<Records>) -> Entity<ApiPlaygroundState> {
    let last = app.sent.first().map(|sent| sent.request.clone());
    let request = last.unwrap_or_else(|| ApiRequest::get("/metadata"));
    cx.new(|cx| ApiPlaygroundState::new(&request, window, cx))
}

pub fn foot(app: &Records) -> String {
    let Some(last) = app.sent.first() else {
        return "Nothing sent yet".into();
    };
    let said = match &last.answer {
        Ok(answer) => format!("{} in {} ms", answer.status, answer.took.as_millis()),
        Err(_) => "no answer".into(),
    };
    format!("{} {} \u{b7} {said}", last.request.method, last.request.target())
}

impl Records {
    fn send(&mut self, request: ApiRequest, cx: &mut Context<Self>) -> Task<Result<ApiAnswer, gpui::SharedString>> {
        cx.spawn(async move |app, cx| {
            cx.background_executor().timer(Duration::from_millis(LATENCY)).await;
            let said = app.update(cx, |app, cx| {
                cx.notify();
                answer(&request, &mut app.backend, now(cx))
            });
            match said {
                Ok(said) => said.map_err(|why| why.to_string().into()),
                Err(gone) => Err(gone.to_string().into()),
            }
        })
    }
}

pub fn draw(app: &Records, hand: &Hand, cx: &mut Context<Records>) -> ShellPage {
    let page = ShellPage::new().child(PageHeader::new("header", "Playground").description(
        "Send one request to the server and read exactly what it answers. The presets beside the builder are the \
         server's own: one address for each kind of thing it serves, and the operations it declares.",
    ));
    let Some(state) = app.held_by::<Entity<ApiPlaygroundState>>() else {
        return page;
    };
    let receipts = app.backend.receipts.rows();
    let waiting = receipts.iter().find(|receipt| receipt.state == ReceiptState::Received);
    let sample = waiting.or(receipts.first()).map(|receipt| receipt.receipt.as_str());
    let asked = cx.weak_entity();
    let send = move |request: &ApiRequest, _: &mut Window, cx: &mut App| {
        let request = request.clone();
        let sent = asked.update(cx, |app, cx| app.send(request, cx));
        sent.unwrap_or_else(|gone| Task::ready(Err(gone.to_string().into())))
    };
    let (folded, width) = (app.prefs.presets_folded, app.prefs.presets_width);
    let folds = hand.hear(|app, to: &bool, _, _| app.prefs.presets_folded = *to);
    let sized = hand.hear(|app, to: &Pixels, _, _| app.prefs.presets_width = f32::from(*to));
    page.child(
        ApiPlayground::new(state, SERVER.base, send)
            .presets(presets(sample, &today(cx).to_string()))
            .rail(move |rail| {
                rail.folded(folded)
                    .on_folded_change(folds)
                    .size(px(width))
                    .on_size(sized)
            })
            .param_hints(hints_for)
            .header("Accept", "application/json")
            .note(
                "The path is under the server's base. Every request carries Accept: application/json, and this demo \
                 sends no credentials.",
            )
            .history(app.sent.clone())
            .on_sent(hand.hear(|app, sent: &ApiSent, _, _| {
                app.sent.insert(0, sent.clone());
                app.sent.truncate(KEPT);
            })),
    )
}
