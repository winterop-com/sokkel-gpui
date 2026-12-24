//! A run beside the page: its facts and what can be done with it, its steps, and its log.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, div, prelude::*, px};
use serde_json::Value;
use sokkel_gpui::{
    Button, ControlSize, DescriptionList, JsonTree, LogView, PaneTab, PanelSection, Problem, SidePanel, TermWidth,
    icons, row,
};

use crate::console::{Console, Hand, LiveRun};
use crate::logs::{outputs_of, run_log};
use crate::parts::{Quiet, run_buttons, run_facts, step_events};

/// What a run gives back, or `waiting` until it ends.
pub fn outputs(run: &LiveRun, waiting: &'static str) -> AnyElement {
    match outputs_of(&run.run, &run.at) {
        Some(value) => JsonTree::new("outputs", value).into_any_element(),
        None => Quiet(waiting.into()).into_any_element(),
    }
}

pub fn draw(console: &Console, run: &LiveRun, hand: &Hand, cx: &App) -> SidePanel {
    let prefs = console.prefs();
    let name = console.backend.job(&run.run.job).map(|job| job.name.as_str());
    let page = hand.go(format!("runs/{}", run.run.id));
    let page = Button::new("page", "Open page")
        .icon(icons::EXTERNAL_LINK)
        .outline()
        .size(ControlSize::Sm)
        .on_click(move |_, window, cx| page(window, cx));
    let failed = (run.at.state == crate::model::Status::Failed).then(|| {
        let step = run.at.step.as_deref().unwrap_or("a step");
        let problem = Problem::new("failed", format!("Failed at {step}"));
        match &run.run.error {
            Some(error) => problem.technical(error.clone()),
            None => problem,
        }
    });
    let skipped = run.run.skipped.clone();
    let skipped = skipped.map(|why| Problem::new("skipped", "Skipped").warning().detail(why));
    let details = div()
        .child(
            PanelSection::new("Run")
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(page)
                        .children(run_buttons(run, hand)),
                )
                .children(failed)
                .children(skipped)
                .child(DescriptionList::new(run_facts(run, name, cx)).term_width(TermWidth::Fixed(px(96.0)))),
        )
        .child(PanelSection::new("Inputs").child(JsonTree::new("inputs", Value::Object(run.run.inputs.clone()))))
        .child(PanelSection::new("Outputs").child(outputs(run, "Once the run ends.")));
    let steps = PanelSection::new("Steps").child(step_events(run));
    let lines = Rc::new(run_log(&run.run, &run.at, console.now()));
    let log = LogView::new(SharedString::from(format!("log-{}", run.run.id)), lines)
        .follow(prefs.follow_log)
        .unnumbered();
    let log = if prefs.wrap_log { log.wrap() } else { log };
    SidePanel::new(
        SharedString::from(format!("run-{}", run.run.id)),
        [
            PaneTab::new("details", "Details").content(details),
            PaneTab::new("steps", "Steps").content(steps),
            PaneTab::new("log", "Log").content(div().p(px(12.0)).child(log)),
        ],
    )
    .value(console.panel_tab.clone())
    .on_change(hand.hear(|console, tab: &SharedString, _, _| console.panel_tab = tab.clone()))
}
