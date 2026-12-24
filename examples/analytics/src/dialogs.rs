//! What the app asks before it changes something: a team's plan, a goal, a refund, and what is
//! deleted for everyone.

use gpui::{AnyElement, App, SharedString, prelude::*};
use sokkel_gpui::{ConfirmDialog, DialogClose, DialogConfirm, Toast};
use tidevann_shared::Demo as _;

use crate::app::{Analytics, Hand};
use crate::model::Invoice;
use crate::pages::customer::{self, PlanForm};
use crate::pages::goals::{self, GoalForm};
use crate::pages::invoices;

/// The dialog that stands open.
pub enum Asked {
    Refund(Invoice),
    Plan(PlanForm),
    /// The team by its id.
    CancelPlan(String),
    Goal(GoalForm),
    DeleteFunnel(String),
    DeleteReport(String),
    DeleteGoal(String),
}

/// The question before something saved is deleted.
fn deleting(
    name: SharedString,
    detail: &'static str,
    delete: impl Fn(&mut Analytics) + 'static,
    hand: &Hand,
) -> ConfirmDialog {
    let question = format!("Delete {name}?");
    let delete = hand.press(move |app, window, cx| {
        app.asked = None;
        delete(app);
        Toast::new(format!("{name} deleted")).show(window, cx);
    });
    ConfirmDialog::new("delete", question, DialogConfirm::new("Delete", delete).destructive())
        .detail(detail)
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None))
}

pub fn draw(app: &mut Analytics, hand: &Hand, cx: &App) -> Option<AnyElement> {
    let reads = app.reads()?;
    let dialog = match app.asked.as_ref()? {
        Asked::Refund(invoice) => invoices::refunding(app, invoice, hand).into_any_element(),
        Asked::Plan(form) => customer::changing(form, &reads, hand)?.into_any_element(),
        Asked::CancelPlan(team) => customer::cancelling(team, &reads, hand)?.into_any_element(),
        Asked::Goal(form) => goals::setting(form, &reads, hand, cx).into_any_element(),
        Asked::DeleteFunnel(id) => {
            let (name, id) = (app.funnels.get(id)?.name.clone(), id.clone());
            let detail = "The funnel goes for everyone; the teams it counts stay as they are.";
            let delete = move |app: &mut Analytics| {
                app.funnels.remove(&id).ok();
                app.go("funnels");
            };
            deleting(name.into(), detail, delete, hand).into_any_element()
        }
        Asked::DeleteReport(id) => {
            let (name, id) = (app.reports.get(id)?.name.clone(), id.clone());
            let detail = "The report goes for everyone; the figures it reads stay as they are.";
            let delete = move |app: &mut Analytics| {
                app.reports.remove(&id).ok();
                // what was not saved of it goes with it
                app.leave("reports");
                app.report = None;
            };
            deleting(name.into(), detail, delete, hand).into_any_element()
        }
        Asked::DeleteGoal(id) => {
            let (name, id) = (app.goals.get(id)?.name.clone(), id.clone());
            let detail = "The goal goes for everyone; the figures it reads stay as they are.";
            let delete = move |app: &mut Analytics| {
                app.goals.remove(&id).ok();
            };
            deleting(name.into(), detail, delete, hand).into_any_element()
        }
    };
    Some(dialog)
}
