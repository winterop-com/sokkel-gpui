//! What FHIRPath knows of R4: the types and the ones they extend, and each element's type by its
//! path, for the data types, the resource types the server keeps and a Bundle. `r4.txt` holds it as
//! the `fhirpath` package's R4 model does: a section for each type, a line for each element, `?`
//! before the types of a choice and `=` before the path an element is defined at.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

struct Model {
    parents: HashMap<&'static str, &'static str>,
    types: HashSet<&'static str>,
    elements: HashMap<String, &'static str>,
    choices: HashMap<String, Vec<&'static str>>,
    elsewhere: HashMap<String, &'static str>,
    targets: HashMap<String, Vec<&'static str>>,
}

static MODEL: LazyLock<Model> = LazyLock::new(|| {
    let mut model = Model {
        parents: HashMap::new(),
        types: HashSet::new(),
        elements: HashMap::new(),
        choices: HashMap::new(),
        elsewhere: HashMap::new(),
        targets: HashMap::new(),
    };
    let mut section = "";
    for line in include_str!("r4.txt").lines() {
        if let Some(name) = line.strip_prefix("# ") {
            section = name;
        } else if let Some((parent, children)) = line.split_once(": ").filter(|_| section == "types") {
            model.types.insert(parent);
            for child in children.split(' ') {
                model.types.insert(child);
                model.parents.insert(child, parent);
            }
        } else if let Some((name, rest)) = line.split_once(' ') {
            let path = format!("{section}.{name}");
            if let Some(types) = rest.strip_prefix("? ") {
                model.choices.insert(path, types.split(' ').collect());
            } else if let Some(other) = rest.strip_prefix("= ") {
                model.elsewhere.insert(path, other);
            } else if let Some((kind, targets)) = rest.split_once(" > ") {
                model.targets.insert(path.clone(), targets.split(' ').collect());
                model.elements.insert(path, kind);
            } else {
                model.elements.insert(path, rest);
            }
        }
    }
    model
});

/// The path an element's own elements are listed at, where that is another element's.
pub fn defined_at(path: String) -> String {
    MODEL.elsewhere.get(&path).map_or(path, |other| (*other).to_owned())
}

/// The types an element takes when it is a choice, such as `value` of an Observation.
pub fn choices(path: &str) -> Option<&'static [&'static str]> {
    MODEL.choices.get(path).map(Vec::as_slice)
}

/// An element's type.
pub fn element(path: &str) -> Option<&'static str> {
    MODEL.elements.get(path).copied()
}

/// The types a reference may point at.
pub fn targets(path: &str) -> Option<&'static [&'static str]> {
    MODEL.targets.get(path).map(Vec::as_slice)
}

/// Whether R4 has a type of this name.
pub fn has_type(name: &str) -> bool {
    MODEL.types.contains(name)
}

/// Whether a type is another or extends it.
pub fn is_type(name: &str, other: &str) -> bool {
    let mut at = Some(name);
    while let Some(one) = at {
        if one == other {
            return true;
        }
        at = MODEL.parents.get(one).copied();
    }
    false
}
