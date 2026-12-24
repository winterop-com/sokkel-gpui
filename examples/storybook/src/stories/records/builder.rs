//! A request builder and the rail of presets beside it.

use std::time::Duration;

use gpui::{Context, Entity, Render, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    ApiAnswer, ApiParamHint, ApiPlayground, ApiPlaygroundState, ApiPreset, ApiPresetGroup, ApiRequest, ApiSent,
    Example, ExampleGroup, ExampleList, FoldingRail, Section,
};

use crate::{Story, page, still};

const ANSWER: &str = "{\n  \"forms\": [\n    { \"id\": \"stock-count\", \"title\": \"Monthly stock count\" },\n    { \"id\": \"visit\", \"title\": \"Household visit\" }\n  ],\n  \"total\": 6\n}";

struct Playing {
    state: Entity<ApiPlaygroundState>,
    history: Vec<ApiSent>,
}

impl Render for Playing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let reads = [
            ApiPreset::new("forms", ApiRequest::get("/forms").param("count", "2")).description("The first two forms."),
            ApiPreset::new("form", ApiRequest::get("/forms/stock-count")).description("One form and its questions."),
        ];
        let writes = [ApiPreset::new(
            "send",
            ApiRequest::new("POST", "/responses").body("{\n  \"form\": \"stock-count\"\n}"),
        )
        .description("Sends a response, which answers with its receipt.")];
        let playground = ApiPlayground::new(&self.state, "https://records.example.org/api", |request, _, _| {
            Task::ready(match request.path.as_ref() {
                "/forms" => Ok(ApiAnswer {
                    status: 200,
                    words: "OK".into(),
                    took: Duration::from_millis(84),
                    body: ANSWER.into(),
                }),
                "/down" => Err("The server did not answer.".into()),
                _ => Ok(ApiAnswer {
                    status: 404,
                    words: "Not Found".into(),
                    took: Duration::from_millis(12),
                    body: "{ \"error\": \"There is nothing at this address.\" }".into(),
                }),
            })
        })
        .presets([
            ApiPresetGroup::new("Reads", reads).note("They change nothing."),
            ApiPresetGroup::new("Operations", writes),
        ])
        .param_hints(|path| match path {
            "/forms" => vec![
                ApiParamHint::new("count").description("How many on a page"),
                ApiParamHint::new("page"),
            ],
            _ => Vec::new(),
        })
        .header("Accept", "application/json")
        .note("The path is under the server's base.")
        .history(self.history.clone())
        .on_sent(move |sent, _, cx| {
            view.update(cx, |this, cx| {
                this.history.insert(0, sent.clone());
                cx.notify();
            })
            .ok();
        });
        page().id("page").overflow_y_scroll().child(playground)
    }
}

fn playing(name: &'static str, size: (f32, f32)) -> Story {
    Story::new("API playground", name, size, |window, cx| {
        let request = ApiRequest::get("/forms").param("count", "2");
        cx.new(|cx| Playing {
            state: cx.new(|cx| ApiPlaygroundState::new(&request, window, cx)),
            history: Vec::new(),
        })
        .into()
    })
}

fn rail() -> Story {
    Story::new("Folding rail", "Folded", (860.0, 400.0), |_, cx| {
        still(cx, |_, _| {
            let list = || {
                let group = ExampleGroup::new(
                    "Counts",
                    [
                        Example::new("sum").label("Sum of the boxes").code("sum(boxes)"),
                        Example::new("late")
                            .label("Late responses")
                            .description("Those sent after the month ended."),
                    ],
                );
                ExampleList::new("examples", [group]).chosen(Some("late".into()))
            };
            let rail = |id: &'static str| {
                FoldingRail::new(id, "Examples")
                    .rail(list())
                    .child(Section::new("editor", "Editor").child(div().h(px(48.0)).child("sum(boxes)")))
            };
            page()
                .p_0()
                .child(rail("open"))
                .child(rail("folded").default_folded(true))
        })
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        playing("Built", (1000.0, 760.0))
            .act("answered", |s| {
                s.activate();
                s.click("Send");
            })
            .act("preset", |s| {
                s.activate();
                s.click("POST /responses");
            })
            .act("naming", |s| {
                s.activate();
                s.click("Add a parameter");
                s.type_text("o");
                s.keys("down");
            }),
        playing("On a phone", (390.0, 900.0)).phone().light_only(),
        rail(),
    ]
}
