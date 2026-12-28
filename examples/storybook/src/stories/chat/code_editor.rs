use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyView, App, Entity, Modifiers, Window, point, prelude::*, px};
use serde_json::{Value, json};
use sokkel_gpui::{
    ActiveLine, CodeCompletion, CodeEditor, CodeEditorState, CodeLanguage, CodeMark, CodeSize, CodeVariant,
    CompletionKind, MarkPlace, MarkTone, col,
};

use crate::{Story, shelf, still};

const JSON: &str = r#"{
  "job": "nightly-export",
  "every": 24,
  "retries": "two",
  "steps": [
    { "id": "fetch", "from": "harbor" },
    { "id": "upload", "to": null }
  ],
  "owner": "ada"
}"#;

const YAML: &str = "job: sync-inventory
schedule: \"0 2 * * *\"  # every night
steps:
  - id: fetch
    with:
      source: harbor
      pages: 20
  - id: write
    retries: 2
on_failure: retry
";

fn schema() -> Rc<Value> {
    Rc::new(json!({
        "type": "object",
        "required": ["job", "steps"],
        "properties": {
            "job": { "type": "string", "description": "The name the job runs under." },
            "every": { "type": "integer", "minimum": 1, "description": "Hours between two runs." },
            "retries": { "type": "integer", "maximum": 5, "description": "How often a failed step is tried again." },
            "schedule": { "type": "string", "description": "When it runs, as cron has it." },
            "on_failure": { "enum": ["retry", "stop", "skip"], "description": "What a failed step does to the run." },
            "timeout": { "type": "integer", "description": "Minutes until a run is given up." },
            "steps": { "type": "array", "items": { "type": "object" } }
        },
        "additionalProperties": false
    }))
}

struct Page {
    states: Vec<Entity<CodeEditorState>>,
    draw: fn(&[Entity<CodeEditorState>], &mut Window, &mut App) -> gpui::Div,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        crate::page().child((self.draw)(&self.states, window, cx))
    }
}

fn page(
    texts: &[&'static str],
    draw: fn(&[Entity<CodeEditorState>], &mut Window, &mut App) -> gpui::Div,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let states = texts
        .iter()
        .map(|text| cx.new(|cx| CodeEditorState::new(*text, window, cx)))
        .collect();
    cx.new(|_| Page { states, draw }).into()
}

fn checked(window: &mut Window, cx: &mut App) -> AnyView {
    let draw = |states: &[Entity<CodeEditorState>], _: &mut Window, _: &mut App| {
        col().w(px(480.0)).child(
            CodeEditor::new(&states[0], "Job")
                .language(CodeLanguage::Json)
                .schema(schema())
                .marks(vec![
                    CodeMark::new(MarkPlace::Line(6), MarkTone::Info).message("Changed since the last run"),
                    CodeMark::new(MarkPlace::Path("/steps/1/to".into()), MarkTone::Warning)
                        .message("No place to upload to"),
                ])
                .folding(true)
                .search(true)
                .bracket_colors(true),
        )
    };
    page(&[JSON], draw, window, cx)
}

fn completing(window: &mut Window, cx: &mut App) -> AnyView {
    let draw = |states: &[Entity<CodeEditorState>], window: &mut Window, cx: &mut App| {
        col()
            .w(px(560.0))
            .h(px(520.0))
            .gap(px(12.0))
            .child(shelf("From a schema", window, cx))
            .child(
                CodeEditor::new(&states[0], "Pipeline")
                    .language(CodeLanguage::Yaml)
                    .schema(schema())
                    .indent_guides(true)
                    .folding(true),
            )
            .child(shelf("One line", window, cx))
            .child(
                CodeEditor::new(&states[1], "Filter")
                    .language(CodeLanguage::Jq)
                    .variant(CodeVariant::Line)
                    .completions([CodeCompletion::new("selected_runs")
                        .kind(CompletionKind::Variable)
                        .detail("array")
                        .info("The runs ticked in the table.")]),
            )
    };
    page(&[YAML, ".runs[] | "], draw, window, cx)
}

fn looks(window: &mut Window, cx: &mut App) -> AnyView {
    let draw = |states: &[Entity<CodeEditorState>], _: &mut Window, _: &mut App| {
        let notes: Rc<[CodeCompletion]> = Rc::new(["Harbor plan".into(), "Juniper".into()]);
        col()
            .w(px(448.0))
            .gap(px(12.0))
            .child(
                CodeEditor::new(&states[0], "Query")
                    .language(CodeLanguage::Sql)
                    .size(CodeSize::Sm)
                    .read_only(true),
            )
            .child(
                CodeEditor::new(&states[1], "Notes")
                    .language(CodeLanguage::Markdown)
                    .size(CodeSize::Lg)
                    .line_numbers(false)
                    .links(notes)
                    .wrap(true),
            )
            .child(
                CodeEditor::new(&states[2], "Script")
                    .language(CodeLanguage::Shell)
                    .active_line(ActiveLine::Always)
                    .invalid(true),
            )
            .child(
                CodeEditor::new(&states[3], "Template")
                    .language(CodeLanguage::Jinja)
                    .placeholder("Say what the mail says"),
            )
            .child(
                CodeEditor::new(&states[4], "Expression")
                    .variant(CodeVariant::Line)
                    .placeholder("state == \"failed\""),
            )
    };
    page(
        &[
            "select job, count(*)\nfrom runs\nwhere state = 'failed'\ngroup by job -- one each",
            "# Harbor\nThe export goes to [[Harbor plan]] and, once *that* holds, on to the **juniper** store.",
            "tidevann runs retry 4180",
            "",
            "",
        ],
        draw,
        window,
        cx,
    )
}

/// A long text gone to at a line far down.
fn far_down(window: &mut Window, cx: &mut App) -> AnyView {
    let text = (1..=200).map(|nth| format!("step-{nth}: done\n")).collect::<String>();
    let state = cx.new(|cx| CodeEditorState::new(text, window, cx));
    state.update(cx, |state, cx| state.show(&MarkPlace::Line(120), cx));
    still(cx, move |_, _| {
        let editor = CodeEditor::new(&state, "Steps").language(CodeLanguage::Yaml).fill();
        col().w(px(400.0)).h(px(240.0)).child(editor)
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Code", "Editor", (528.0, 400.0), checked)
            .act("problem", |s| {
                s.move_to(point(px(228.0), px(118.0)));
                s.advance(Duration::from_millis(400));
            })
            .act("key", |s| {
                s.move_to(point(px(140.0), px(70.0)));
                s.advance(Duration::from_millis(400));
            })
            .act("bracket", |s| {
                s.press_at(point(px(200.0), px(140.0)), 1);
                s.keys("end");
            })
            .act("folded", |s| {
                s.press_at(point(px(200.0), px(140.0)), 1);
                s.keys("cmd-.");
            })
            .act("line", |s| {
                s.press_at(point(px(200.0), px(140.0)), 1);
                s.keys("cmd-alt-g");
            })
            .act("find", |s| {
                s.press_at(point(px(200.0), px(140.0)), 1);
                s.keys("cmd-f");
                s.type_text("id");
                s.keys("enter");
            }),
        Story::new("Code", "Editor completion", (608.0, 568.0), completing)
            .act("key", |s| {
                s.click("Pipeline");
                s.keys("cmd-down");
                s.type_text("t");
            })
            .act("taken", |s| {
                s.click("Pipeline");
                s.keys("cmd-down");
                s.type_text("t");
                s.keys("enter");
                s.type_text("30");
            })
            .act("word", |s| {
                s.click("Filter");
                s.keys("cmd-right");
                s.type_text("sel");
                s.keys("down");
            }),
        Story::new("Code", "Editor looks", (496.0, 500.0), looks).act("link_held", |stage| {
            let note = stage.find("Notes").origin;
            let held = stage.update(|_, cx| Modifiers::secondary_key(cx));
            stage.move_with(note + point(px(220.0), px(30.0)), held);
        }),
        Story::new("Code", "Editor at a line", (440.0, 280.0), far_down).light_only(),
    ]
}
