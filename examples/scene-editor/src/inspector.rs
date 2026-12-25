//! The selected object's fields, as the inspector's form draws them, and what a value the form gives
//! changes on the object.

use std::rc::Rc;

use serde_json::{Value, json};

use crate::model::{Thing, Vector3, round_vector};

/// An object's fields: its name, its transform, its look and its script.
pub fn thing_schema() -> Rc<Value> {
    let vector = |title: &str| json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "title": title });
    Rc::new(json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "title": "Name", "minLength": 1 },
            "transform": {
                "type": "object",
                "title": "Transform",
                "properties": {
                    "position": vector("Position"),
                    "rotation": vector("Rotation"),
                    "scale": vector("Scale"),
                },
            },
            "look": {
                "type": "object",
                "title": "Look",
                "properties": {
                    "color": { "type": "string", "title": "Color", "format": "color", "pattern": "^#[0-9a-fA-F]{6}$" },
                    "visible": { "type": "boolean", "title": "Visible" },
                },
            },
            "behavior": {
                "type": "object",
                "title": "Script",
                "properties": {
                    "script": {
                        "type": "string",
                        "title": "Script",
                        "description": "The Lua script that plays it",
                        "x-widget": "reference",
                        "x-accept": "script",
                    },
                },
            },
        },
    }))
}

/// A number as the form writes it: a whole one without its point.
fn number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

pub fn value_of(thing: &Thing) -> Value {
    let behavior = match &thing.script {
        Some(script) => json!({ "script": script }),
        None => json!({}),
    };
    json!({
        "name": thing.name,
        "transform": {
            "position": thing.position.map(number),
            "rotation": thing.rotation.map(number),
            "scale": thing.scale.map(number),
        },
        "look": { "color": thing.color, "visible": thing.visible },
        "behavior": behavior,
    })
}

/// Whether a color is written out, as `#b22222`.
fn is_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|digits| digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Puts what the form says on the object; a blank name, a half-typed vector and a half-typed color
/// leave those fields as they are.
pub fn patched(thing: &mut Thing, value: &Value) {
    let vector = |key: &str| -> Option<Vector3> {
        let given = value["transform"][key].as_array()?;
        let numbers: Option<Vec<f64>> = given.iter().map(Value::as_f64).collect();
        numbers?.try_into().ok().map(round_vector)
    };
    if let Some(name) = value["name"].as_str().filter(|name| !name.trim().is_empty()) {
        thing.name = name.to_owned();
    }
    thing.position = vector("position").unwrap_or(thing.position);
    thing.rotation = vector("rotation").unwrap_or(thing.rotation);
    thing.scale = vector("scale").unwrap_or(thing.scale);
    if let Some(color) = value["look"]["color"].as_str().filter(|color| is_color(color)) {
        thing.color = color.to_owned();
    }
    thing.visible = value["look"]["visible"].as_bool().unwrap_or(thing.visible);
    let script = value["behavior"]["script"].as_str();
    thing.script = script.filter(|script| !script.is_empty()).map(str::to_owned);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::seed_scenes;

    #[test]
    fn an_object_comes_back_from_its_fields_as_it_was() {
        for thing in seed_scenes().remove(0).things {
            let mut back = thing.clone();
            patched(&mut back, &value_of(&thing));
            assert_eq!(back, thing);
        }
    }

    #[test]
    fn half_typed_fields_change_nothing() {
        let thing = seed_scenes().remove(0).things.remove(0);
        let mut value = value_of(&thing);
        value["name"] = json!("  ");
        value["transform"]["position"] = json!([1, null, 2]);
        value["transform"]["scale"] = json!([1, 2]);
        value["look"]["color"] = json!("#b22");
        let mut back = thing.clone();
        patched(&mut back, &value);
        assert_eq!(back, thing);
        value["behavior"] = json!({});
        value["transform"]["rotation"] = json!([0, 12.34567, 0]);
        patched(&mut back, &value);
        assert_eq!((back.script, back.rotation), (None, [0.0, 12.346, 0.0]));
    }
}
