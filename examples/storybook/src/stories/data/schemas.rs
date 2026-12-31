//! JSON Schemas as lists of fields, and the input and output of a step.

use std::rc::Rc;

use gpui::{App, div, prelude::*, px};
use serde_json::{Value, json};
use sokkel_gpui::{Chip, IOCard, IOSide, MenuItem, SchemaView, Section, col};

use crate::{Story, still};

fn job() -> Value {
    json!({
        "type": "object",
        "required": ["code", "schedule"],
        "additionalProperties": false,
        "properties": {
            "code": {
                "type": "string", "description": "How the job is addressed.",
                "pattern": "^[a-z][a-z0-9-]*$", "maxLength": 64
            },
            "schedule": { "type": "string", "description": "When it runs, as a cron expression." },
            "timeout": {
                "type": "integer", "description": "Seconds before a run is stopped.",
                "minimum": 1, "maximum": 3600, "default": 300
            },
            "retries": { "type": "integer", "minimum": 0, "maximum": 5, "default": 2 },
            "notify": {
                "type": "string", "description": "Who hears about a failure.",
                "enum": ["owner", "project", "nobody"], "default": "owner"
            },
            "endpoint": {
                "type": ["string", "null"], "format": "uri", "description": "Where the results are sent."
            },
            "legacy_mode": {
                "type": "boolean", "deprecated": true, "description": "Kept for old jobs; use the new runner."
            }
        }
    })
}

fn order() -> Value {
    json!({
        "type": "object",
        "required": ["id", "customer", "lines"],
        "$defs": { "Address": {
            "type": "object",
            "required": ["city", "country"],
            "properties": {
                "street": { "type": "string" },
                "city": { "type": "string" },
                "country": {
                    "type": "string", "description": "Two letters, ISO 3166.", "minLength": 2, "maxLength": 2
                }
            }
        } },
        "properties": {
            "id": { "type": "string", "readOnly": true, "description": "Assigned when the order is created." },
            "customer": {
                "type": "object",
                "required": ["email"],
                "properties": {
                    "email": { "type": "string", "format": "email" },
                    "name": { "type": "string" },
                    "ship_to": { "$ref": "#/$defs/Address" }
                }
            },
            "lines": {
                "type": "array",
                "minItems": 1,
                "description": "What was ordered.",
                "items": {
                    "type": "object",
                    "required": ["sku", "quantity"],
                    "properties": {
                        "sku": { "type": "string" },
                        "quantity": { "type": "integer", "minimum": 1 },
                        "amount": {
                            "type": "string", "pattern": "^[0-9]+[.][0-9]{2}$",
                            "description": "Price per unit, written like 12.50."
                        }
                    }
                }
            },
            "currency": { "type": "string", "const": "EUR" }
        }
    })
}

/// A step that starts others of its kind, a schema with no fields, and values too long to show.
fn hard() -> Value {
    json!({
        "$ref": "#/$defs/Step",
        "$defs": { "Step": { "type": "object", "properties": {
            "code": { "type": "string", "default": "a-very-long-code-".repeat(30) },
            "zone": { "enum": (0..120).map(|nth| format!("zone-{nth}")).collect::<Vec<_>>() },
            "then": { "type": "array", "items": { "$ref": "#/$defs/Step" } },
            "options": { "type": "object", "properties": {} }
        } } }
    })
}

fn section(title: &'static str, schema: Value, open: usize) -> impl Fn() -> Section {
    let schema = Rc::new(schema);
    move || {
        let view = SchemaView::new("fields", schema.clone()).open(open);
        Section::new("schema", title)
            .flush()
            .child(div().px(px(12.0)).child(view))
    }
}

fn takes() -> Value {
    json!({
        "type": "object",
        "required": ["rows"],
        "properties": {
            "rows": {
                "type": "array", "description": "The rows read by the step before.",
                "items": { "$ref": "#/$defs/Order" }
            },
            "strict": {
                "type": "boolean", "default": false,
                "description": "Fail on the first bad row instead of collecting them."
            }
        },
        "$defs": { "Order": {
            "type": "object",
            "required": ["sku", "amount"],
            "properties": {
                "sku": { "type": "string" },
                "amount": { "type": "string", "pattern": "^[0-9]+[.][0-9]{2}$" }
            }
        } }
    })
}

fn gives() -> Value {
    json!({
        "type": "object",
        "required": ["accepted", "rejected"],
        "properties": {
            "accepted": { "type": "integer", "minimum": 0, "description": "Rows that passed." },
            "rejected": {
                "type": "array", "description": "Rows that failed, with why.",
                "items": {
                    "type": "object",
                    "required": ["row", "field", "problem"],
                    "properties": {
                        "row": { "type": "integer" },
                        "field": { "type": "string" },
                        "problem": { "type": "string" }
                    }
                }
            }
        }
    })
}

fn cards(input: IOSide, output: IOSide, sent: IOSide, cx: &App) -> gpui::Div {
    let step = IOCard::new("validate")
        .title("Validate orders")
        .code("validate")
        .description("Checks each order row against the rules and splits them into accepted and rejected.")
        .status(
            Chip::status("state", "failed", cx)
                .no_dot()
                .label("failed in the last run"),
        )
        .menu([
            MenuItem::action("Open the step", |_, _, _| {}).into(),
            MenuItem::action("Copy the schemas", |_, _, _| {}).into(),
        ])
        .input(input)
        .output(output);
    let digest = IOCard::new("digest")
        .code("send-digest")
        .description("Takes nothing and sends the weekly digest.")
        .output(sent);
    col().w_full().gap(px(24.0)).child(step).child(digest)
}

fn steps(cx: &mut App) -> gpui::AnyView {
    let input = IOSide::new(takes()).example(&json!({
        "rows": [{ "sku": "A-20431", "amount": "12.50" }], "strict": false
    }));
    let output = IOSide::new(gives()).example(&json!({
        "accepted": 2147, "rejected": [{ "row": 112, "field": "amount", "problem": "not a number" }]
    }));
    let sent = IOSide::new(json!({ "type": "object", "properties": {
        "sent": { "type": "integer", "description": "How many emails went out." }
    } }));
    still(cx, move |_, cx| cards(input.clone(), output.clone(), sent.clone(), cx))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Schema view", "Settings", (720.0, 590.0), |_, cx| {
            let view = section("Job settings", job(), 1);
            still(cx, move |_, _| view())
        }),
        Story::new("Schema view", "Nested", (720.0, 780.0), |_, cx| {
            let view = section("Order", order(), 2);
            still(cx, move |_, _| view())
        })
        .act("closed", |s| s.keys("tab tab space")),
        Story::new("Schema view", "Nested phone", (390.0, 830.0), |_, cx| {
            let view = section("Order", order(), 2);
            still(cx, move |_, _| view())
        })
        .light_only()
        .phone(),
        Story::new("Schema view", "Hard schemas", (560.0, 800.0), |_, cx| {
            let view = section("Step", hard(), 9);
            still(cx, move |_, _| view())
        })
        .light_only(),
        Story::new("Input and output card", "Steps", (900.0, 740.0), |_, cx| steps(cx))
            .act("example", |s| s.click("Example"))
            .act("menu", |s| s.click("More actions")),
        Story::new("Input and output card", "Steps phone", (390.0, 1276.0), |_, cx| {
            steps(cx)
        })
        .light_only()
        .phone(),
    ]
}
