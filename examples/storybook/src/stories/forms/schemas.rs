use std::time::Duration;

use gpui::{AnyView, App, Context, Entity, Render, SharedString, Window, point, prelude::*, px};
use serde_json::{Value, json};
use sokkel_gpui::{
    Button, Issue, Reference, SchemaField, SchemaFieldParts, SchemaForm, SchemaFormLayout, SchemaFormState,
    SchemaIssueCount, SearchSource, col, icons, row, scroll_area, scroll_state, tokens,
};

use crate::{Story, page};

/// The light in the harbor's lighthouse: a widget for each of its fields.
fn beam() -> Value {
    json!({
        "type": "object",
        "properties": {
            "position": {
                "type": "array", "title": "Position", "items": {"type": "number"}, "minItems": 3, "maxItems": 3
            },
            "color": {
                "type": "string", "title": "Color", "format": "color", "x-alpha": true,
                "description": "The beam\u{2019}s color and how much it shows"
            },
            "intensity": {
                "type": "number", "title": "Intensity", "minimum": 0, "maximum": 8, "multipleOf": 0.1,
                "x-widget": "slider"
            },
            "range": {
                "type": "number", "title": "Range", "minimum": 0, "maximum": 500,
                "description": "How far the beam reaches, in meters"
            },
            "cookie": {"type": "string", "title": "Cookie", "x-widget": "reference", "x-accept": "texture"},
            "flicker": {"type": "boolean", "title": "Flicker"}
        }
    })
}

fn beam_value() -> Value {
    json!({
        "position": [12.4, 0, -3.75], "color": "#ffd166cc", "intensity": 2.4, "range": 140, "cookie": "beam_cookie"
    })
}

fn lighthouse() -> Value {
    let vector =
        |title| json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "title": title});
    json!({
        "type": "object",
        "required": ["name"],
        "properties": {
            "name": {"type": "string", "title": "Name", "minLength": 1, "description": "How the scene lists it"},
            "layer": {"enum": ["ground", "water", "sky"], "default": "ground"},
            "transform": {
                "type": "object",
                "title": "Transform",
                "properties": {"position": vector("Position"), "scale": vector("Scale")}
            },
            "look": {
                "type": "object",
                "title": "Look",
                "properties": {
                    "color": {"type": "string", "title": "Color", "format": "color", "pattern": "^#[0-9a-fA-F]{6}$"},
                    "built": {"type": "string", "title": "Built", "format": "date"},
                    "visible": {"type": "boolean", "title": "Visible"}
                }
            },
            "behavior": {
                "type": "object",
                "title": "Script",
                "properties": {
                    "script": {"type": "string", "title": "Script", "x-widget": "reference", "x-accept": "script"},
                    "tags": {"type": "array", "title": "Tags", "items": {"type": "string"}}
                }
            }
        }
    })
}

fn lighthouse_value() -> Value {
    json!({
        "name": "Lighthouse",
        "transform": {"position": [12.4, 0, -3.75], "scale": [1, 1, 1]},
        "look": {"color": "#d94f30", "built": "1911-06-04", "visible": true},
        "behavior": {"script": "beam", "tags": ["landmark", "lit"]}
    })
}

/// A job as it is set up, with every kind of field that keeps a block of its own.
fn job() -> Value {
    json!({
        "type": "object",
        "required": ["name", "queue", "owner"],
        "properties": {
            "name": {
                "type": "string", "title": "Name", "pattern": "^[a-z][a-z0-9-]*$", "description": "Lowercase words, dashes between"
            },
            "queue": {"enum": ["express", "bulk", "normal"], "title": "Queue"},
            "owner": {"type": "string", "title": "Owner", "format": "email"},
            "timeout": {"type": "string", "title": "Timeout", "default": "30s", "pattern": "^[0-9]+[smh]$"},
            "retries": {"type": "integer", "title": "Retries", "minimum": 0, "maximum": 5, "default": 3},
            "token": {"type": "string", "title": "Harbor token", "writeOnly": true},
            "paused": {
                "type": "boolean", "title": "Paused", "default": false, "description": "Nothing starts until it is let go"
            },
            "notes": {"type": "string", "title": "Notes", "maxLength": 2000},
            "schedule": {
                "type": "object",
                "title": "Schedule",
                "description": "When it runs by itself",
                "required": ["from"],
                "properties": {
                    "from": {"type": "string", "title": "From", "format": "date"},
                    "every": {"type": ["integer", "string"], "title": "Every", "default": "1d"}
                }
            },
            "days": {
                "type": "array", "title": "Days", "uniqueItems": true, "items": {"enum": ["mon", "tue", "wed", "thu", "fri"]}
            },
            "hosts": {
                "type": "array", "title": "Hosts", "description": "Tried in this order",
                "items": {"type": "string", "minLength": 1}
            },
            "steps": {
                "type": "array",
                "title": "Steps",
                "minItems": 1,
                "items": {
                    "type": "object",
                    "required": ["run"],
                    "properties": {
                        "run": {"type": "string", "title": "Run", "minLength": 1},
                        "limit": {"type": "integer", "title": "Limit", "minimum": 1}
                    }
                }
            },
            "labels": {"type": "object", "title": "Labels", "additionalProperties": {"type": "string"}},
            "extra": {"title": "Extra"}
        }
    })
}

fn job_value() -> Value {
    json!({
        "name": "nightly-export",
        "queue": "bulk",
        "owner": "ada@tidevann.example",
        "schedule": {"from": "2026-07-01"},
        "days": ["mon", "thu"],
        "hosts": ["harbor", "juniper", "larkspur"],
        "steps": [{"run": "export --all", "limit": 4}, {"run": "upload"}],
        "labels": {"team": "ledger", "region": "north"},
        "extra": {"notify": ["grace", "linus"]}
    })
}

/// The same job with something wrong in every kind of field.
fn job_wrong() -> Value {
    json!({
        "name": "Nightly Export",
        "owner": "ada",
        "timeout": "30",
        "retries": 9,
        "schedule": {},
        "days": ["mon", "mon"],
        "hosts": ["harbor", "", "larkspur"],
        "steps": [{"run": "", "limit": 0}],
        "labels": {"team": "ledger"}
    })
}

/// A small job for the options: what applies unset, and fields folded away.
fn options() -> Value {
    json!({
        "type": "object",
        "required": ["name"],
        "properties": {
            "name": {"type": "string", "description": "Lowercase words, dashes between"},
            "queue": {"enum": ["express", "bulk", "normal"], "default": "normal", "title": "Queue"},
            "retries": {"type": "integer", "title": "Retries", "maximum": 5, "default": 3},
            "timeout_s": {"type": "integer", "title": "Timeout"},
            "sync": {"type": "boolean", "title": "Sync", "default": true},
            "id": {"type": "string", "title": "Job", "readOnly": true, "default": "job-0142"}
        }
    })
}

#[derive(Clone, Copy, Default)]
struct Look {
    width: f32,
    inline: bool,
    fold: bool,
    fallbacks: bool,
    word: bool,
    own: bool,
}

struct Page {
    forms: Vec<Entity<SchemaFormState>>,
    look: Look,
}

fn references() -> SearchSource<Reference> {
    let texture = |id: &'static str| Reference::new(id, id).kind("texture").icon(icons::IMAGE);
    let script = |id: &'static str, name: &'static str| Reference::new(id, name).kind("script").icon(icons::CODE);
    SearchSource::held([
        texture("beam_cookie"),
        texture("ripple"),
        script("beam", "beam.lua"),
        script("tide", "tide.lua"),
    ])
}

/// The app's own control for the job's owner: a person picked by a press.
fn person(field: &SchemaField) -> Option<SchemaFieldParts> {
    (field.at == "/name").then(|| {
        let set = field.set.clone();
        let words = match field.value.as_ref().and_then(Value::as_str) {
            Some(name) => SharedString::from(name.to_owned()),
            None => "Make one up".into(),
        };
        let button = Button::new("own", words)
            .icon(icons::SPARKLES)
            .on_click(move |_, window, cx| set(Some("sync-inventory".into()), window, cx));
        SchemaFieldParts::new(row().child(button)).note("ours")
    })
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let look = self.look;
        page().children(self.forms.iter().map(|form| {
            let mut fields = SchemaForm::new(form).references(references());
            if look.inline {
                fields = fields.layout(SchemaFormLayout::Inline);
            }
            if look.fold {
                fields = fields.fold();
            }
            if look.fallbacks {
                fields = fields.fallbacks();
            }
            if look.word {
                fields = fields.required_mark(sokkel_gpui::RequiredMark::Word);
            }
            if look.own {
                fields = fields.field(|field, _, _| person(field));
            }
            col().w(px(look.width)).max_w_full().child(fields)
        }))
    }
}

fn form(schema: Value, value: Value, cx: &mut App) -> Entity<SchemaFormState> {
    cx.new(|cx| SchemaFormState::new(schema, cx).default_value(value))
}

fn story(forms: impl IntoIterator<Item = Entity<SchemaFormState>>, look: Look, cx: &mut App) -> AnyView {
    let forms = forms.into_iter().collect();
    cx.new(|_| Page { forms, look }).into()
}

/// A form in a dialog's shape: it scrolls, its footer counts the issues and sends it.
struct Sent {
    form: Entity<SchemaFormState>,
}

impl Render for Sent {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scroll = scroll_state("fields", window, cx);
        let border = tokens(window, cx).color("border");
        let (form, fields) = (self.form.clone(), SchemaForm::new(&self.form).scrolls_in(&scroll));
        col()
            .size_full()
            .child(
                scroll_area("fields", window, cx, |area| {
                    area.child(gpui::div().p(px(24.0)).child(fields))
                })
                .flex_1()
                .min_h_0(),
            )
            .child(
                row()
                    .flex_none()
                    .gap(px(12.0))
                    .px(px(24.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(border)
                    .child(SchemaIssueCount::new(&self.form))
                    .child(
                        gpui::div()
                            .ml_auto()
                            .child(Button::new("send", "Create job").on_click(move |_, _, cx| {
                                form.update(cx, |form, cx| form.submit(cx));
                            })),
                    ),
            )
    }
}

const GRID: Look = Look {
    width: 672.0,
    inline: false,
    fold: false,
    fallbacks: false,
    word: false,
    own: false,
};

const INLINE: Look = Look {
    width: 320.0,
    inline: true,
    ..GRID
};

/// Refused by a server where no control has a mark of its own.
fn refused(form: &Entity<SchemaFormState>, cx: &mut App) {
    form.update(cx, |form, cx| {
        form.refuse(
            [
                ("/position", Issue::critical("Outside the harbor")),
                ("/intensity", Issue::warning("Brighter than the pier\u{2019}s")),
                ("/cookie", Issue::critical("No longer there")),
                ("/range", Issue::warning("Reaches the airfield")),
                ("/color", Issue::critical("Too close to a buoy\u{2019}s red")),
                ("/flicker", Issue::warning("Tiring to look at")),
            ],
            cx,
        )
    });
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Schema form", "Widgets", (720.0, 320.0), |_, cx| {
            let beam = form(beam(), beam_value(), cx);
            story([beam], GRID, cx)
        }),
        Story::new("Schema form", "Widgets refused", (720.0, 320.0), |_, cx| {
            let beam = form(beam(), beam_value(), cx);
            refused(&beam, cx);
            story([beam], GRID, cx)
        })
        .light_only()
        .act("reached", |s| s.keys("tab tab tab tab space")),
        Story::new("Schema form", "Inspector", (368.0, 740.0), |_, cx| {
            let house = form(lighthouse(), lighthouse_value(), cx);
            let beam = form(beam(), beam_value(), cx);
            story([house, beam], INLINE, cx)
        })
        .act("explained", |s| {
            s.move_to(point(px(40.0), px(42.0)));
            s.advance(Duration::from_secs(1));
        })
        .act("folded", |s| s.click("Look"))
        .act("added", |s| s.click("Add")),
        Story::new("Schema form", "Inspector refused", (368.0, 260.0), |_, cx| {
            let beam = form(beam(), beam_value(), cx);
            refused(&beam, cx);
            story([beam], INLINE, cx)
        })
        .light_only(),
        Story::new("Schema form", "Job", (720.0, 1720.0), |_, cx| {
            let job = form(job(), job_value(), cx);
            story([job], GRID, cx)
        })
        .act("edited", |s| {
            s.activate();
            s.click("Remove: Item 1");
            s.click("mon");
            s.click("Paused");
            s.click("Labels key 2");
            s.keys("cmd-a");
            s.type_text("team");
            s.click("Every");
            s.type_text("12");
            s.click("Extra");
            s.type_text("{");
            s.click("Notes");
        }),
        Story::new("Schema form", "Job submitted", (720.0, 1510.0), |_, cx| {
            let job = form(job(), job_wrong(), cx);
            job.update(cx, |job, cx| job.submit(cx));
            story([job], GRID, cx)
        }),
        Story::new("Schema form", "Sent", (640.0, 420.0), |_, cx| {
            let job = form(job(), job_wrong(), cx);
            cx.new(|_| Sent { form: job }).into()
        })
        .act("submitted", |s| s.click("Create job"))
        .act("left", |s| {
            s.activate();
            s.click("Owner");
            s.keys("tab");
        })
        .act("fix", |s| {
            s.click("Create job");
            s.click("Must be at most 5");
        })
        .act("fixed", |s| {
            s.click("Create job");
            s.click("Must be at most 5");
            s.click("Use 5");
        })
        .act("counted", |s| {
            s.click("Create job");
            s.click("10 errors");
        })
        .act("gone to", |s| {
            s.click("Create job");
            s.click("1: Enter a value");
        }),
        Story::new("Schema form", "Options", (720.0, 780.0), |_, cx| {
            let look = Look {
                fallbacks: true,
                word: true,
                ..GRID
            };
            let plain = form(options(), json!({}), cx);
            let folded = form(options(), json!({"name": "nightly-export", "retries": 2}), cx);
            let own = form(options(), json!({}), cx);
            cx.new(|cx| Trio {
                pages: [
                    story([plain], look, cx),
                    story([folded], Look { fold: true, ..GRID }, cx),
                    story(
                        [own],
                        Look {
                            own: true,
                            fold: true,
                            ..GRID
                        },
                        cx,
                    ),
                ],
            })
            .into()
        })
        .light_only(),
        Story::new("Schema form", "Unchecked", (720.0, 250.0), |_, cx| {
            let schema = json!({
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": {"title": "Name", "type": "string", "pattern": "^(?!tmp-)[a-z][a-z0-9-]*$"},
                    "schedule": {"title": "Schedule", "type": "string"}
                }
            });
            let unchecked = form(schema, json!({"name": "nightly-export"}), cx);
            story([unchecked], GRID, cx)
        })
        .light_only(),
        Story::new("Schema form", "Phone", (390.0, 1960.0), |_, cx| {
            let job = form(job(), job_wrong(), cx);
            job.update(cx, |job, cx| job.submit(cx));
            story([job], GRID, cx)
        })
        .light_only()
        .phone(),
    ]
}

/// The options one over the other.
struct Trio {
    pages: [AnyView; 3],
}

impl Render for Trio {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        col().children(self.pages.iter().map(|page| gpui::div().w_full().child(page.clone())))
    }
}
