//! What stands open on the file shown: its editors, and what is chosen beside them. It starts anew
//! with each file.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Bounds, Context, Entity, Pixels, Point, SharedString, Task, Window, prelude::*};
use serde_json::{Map, Value, json};
use sokkel_gpui::{
    CodeEditorEvent, CodeEditorState, CodeMark, InputEvent, InputState, Issue, IssueTone, MarkPlace, MarkTone,
    SchemaFormEvent, SchemaFormState, SharedDocument, json_schema_2020_12, schema_issues,
};
use sokkel_gpui_graph::{GraphControls, GraphEdgeRef};
use tidevann_shared::Frame;

use crate::app::Studio;
use crate::model::{FileKind, PipelineView, WorkFile};
use crate::pages::ResultRow;
use crate::pipeline::{Pipeline, holds_reference, kind_docs, pipeline_schema, read_pipeline};
use crate::pipeline_edit::{rename_step, set_step_fields, step_fields};
use crate::sql::run_query;

/// How long typing stops before a tried value is kept.
const KEEP_AFTER: Duration = Duration::from_millis(500);

pub struct Desk {
    pub id: String,
    pub doc: Entity<SharedDocument>,
    pub editor: Entity<CodeEditorState>,
    /// The editor in a window of its own over the page, while it is popped out.
    pub popped: Option<Entity<CodeEditorState>>,
    pub bench: Bench,
}

/// What stands beside the text of each kind of file.
pub enum Bench {
    Pipeline(Box<PipelineBench>),
    Schema(SchemaBench),
    Query(QueryBench),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphShows {
    Steps,
    Run,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Below {
    Step,
    Problems,
    Log,
}

/// Where a step picked from the picker goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Picking {
    After(SharedString),
    Between(GraphEdgeRef),
    /// A connection from a step let go on the ground.
    Drop {
        source: SharedString,
        at: Point<f32>,
    },
    /// The ground pressed with the right button.
    Here(Point<f32>),
    /// The add button, or the empty canvas's: after the step chosen, if one is.
    Button {
        after: Option<SharedString>,
        /// Where the button stands in the window.
        beside: Bounds<Pixels>,
    },
}

/// A sentence at the foot of the graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub words: SharedString,
    pub refusal: bool,
}

pub struct PipelineBench {
    pub graph: GraphShows,
    pub below: Below,
    pub selected: Option<SharedString>,
    pub controls: GraphControls,
    pub picking: Option<Picking>,
    pub said: Option<Said>,
    pub step: Option<StepForm>,
    read: (SharedString, Rc<Pipeline>),
}

/// The settings of the step chosen, held by the text: each change is written into it, and an edit of
/// the text is read back.
pub struct StepForm {
    pub step: SharedString,
    pub kind: String,
    pub id: Entity<InputState>,
    pub form: Entity<SchemaFormState>,
    /// The text the form last agreed with.
    agreed: SharedString,
}

pub struct SchemaBench {
    /// The value tried against the schema.
    pub tried: Entity<CodeEditorState>,
    pub below: SharedString,
    keeping: Option<Task<()>>,
    read: (SharedString, Option<Rc<Value>>),
}

pub enum Outcome {
    Done {
        columns: Vec<String>,
        rows: Rc<Vec<ResultRow>>,
        ms: f64,
    },
    Refused {
        message: SharedString,
        mark: CodeMark,
    },
}

pub struct QueryBench {
    pub outcome: Outcome,
    /// How often it ran: each result is a table of its own.
    pub ran: usize,
}

/// The schema a document holds, once it reads as a JSON object its own schema finds no error in.
fn read_schema(text: &str, cx: &App) -> Option<Rc<Value>> {
    let value: Value = serde_json::from_str(text).ok()?;
    if !value.is_object() {
        return None;
    }
    let issues = schema_issues(&json_schema_2020_12(), &value, cx);
    let valid = issues.iter().all(|issue| issue.tone != IssueTone::Critical);
    valid.then(|| Rc::new(value))
}

/// What a step of a kind is set with: its retries and timeout, and the settings its kind takes.
fn settings_schema(kind: &str) -> Value {
    let schema = pipeline_schema();
    let step = &schema["$defs"]["step"]["properties"];
    let titled = |value: &Value, title: &str| {
        let mut value = value.clone();
        value["title"] = title.into();
        value
    };
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "retries": titled(&step["retries"], "Retries"),
            "timeout": titled(&step["timeout"], "Timeout"),
            "with": titled(&schema["$defs"][kind], "Settings"),
        }
    })
}

impl PipelineBench {
    pub fn pipeline(&mut self, text: &SharedString) -> Rc<Pipeline> {
        if self.read.0 != *text {
            self.read = (text.clone(), Rc::new(read_pipeline(text)));
        }
        self.read.1.clone()
    }

    pub fn say(&mut self, words: impl Into<SharedString>, refusal: bool) {
        self.said = Some(Said {
            words: words.into(),
            refusal,
        });
    }
}

impl SchemaBench {
    pub fn schema(&mut self, text: &SharedString, cx: &App) -> Option<Rc<Value>> {
        if self.read.0 != *text {
            self.read = (text.clone(), read_schema(text, cx));
        }
        self.read.1.clone()
    }
}

/// What the checks found within each step's lines, by its id.
pub fn step_issues(pipeline: &Pipeline, problems: &[sokkel_gpui::CodeProblem]) -> HashMap<String, Vec<Issue>> {
    let mut found: HashMap<String, Vec<Issue>> = HashMap::new();
    for step in &pipeline.steps {
        let within = problems
            .iter()
            .filter(|problem| (step.from..step.to).contains(&problem.range.start));
        for problem in within {
            let issue = match problem.tone {
                MarkTone::Error => Issue::critical(problem.message.clone()),
                _ => Issue::warning(problem.message.clone()),
            };
            found.entry(step.id.clone()).or_default().push(issue);
        }
    }
    found
}

impl Studio {
    fn editor(doc: &Entity<SharedDocument>, window: &mut Window, cx: &mut Context<Self>) -> Entity<CodeEditorState> {
        let editor = cx.new(|cx| CodeEditorState::shared(doc, window, cx));
        cx.subscribe_in(&editor, window, |app, _, event, window, cx| match event {
            CodeEditorEvent::Run => app.run_shown(window, cx),
            CodeEditorEvent::Problems => cx.notify(),
            _ => {}
        })
        .detach();
        editor
    }

    /// Has the desk hold the file the address names.
    pub fn sit_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let file = self.file().cloned();
        if file.as_ref().map(|file| &file.id) == self.desk.as_ref().map(|desk| &desk.id) {
            return;
        }
        self.desk = file.and_then(|file| {
            let doc = self.doc(&file.id, cx)?;
            Some(Desk {
                editor: Self::editor(&doc, window, cx),
                popped: None,
                bench: self.bench(&file, &doc, window, cx),
                id: file.id,
                doc,
            })
        });
    }

    fn bench(
        &mut self,
        file: &WorkFile,
        doc: &Entity<SharedDocument>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Bench {
        let text = doc.read(cx).text();
        match file.kind {
            FileKind::Pipeline => Bench::Pipeline(Box::new(PipelineBench {
                graph: GraphShows::Steps,
                below: Below::Problems,
                selected: None,
                controls: GraphControls::new(cx),
                picking: None,
                said: None,
                step: None,
                read: (text.clone(), Rc::new(read_pipeline(&text))),
            })),
            FileKind::Schema => {
                let kept = self.backend.samples.get(&file.id);
                let kept = kept.cloned().unwrap_or_else(|| "{}\n".to_owned());
                let tried = cx.new(|cx| CodeEditorState::new(kept, window, cx));
                cx.subscribe(&tried, |app, tried, event, cx| match event {
                    CodeEditorEvent::Change => app.try_value(&tried, cx),
                    CodeEditorEvent::Problems => cx.notify(),
                    _ => {}
                })
                .detach();
                Bench::Schema(SchemaBench {
                    tried,
                    below: "value".into(),
                    keeping: None,
                    read: (text.clone(), read_schema(&text, cx)),
                })
            }
            // it runs once as it opens, so its rows are there to read
            FileKind::Query => Bench::Query(QueryBench {
                outcome: self.execute(&text, cx),
                ran: 0,
            }),
        }
    }

    /// Keeps the value tried, once typing stops.
    fn try_value(&mut self, tried: &Entity<CodeEditorState>, cx: &mut Context<Self>) {
        let text = tried.read(cx).text(cx).to_string();
        let Some(desk) = &mut self.desk else { return };
        let Bench::Schema(bench) = &mut desk.bench else {
            return;
        };
        let id = desk.id.clone();
        bench.keeping = Some(cx.spawn(async move |app, cx| {
            cx.background_executor().timer(KEEP_AFTER).await;
            app.update(cx, |app, cx| {
                app.backend.samples.insert(id, text);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn execute(&self, text: &str, cx: &App) -> Outcome {
        let clock = cx.background_executor();
        let (tables, started) = (self.tables(), clock.now());
        match run_query(text, &tables) {
            Ok(result) => Outcome::Done {
                columns: result.columns,
                rows: ResultRow::list(result.rows),
                ms: clock.now().duration_since(started).as_secs_f64() * 1000.0,
            },
            Err(error) => {
                let message = SharedString::from(error.message);
                let mark = match error.at {
                    Some((from, to)) => CodeMark::new(MarkPlace::Range(from..to.max(from + 1)), MarkTone::Error)
                        .message(message.clone()),
                    None => CodeMark::new(MarkPlace::Line(1), MarkTone::Error),
                };
                Outcome::Refused { message, mark }
            }
        }
    }

    pub fn pipeline_bench(&mut self) -> Option<&mut PipelineBench> {
        match &mut self.desk.as_mut()?.bench {
            Bench::Pipeline(bench) => Some(bench),
            _ => None,
        }
    }

    /// Runs what is shown: a query, or a pipeline that nothing stops.
    pub fn run_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(desk) = &self.desk else { return };
        let (id, text) = (desk.id.clone(), desk.doc.read(cx).text());
        match &desk.bench {
            Bench::Schema(_) => {}
            Bench::Query(_) => {
                let outcome = self.execute(&text, cx);
                if let Some(Bench::Query(bench)) = self.desk.as_mut().map(|desk| &mut desk.bench) {
                    bench.outcome = outcome;
                    bench.ran += 1;
                }
                cx.notify();
            }
            Bench::Pipeline(_) => {
                let problems = desk.editor.read(cx).problems();
                let wrong = problems.iter().any(|problem| problem.tone == MarkTone::Error);
                let going = self.backend.latest_of(&id).is_some_and(|run| run.is_going());
                if wrong || going || self.run(&id, window, cx).is_none() {
                    return;
                }
                if let Some(bench) = self.pipeline_bench() {
                    (bench.graph, bench.below) = (GraphShows::Run, Below::Log);
                }
            }
        }
    }

    pub fn pop_out(&mut self, out: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(desk) = &mut self.desk {
            desk.popped = out.then(|| Self::editor(&desk.doc, window, cx));
        }
        cx.notify();
    }

    /// Selects a place in the text and goes there.
    pub fn reveal(&mut self, place: &MarkPlace, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(desk) = &self.desk {
            desk.editor.update(cx, |editor, cx| editor.reveal(place, window, cx));
        }
    }

    /// Brings a step's first line into sight, the focus staying where it is.
    fn show_step(&mut self, step: &str, cx: &mut Context<Self>) {
        let Some(desk) = &mut self.desk else { return };
        let text = desk.doc.read(cx).text();
        let Bench::Pipeline(bench) = &mut desk.bench else {
            return;
        };
        let pipeline = bench.pipeline(&text);
        if let Some(step) = pipeline.steps.iter().find(|one| one.id == step) {
            let place = MarkPlace::Range(step.from..step.from);
            desk.editor.update(cx, |editor, cx| editor.show(&place, cx));
        }
    }

    /// Chooses a step on the graph, and shows it in the text beside it.
    pub fn choose(&mut self, step: Option<SharedString>, cx: &mut Context<Self>) {
        if let Some(bench) = self.pipeline_bench() {
            bench.selected = step.clone();
        }
        if let Some(step) = step.filter(|_| self.backend.prefs.pipeline_view != PipelineView::Graph) {
            self.show_step(&step, cx);
        }
        cx.notify();
    }

    /// Writes a pipeline anew, as one edit to undo.
    pub fn rewrite(&mut self, join: bool, cx: &mut Context<Self>, write: impl FnOnce(&str) -> String) {
        if let Some(desk) = &self.desk {
            desk.doc.update(cx, |doc, cx| {
                let text = write(&doc.text());
                doc.replace(&text, join, cx);
            });
        }
    }

    /// Has the settings under the graph follow the step chosen and the text it is written in.
    pub fn follow_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(desk) = &mut self.desk else { return };
        let text = desk.doc.read(cx).text();
        let Bench::Pipeline(bench) = &mut desk.bench else {
            return;
        };
        let pipeline = bench.pipeline(&text);
        let chosen = bench.selected.as_ref();
        let step = chosen.and_then(|id| pipeline.steps.iter().find(|step| step.id == id.as_ref()));
        let Some(step) = step.filter(|step| kind_docs(&step.kind).is_some()) else {
            bench.step = None;
            return;
        };
        let fields = |text: &str| Value::Object(step_fields(text, &step.id).unwrap_or_default());
        if let Some(held) = bench
            .step
            .as_mut()
            .filter(|held| held.step == step.id && held.kind == step.kind)
        {
            if held.agreed != text {
                held.agreed = text.clone();
                let value = fields(&text);
                if *held.form.read(cx).value() != value {
                    held.form.update(cx, |form, cx| form.set_value(value, cx));
                }
            }
            return;
        }
        let value = fields(&text);
        let form = cx.new(|cx| {
            SchemaFormState::new(settings_schema(&step.kind), cx)
                .default_value(value)
                .deferred(holds_reference)
                .default_submitted()
        });
        let held = SharedString::from(step.id.clone());
        let written = held.clone();
        cx.subscribe(&form, move |app, form, _: &SchemaFormEvent, cx| {
            let fields: Map<String, Value> = form.read(cx).value().as_object().cloned().unwrap_or_default();
            app.rewrite(true, cx, |text| set_step_fields(text, &written, &fields));
            let text = app.desk.as_ref().map(|desk| desk.doc.read(cx).text());
            if let Some((step, text)) = app.pipeline_bench().and_then(|bench| bench.step.as_mut()).zip(text) {
                step.agreed = text;
            }
        })
        .detach();
        let id = Frame::input(window, cx);
        id.update(cx, |id, cx| id.set_value(held.clone(), window, cx));
        cx.subscribe(&id, |app, _, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                app.take_step_name(cx);
            }
        })
        .detach();
        bench.step = Some(StepForm {
            step: held,
            kind: step.kind.clone(),
            id,
            form,
            agreed: text,
        });
    }

    /// Names the step chosen as its field says, everywhere it is named, unless the name is refused.
    fn take_step_name(&mut self, cx: &mut Context<Self>) {
        let Some(desk) = &mut self.desk else { return };
        let (file, text) = (desk.id.clone(), desk.doc.read(cx).text());
        let Bench::Pipeline(bench) = &mut desk.bench else {
            return;
        };
        let pipeline = bench.pipeline(&text);
        let Some(held) = &bench.step else { return };
        let (from, to) = (held.step.clone(), held.id.read(cx).value());
        if from == to || crate::pages::step_name_refusal(&pipeline, &from, &to).is_some() {
            return;
        }
        bench.selected = Some(to.clone());
        self.rewrite(false, cx, |text| rename_step(text, &from, &to));
        // its place on the graph goes with it
        if let Some(places) = self.backend.layouts.get_mut(&file)
            && let Some(at) = places.remove(from.as_ref())
        {
            places.insert(to.to_string(), at);
        }
        cx.notify();
    }
}
