//! The questions that an assistant asks back, one at a time.

use gpui::{App, Entity, Window, div, prelude::*, px};
use sokkel_gpui::{
    Question, QuestionChoice, QuestionKeys, Questionnaire, QuestionnaireState, TextExt, TextRole, col, icons, row,
    tokens,
};

use crate::{Story, still};

type Asked = Entity<QuestionnaireState>;

fn action() -> Question {
    Question::new("action", "What should happen to import-orders?").choices([
        QuestionChoice::new("rerun", "Rerun it now"),
        QuestionChoice::new("pause", "Pause its schedule"),
        QuestionChoice::new("leave", "Leave it"),
    ])
}

fn notify() -> Question {
    Question::new("notify", "Who hears when it fails again?")
        .description("Pick any number.")
        .multiple()
        .choices([
            QuestionChoice::new("email", "Email").description("The job's owners"),
            QuestionChoice::new("chat", "Chat").description("#orders"),
            QuestionChoice::new("webhook", "Webhook").description("A URL you name"),
        ])
}

fn source() -> Question {
    Question::new("source", "Which rows should validate check?")
        .description("The api had no orders for 2026-10 at 14:02; your uploaded CSV has 2,184.")
        .choices([
            QuestionChoice::new("api", "The orders from the api").description("As it is configured now"),
            QuestionChoice::new("upload", "The uploaded orders-2026-10.csv")
                .description("Checked against the orders rules"),
        ])
}

fn ask(questions: impl IntoIterator<Item = Question>, window: &mut Window, cx: &mut App) -> Asked {
    cx.new(|cx| QuestionnaireState::new(questions, window, cx))
}

/// A card on the page's ground.
fn panel(child: impl IntoElement, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    div()
        .w_full()
        .p(px(12.0))
        .rounded(t.radius("surface"))
        .border_1()
        .border_color(t.color("border-strong"))
        .bg(t.color("card"))
        .child(child)
}

fn captioned(caption: &'static str, asked: Questionnaire, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    let caption = div()
        .text_role(&t, TextRole::Xs)
        .text_color(t.color("muted-foreground"))
        .child(caption);
    col()
        .w(px(448.0))
        .gap(px(8.0))
        .child(caption)
        .child(panel(asked, window, cx))
}

fn grid(parts: impl IntoIterator<Item = gpui::Div>) -> gpui::Div {
    row().items_start().flex_wrap().gap(px(24.0)).children(parts)
}

fn variants(window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let one = ask([action().chosen(["rerun"]).required()], window, cx);
    let more = ask([notify().chosen(["email", "chat"]).required()], window, cx);
    let file = Question::new("file", "Which file should fetch read?")
        .typed("")
        .text("orders-2026-10.csv");
    let file = ask([file.required()], window, cx);
    still(cx, move |window, cx| {
        let part = |caption, asked: &Asked, keys: Option<QuestionKeys>| {
            let asked = Questionnaire::new(asked);
            let asked = match keys {
                Some(keys) => asked.shortcuts(keys),
                None => asked,
            };
            captioned(caption, asked, window, cx)
        };
        grid([
            part("single choice, letter shortcuts", &one, Some(QuestionKeys::Letters)),
            part("several choices, with descriptions", &more, Some(QuestionKeys::Numbers)),
            part("typed answer", &file, None),
        ])
    })
}

fn states(window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let missing = ask(
        [Question::new("code", "Name the new schedule")
            .typed("every-hour")
            .required()],
        window,
        cx,
    );
    missing.update(cx, |state, cx| state.refuse("code", "Give the schedule a code.", cx));
    let choices = [
        QuestionChoice::new("harbor-staging", "harbor-staging"),
        QuestionChoice::new("harbor-exports", "harbor-exports")
            .description("You cannot write to this bucket")
            .disabled(true),
    ];
    let target = Question::new("target", "Where should upload write?").choices(choices);
    let target = ask([target.chosen(["harbor-staging"]).required()], window, cx);
    let schedule = Question::new("schedule", "Cron schedule").typed("").text("2 * * * *");
    let schedule = ask([schedule.disabled(true)], window, cx);
    let both = action().typed("Another step").required();
    let both = ask([both], window, cx);
    both.update(cx, |state, cx| {
        state.refuse("action", "The schedule is already off.", cx)
    });
    still(cx, move |window, cx| {
        let part = |caption, asked: &Asked| captioned(caption, Questionnaire::new(asked), window, cx);
        grid([
            part("invalid, a required answer missing", &missing),
            part("a disabled choice", &target),
            part("disabled input", &schedule),
            part("a refused answer, choices and a text", &both),
        ])
    })
}

fn follow_up(window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let note = Question::new("note", "Anything to add to the change?").typed("A note for the run log");
    let questions = [action().chosen(["pause"]), source().chosen(["upload"]), note];
    let asked = cx.new(|cx| QuestionnaireState::new(questions, window, cx).start("source"));
    still(cx, move |window, cx| {
        let t = tokens(window, cx);
        let mark = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(32.0))
            .rounded_full()
            .bg(t.color("muted"))
            .child(icons::BOT.size(px(16.0)).ink(t.color("muted-foreground")));
        let asked = Questionnaire::new(&asked).shortcuts(QuestionKeys::Letters);
        row()
            .items_end()
            .w_full()
            .max_w(px(672.0))
            .gap(px(8.0))
            .child(mark)
            .child(div().flex_1().min_w_0().child(panel(asked, window, cx)))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Questionnaire", "Variants", (970.0, 610.0), variants)
            .act("focus", |s| s.keys("tab down"))
            .act("hover", |s| s.hover("Webhook")),
        Story::new("Questionnaire", "States", (970.0, 712.0), states),
        Story::new("Questionnaire", "Follow up", (760.0, 370.0), follow_up)
            .act("next", |s| s.click("Next"))
            .act("missing", |s| {
                s.click("Previous");
                s.click("Skip");
                s.click("Next");
                s.click("Submit");
            }),
        Story::new("Questionnaire", "Follow up phone", (390.0, 460.0), follow_up)
            .light_only()
            .phone(),
    ]
}
