//! The one program on the simulated server, after the web's `data/program.ts`: an event
//! program for inspecting water points, its form's fields with the rule variables that read them,
//! and the engine that runs its program rules on the form as it is filled: hiding fields,
//! assigning values, and showing warnings, errors and text.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use tidevann_shared::order::locale_compare;

use super::check::{CheckContext, check};
use super::evaluate::{Value, evaluate};
use super::expression::{ItemKind, Language};
use super::metadata::{TODAY, constant, constants, uid};
use super::versions::Version;
use crate::js::{number_to_string, round, trim};

pub struct Program {
    pub id: String,
    pub name: &'static str,
    pub stage: &'static str,
}

pub fn program() -> &'static Program {
    static PROGRAM: OnceLock<Program> = OnceLock::new();
    PROGRAM.get_or_init(|| Program {
        id: uid("pr:WATER_POINT"),
        name: "Water point inspection",
        stage: "Inspection",
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    Option,
    Boolean,
    Number,
    Text,
    Date,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FieldOption {
    pub value: &'static str,
    pub label: &'static str,
}

/// A field of the program's form.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProgramField {
    /// The program rule variable that reads the field, as a rule writes it in `#{}`.
    pub variable: &'static str,
    pub label: &'static str,
    #[serde(rename = "type")]
    pub kind: FieldType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<FieldOption>>,
    /// Whether the field takes what a rule assigns rather than what is typed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub assigned: bool,
}

const fn field(variable: &'static str, label: &'static str, kind: FieldType) -> ProgramField {
    ProgramField {
        variable,
        label,
        kind,
        options: None,
        assigned: false,
    }
}

pub fn fields() -> &'static [ProgramField] {
    static FIELDS: OnceLock<Vec<ProgramField>> = OnceLock::new();
    FIELDS.get_or_init(|| {
        let option = |value, label| FieldOption { value, label };
        vec![
            ProgramField {
                options: Some(vec![
                    option("well", "Well"),
                    option("tap", "Tap"),
                    option("river", "River"),
                    option("rain tank", "Rain tank"),
                ]),
                ..field("water source", "Water source", FieldType::Option)
            },
            field("treated", "Water treated", FieldType::Boolean),
            field("reason not treated", "Reason not treated", FieldType::Text),
            field("samples taken", "Samples taken", FieldType::Number),
            field("samples failed", "Samples failed", FieldType::Number),
            ProgramField {
                assigned: true,
                ..field("risk score", "Risk score", FieldType::Number)
            },
            field("follow-up date", "Follow-up date", FieldType::Date),
        ]
    })
}

pub fn field_named(variable: &str) -> Option<&'static ProgramField> {
    fields().iter().find(|one| one.variable == variable)
}

/// The `V{}` variables the form gives a rule: the inspection's date and today.
const EVALUATED_VARIABLES: [&str; 2] = ["event_date", "current_date"];

/// What the program's rules may name, on a server of that version.
pub fn rule_context(version: Version) -> CheckContext {
    CheckContext {
        version,
        variables: fields().iter().map(|one| one.variable).collect(),
        evaluated_variables: EVALUATED_VARIABLES.to_vec(),
        indicators: Vec::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ActionType {
    HideField,
    ShowWarning,
    ShowError,
    Assign,
    DisplayText,
}

/// What an action shows and asks for: its label, and whether it names a field, takes data and
/// takes a message.
pub struct ActionShape {
    pub label: &'static str,
    pub field: bool,
    pub data: bool,
    pub content: bool,
}

pub const ACTION_TYPES: [ActionType; 5] = [
    ActionType::HideField,
    ActionType::ShowWarning,
    ActionType::ShowError,
    ActionType::Assign,
    ActionType::DisplayText,
];

impl ActionType {
    pub fn key(self) -> &'static str {
        match self {
            ActionType::HideField => "HIDEFIELD",
            ActionType::ShowWarning => "SHOWWARNING",
            ActionType::ShowError => "SHOWERROR",
            ActionType::Assign => "ASSIGN",
            ActionType::DisplayText => "DISPLAYTEXT",
        }
    }

    pub fn shape(self) -> ActionShape {
        let (label, field, data, content) = match self {
            ActionType::HideField => ("Hide field", true, false, false),
            ActionType::ShowWarning => ("Show warning", true, true, true),
            ActionType::ShowError => ("Show error", true, true, true),
            ActionType::Assign => ("Assign value", true, true, false),
            ActionType::DisplayText => ("Display text", false, true, true),
        };
        ActionShape {
            label,
            field,
            data,
            content,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleAction {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: ActionType,
    /// The field the action is about, by its variable.
    pub field: String,
    pub content: String,
    /// An expression whose value is assigned, or written after the content.
    pub data: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgramRule {
    pub id: String,
    pub name: String,
    pub description: String,
    pub priority: f64,
    pub condition: String,
    pub actions: Vec<RuleAction>,
}

/// A new action, under a key no other has.
pub fn new_action(kind: ActionType, key: String) -> RuleAction {
    RuleAction {
        key,
        kind,
        field: fields()[0].variable.to_owned(),
        content: String::new(),
        data: String::new(),
    }
}

fn action(kind: ActionType, field: &str, content: &str, data: &str) -> RuleAction {
    RuleAction {
        key: uid(&format!("act:{}:{field}:{content}:{data}", kind.key())),
        kind,
        field: field.to_owned(),
        content: content.to_owned(),
        data: data.to_owned(),
    }
}

fn rule(
    code: &str,
    name: &str,
    description: &str,
    priority: f64,
    condition: &str,
    actions: Vec<RuleAction>,
) -> ProgramRule {
    ProgramRule {
        id: uid(&format!("prr:{code}")),
        name: name.to_owned(),
        description: description.to_owned(),
        priority,
        condition: condition.to_owned(),
        actions,
    }
}

/// The program's rules the demo starts with.
pub fn rule_seed() -> Vec<ProgramRule> {
    let samples = &constants()[1].id;
    vec![
        rule(
            "REASON",
            "Reason only when untreated",
            "Asks why the water was not treated, once it is known that it was not.",
            1.0,
            "!d2:hasValue(#{treated}) || #{treated}",
            vec![action(ActionType::HideField, "reason not treated", "", "")],
        ),
        rule(
            "RISK",
            "Risk score",
            "Scores the water point from its source, its treatment and the samples that failed.",
            2.0,
            "true",
            vec![action(
                ActionType::Assign,
                "risk score",
                "",
                "if(#{water source} == 'river', 3, if(#{water source} == 'well', 2, 1))\n  + if(d2:hasValue(#{treated}) && !#{treated}, 2, 0)\n  + d2:zing(#{samples failed})",
            )],
        ),
        rule(
            "FAILED",
            "Failed within taken",
            "No more samples can fail than were taken.",
            3.0,
            "d2:hasValue(#{samples failed}) && #{samples failed} > #{samples taken}",
            vec![action(
                ActionType::ShowError,
                "samples failed",
                "More samples failed than were taken.",
                "",
            )],
        ),
        rule(
            "RIVER",
            "Untreated river water",
            "Warns when river water is drunk untreated.",
            4.0,
            "#{water source} == 'river'\n  && d2:hasValue(#{treated}) && !#{treated}",
            vec![action(
                ActionType::ShowWarning,
                "treated",
                "River water should be treated before it is drunk.",
                "",
            )],
        ),
        rule(
            "FOLLOW_UP",
            "Follow-up when at risk",
            "Asks for a follow-up date only for a water point whose risk score is 4 or more.",
            5.0,
            "#{risk score} < 4",
            vec![action(ActionType::HideField, "follow-up date", "", "")],
        ),
        rule(
            "FOLLOW_UP_SOON",
            "Follow-up within a month",
            "Warns when the follow-up is set more than 30 days after the inspection.",
            6.0,
            "d2:hasValue(#{follow-up date})\n  && d2:daysBetween(V{event_date}, #{follow-up date}) > 30",
            vec![action(
                ActionType::ShowWarning,
                "follow-up date",
                "The follow-up is more than 30 days after the inspection: ",
                "d2:concatenate(d2:daysBetween(V{event_date}, #{follow-up date}), ' days')",
            )],
        ),
        rule(
            "SAMPLES",
            "Samples short of target",
            "Says when fewer samples were taken than each site should take.",
            7.0,
            &format!("d2:hasValue(#{{samples taken}}) && #{{samples taken}} < C{{{samples}}}"),
            vec![action(
                ActionType::DisplayText,
                "",
                "Samples asked of each site: ",
                &format!("C{{{samples}}}"),
            )],
        ),
    ]
}

/// What an action did on the form.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Effect {
    pub rule: String,
    #[serde(rename = "type")]
    pub kind: ActionType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub text: String,
}

/// A rule that could not run, with why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Broken {
    pub rule: String,
    pub message: String,
}

/// The form's values by rule variable, in the order each was first set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormValues(pub Vec<(String, Value)>);

impl FormValues {
    pub fn get(&self, variable: &str) -> &Value {
        let found = self.0.iter().find(|(one, _)| one == variable);
        found.map_or(&Value::Null, |(_, value)| value)
    }

    pub fn set(&mut self, variable: &str, value: Value) {
        match self.0.iter_mut().find(|(one, _)| one == variable) {
            Some(found) => found.1 = value,
            None => self.0.push((variable.to_owned(), value)),
        }
    }
}

/// What the rules did on the form: the fields hidden and the values assigned in the order each was
/// first, every effect, and the rules that could not run.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RuleRun {
    pub hidden: Vec<String>,
    pub assigned: FormValues,
    pub effects: Vec<Effect>,
    pub broken: Vec<Broken>,
}

/// The rules in the order they run: by priority, then by name.
pub fn ordered(rules: &[ProgramRule]) -> Vec<ProgramRule> {
    let mut ordered = rules.to_vec();
    ordered.sort_by(|a, b| {
        let by = a.priority.total_cmp(&b.priority);
        by.then_with(|| locale_compare(&a.name, &b.name, false))
    });
    ordered
}

/// The rules run on the form's values, assigned values taking the place of typed ones.
pub fn run_rules(rules: &[ProgramRule], values: &FormValues, event_date: &str, version: Version) -> RuleRun {
    let context = rule_context(version);
    let mut current = values.clone();
    let mut run = RuleRun::default();
    for rule in ordered(rules) {
        // what an expression gives on the form as it stands, or why it cannot run
        let worked = |source: &str, current: &FormValues, unread: &str| {
            let checked = check(source, Language::Rule, &context);
            match (&checked.tree, checked.first_error()) {
                (Some(tree), None) => {
                    let scope = |kind: ItemKind, body: &str, _: f64| form_item(current, event_date, kind, body);
                    Ok(evaluate(tree, &scope).value)
                }
                (_, why) => Err(Broken {
                    rule: rule.id.clone(),
                    message: why.unwrap_or(unread).to_owned(),
                }),
            }
        };
        match worked(&rule.condition, &current, "The condition cannot be read.") {
            Ok(value) if value.truthy() => {}
            Ok(_) => continue,
            Err(broken) => {
                run.broken.push(broken);
                continue;
            }
        }
        for one in &rule.actions {
            let shape = one.kind.shape();
            let mut data = Value::Null;
            if shape.data && !trim(&one.data).is_empty() {
                match worked(&one.data, &current, "An action\u{2019}s expression cannot be read.") {
                    Ok(value) => data = value,
                    Err(broken) => {
                        run.broken.push(broken);
                        continue;
                    }
                }
            }
            let text = match one.kind {
                ActionType::HideField => {
                    // a hidden field's value is cleared, so the rules after it read it as empty
                    current.set(&one.field, Value::Null);
                    if !run.hidden.contains(&one.field) {
                        run.hidden.push(one.field.clone());
                    }
                    "Hidden".to_owned()
                }
                ActionType::Assign => {
                    current.set(&one.field, data.clone());
                    run.assigned.set(&one.field, data.clone());
                    let set = if data == Value::Null {
                        "nothing".to_owned()
                    } else {
                        data.text()
                    };
                    format!("Set to {set}")
                }
                _ => {
                    let said = match &data {
                        Value::Number(number) => number_to_string(round(number * 100.0) / 100.0),
                        other => other.text(),
                    };
                    format!("{}{said}", one.content)
                }
            };
            run.effects.push(Effect {
                rule: rule.id.clone(),
                kind: one.kind,
                field: shape.field.then(|| one.field.clone()),
                text,
            });
        }
    }
    run
}

/// What an item reads on the form: a field by its rule variable, a constant, or the inspection's
/// date and today.
fn form_item(current: &FormValues, event_date: &str, kind: ItemKind, body: &str) -> Value {
    let body = trim(body);
    match kind {
        ItemKind::Hash | ItemKind::A => current.get(body).clone(),
        ItemKind::C => constant(body).map(|one| one.value).into(),
        ItemKind::V if body == "event_date" => Value::Text(event_date.to_owned()),
        ItemKind::V if body == "current_date" => Value::Text(TODAY.to_owned()),
        _ => Value::Null,
    }
}
