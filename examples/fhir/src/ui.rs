//! What every page says the same way, after the web's `ui.tsx`: an instant and a day, a count with
//! its noun, what a resource is called and the state its chip shows, and the editors' settings.

use gpui::{App, ParentElement, SharedString};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sokkel_gpui::dates::{Zone, instant_ms, medium_day, on_clock};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{Cell, Chip, Day, StatusColor, StatusLook, row};

use crate::data::model::{concept_text, field, human_name, id_of, js_string, quantity_text, type_of};

/// The states resources and versions are in, in the app's words and colors.
pub fn statuses() -> [(&'static str, StatusLook); 18] {
    use StatusColor::{Critical, Good, Info, Neutral, Warning};
    let named = |state, label: &'static str, color| (state, StatusLook::new(label, color));
    let plain = |state, color| named(state, state, color);
    [
        plain("active", Good),
        plain("draft", Info),
        plain("retired", Neutral),
        plain("final", Good),
        plain("amended", Info),
        plain("preliminary", Info),
        plain("registered", Neutral),
        plain("cancelled", Neutral),
        plain("entered-in-error", Critical),
        plain("finished", Good),
        plain("planned", Info),
        plain("in-progress", Warning),
        plain("resolved", Neutral),
        plain("remission", Info),
        plain("inactive", Neutral),
        named("create", "created", Good),
        named("update", "updated", Info),
        named("delete", "deleted", Critical),
    ]
}

/// The chip of a state, in a table's cell.
pub fn state_cell(key: &str, state: Option<String>, cx: &App) -> Cell {
    match state {
        Some(state) => {
            let chip = Chip::status(SharedString::from(format!("state-{key}")), &state, cx);
            // as wide as its words, wherever the cell stands
            Cell::element(row().child(chip))
        }
        None => Cell::text(""),
    }
}

/// An ISO instant as a date and time on the zone's clock; the text itself when it is not one.
pub fn when(iso: &str, zone: &Zone) -> String {
    let at = match iso.len() {
        10 => instant_ms(&format!("{iso}T00:00Z")),
        _ => instant_ms(iso),
    };
    let Some(at) = at else {
        return iso.to_owned();
    };
    let (day, minutes) = on_clock(at, zone);
    let (hour, minute) = (minutes / 60, minutes % 60);
    let half = if hour < 12 { "AM" } else { "PM" };
    format!(
        "{}, {}:{minute:02} {half}",
        medium_day(day, "en-US"),
        (hour + 11) % 12 + 1
    )
}

/// A FHIR date (`2026`, `2026-03` or `2026-03-01`) or the day of a dateTime, as a date.
pub fn on_day(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let head = text.get(..10).unwrap_or(text);
    let full = match head.len() {
        4 => format!("{head}-01-01"),
        7 => format!("{head}-01"),
        _ => head.to_owned(),
    };
    Day::parse(&full).map_or_else(|| "Invalid Date".to_owned(), |day| medium_day(day, "en-US"))
}

/// A count with its noun.
pub fn count(value: usize, one: &str) -> String {
    let more = if one.ends_with("ch") { "es" } else { "s" };
    format!(
        "{} {one}{}",
        locale_number(value as f64),
        if value == 1 { "" } else { more }
    )
}

/// What a resource is called in a list or a title: a person's name, an observation's code and
/// value.
pub fn title_of(resource: &Value) -> String {
    let id = id_of(resource);
    let or_id = |text: String| if text.is_empty() { id.clone() } else { text };
    let get = |name: &str| field(resource, name).cloned().unwrap_or(Value::Null);
    match type_of(resource).as_str() {
        "Patient" | "Practitioner" => or_id(human_name(&get("name"))),
        "Organization" => match field(resource, "name") {
            Some(Value::String(name)) if !name.is_empty() => name.clone(),
            _ => id,
        },
        "Observation" => {
            let mut value = quantity_text(&get("valueQuantity"));
            if value.is_empty() {
                value = match field(resource, "valueString") {
                    Some(Value::String(text)) => text.clone(),
                    _ => concept_text(&get("valueCodeableConcept")),
                };
            }
            let code = concept_text(&get("code"));
            if value.is_empty() {
                or_id(code)
            } else {
                format!("{code} {value}")
            }
        }
        "Condition" => or_id(concept_text(&get("code"))),
        "Encounter" => {
            let kind = match field(resource, "type") {
                Some(Value::Array(items)) => concept_text(items.first().unwrap_or(&Value::Null)),
                _ => String::new(),
            };
            let start = field(resource, "period").and_then(|period| period.get("start"));
            let head = if !kind.is_empty() {
                kind
            } else {
                let class = concept_text(&get("class"));
                if class.is_empty() {
                    "Encounter".to_owned()
                } else {
                    class
                }
            };
            let day = match start {
                None | Some(Value::Null) => String::new(),
                Some(start) => on_day(&js_string(start)),
            };
            [head, day]
                .into_iter()
                .filter(|one| !one.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        }
        "Library" => match (field(resource, "title"), field(resource, "name")) {
            (Some(Value::String(title)), _) => title.clone(),
            (_, Some(Value::String(name))) => name.clone(),
            _ => id,
        },
        _ => id,
    }
}

/// A resource's state for its chip: its status, or a condition's clinical status, or a record's
/// active flag.
pub fn state_of(resource: &Value) -> Option<String> {
    if let Some(Value::String(status)) = field(resource, "status") {
        return Some(status.clone());
    }
    if let Some(clinical) = field(resource, "clinicalStatus") {
        let text = concept_text(clinical);
        return (!text.is_empty()).then_some(text);
    }
    if let Some(Value::Bool(active)) = field(resource, "active") {
        return Some(if *active { "active" } else { "inactive" }.to_owned());
    }
    None
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextSize {
    #[default]
    Small,
    Regular,
}

/// How the editors are set up, as the settings choose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub line_numbers: bool,
    pub wrap: bool,
    pub size: TextSize,
    /// Evaluate FHIRPath as it is typed, or only on Mod-Enter and Evaluate.
    pub live: bool,
    /// How many matches a search page holds when the query gives no `_count`.
    pub page_size: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            line_numbers: true,
            wrap: false,
            size: TextSize::Small,
            live: true,
            page_size: 20,
        }
    }
}
