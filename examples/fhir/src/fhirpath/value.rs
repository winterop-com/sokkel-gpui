//! What an expression is evaluated to on its way: lists of a resource's elements, which know where
//! they stand and their type, and of values of the expression's own.

use std::rc::Rc;

use serde_json::{Map, Value};

use super::model;
use super::moment::{Kind, Moment};
use super::number::Num;
use super::quantity::{Quantity, calendar_word};
use crate::js::number_to_string;
use crate::json::{json_number, stringify};

pub const UCUM: &str = "http://unitsofmeasure.org";

pub type List<'a> = Rc<Vec<Item<'a>>>;

#[derive(Clone, Debug)]
pub enum Val<'a> {
    Null,
    Bool(bool),
    Num(Num),
    /// A whole number written with `L`, which JavaScript counts exactly.
    Long(i128),
    Str(Rc<str>),
    Quantity(Rc<Quantity>),
    Moment(Rc<Moment>),
    /// An object or a list of the resource.
    Json(&'a Value),
    Type(Rc<TypeInfo>),
}

#[derive(Clone, Debug)]
pub enum Item<'a> {
    Node(Rc<Node<'a>>),
    Val(Val<'a>),
}

/// An element of a resource.
#[derive(Debug)]
pub struct Node<'a> {
    pub data: Val<'a>,
    /// What stands beside a primitive under its name with `_` before it: its id and extensions.
    pub under: Option<&'a Value>,
    pub parent: Option<Rc<Node<'a>>>,
    /// Where R4 defines its elements: a type, or a path within one.
    pub path: Option<String>,
    pub kind: Option<&'a str>,
    pub name: Option<String>,
    pub index: Option<usize>,
}

/// A type as `type()` gives it and `is` asks for it.
#[derive(Clone, Debug)]
pub struct TypeInfo {
    pub namespace: Option<String>,
    pub name: String,
    pub targets: Option<&'static [&'static str]>,
}

/// The types whose elements are one value.
const PRIMITIVES: [&str; 27] = [
    "instant",
    "time",
    "date",
    "dateTime",
    "base64Binary",
    "decimal",
    "integer64",
    "boolean",
    "string",
    "code",
    "markdown",
    "id",
    "integer",
    "unsignedInt",
    "positiveInt",
    "uri",
    "oid",
    "uuid",
    "canonical",
    "url",
    "Integer",
    "Long",
    "Decimal",
    "String",
    "Date",
    "DateTime",
    "Time",
];

const SYSTEM: [&str; 9] = [
    "Boolean", "String", "Integer", "Long", "Decimal", "Date", "DateTime", "Time", "Quantity",
];

/// The type of the expression's own a FHIR primitive is read as.
fn system_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "boolean" => "Boolean",
        "string" | "uri" | "code" | "oid" | "id" | "uuid" | "markdown" | "base64Binary" => "String",
        "integer" | "unsignedInt" | "positiveInt" => "Integer",
        "integer64" => "Long",
        "decimal" => "Decimal",
        "date" | "dateTime" | "instant" => "DateTime",
        "time" => "Time",
        "Quantity" => "Quantity",
        _ => return None,
    })
}

impl TypeInfo {
    fn system(name: &str) -> Self {
        Self {
            namespace: Some("System".to_owned()),
            name: name.to_owned(),
            targets: None,
        }
    }

    /// A type by the name an expression gives it, or why there is none.
    pub fn named(namespace: Option<String>, name: String) -> Result<Self, String> {
        let info = Self {
            namespace,
            name,
            targets: None,
        };
        let known = match info.namespace.as_deref() {
            Some("System") => SYSTEM.contains(&info.name.as_str()),
            Some("FHIR") => model::has_type(&info.name),
            Some(_) => false,
            None => SYSTEM.contains(&info.name.as_str()) || model::has_type(&info.name),
        };
        if known {
            Ok(info)
        } else {
            Err(format!("\"{info}\" cannot be resolved to a valid type identifier"))
        }
    }

    fn is_fhir(&self) -> bool {
        self.namespace.as_deref().is_none_or(|name| name == "FHIR")
    }

    fn matches(&self, name: &str) -> bool {
        if self.is_fhir() {
            model::is_type(&self.name, name)
        } else {
            self.name == name
        }
    }

    pub fn is(&self, other: &Self) -> bool {
        let one_space = self.namespace.is_none() || other.namespace.is_none() || self.namespace == other.namespace;
        one_space && self.matches(&other.name)
    }

    /// Whether it is a type a name without a namespace stands for.
    pub fn is_named(&self, name: &str) -> bool {
        self.matches(name)
    }

    /// Whether it is another, or is read as it.
    pub fn converts_to(&self, other: &Self) -> bool {
        let system = other.namespace.as_deref().is_none_or(|name| name == "System");
        self.is_fhir() && system && system_type(&self.name) == Some(other.name.as_str()) || self.is(other)
    }

    fn json(&self) -> Value {
        let mut out = Map::new();
        out.insert("name".to_owned(), self.name.clone().into());
        if let Some(namespace) = &self.namespace {
            out.insert("namespace".to_owned(), namespace.clone().into());
        }
        if let Some(targets) = self.targets {
            out.insert("refType".to_owned(), targets.into());
        }
        Value::Object(out)
    }
}

impl std::fmt::Display for TypeInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(namespace) = &self.namespace {
            write!(f, "{namespace}.")?;
        }
        f.write_str(&self.name)
    }
}

impl<'a> Val<'a> {
    pub fn text(text: impl Into<Rc<str>>) -> Self {
        Self::Str(text.into())
    }

    /// A plain number.
    pub fn raw(value: f64) -> Self {
        Self::Num(Num::raw(value))
    }

    pub fn decimal(value: f64) -> Self {
        Self::Num(Num::decimal(value))
    }

    /// A value of the resource as an element holds it.
    pub fn of(value: &'a Value) -> Self {
        match value {
            Value::Number(number) => Self::decimal(number.as_f64().unwrap_or(f64::NAN)),
            _ => Self::within(value),
        }
    }

    /// A value within an object, its numbers plain.
    pub fn within(value: &'a Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(flag) => Self::Bool(*flag),
            Value::Number(number) => Self::raw(number.as_f64().unwrap_or(f64::NAN)),
            Value::String(text) => Self::text(text.as_str()),
            Value::Array(_) | Value::Object(_) => Self::Json(value),
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Whether it is of a class of the engine's own, and no value of JavaScript's.
    pub fn is_engine(&self) -> bool {
        match self {
            Self::Num(number) => !number.raw,
            Self::Quantity(_) | Self::Moment(_) => true,
            _ => false,
        }
    }

    /// What `typeof` calls it.
    pub fn type_of(&self) -> &'static str {
        match self {
            Self::Bool(_) => "boolean",
            Self::Num(number) if number.raw => "number",
            Self::Long(_) => "bigint",
            Self::Str(_) => "string",
            _ => "object",
        }
    }

    /// The class an order compares by.
    pub fn class(&self) -> &'static str {
        match self {
            Self::Bool(_) => "Boolean",
            Self::Num(number) if number.raw => "Number",
            Self::Long(_) => "Number",
            Self::Str(_) => "String",
            Self::Num(_) | Self::Quantity(_) | Self::Moment(_) => "FP_Type",
            Self::Json(Value::Array(_)) => "Array",
            Self::Type(_) => "TypeInfo",
            Self::Null | Self::Json(_) => "Object",
        }
    }

    fn type_info(&self) -> TypeInfo {
        TypeInfo::system(match self {
            Self::Bool(_) => "Boolean",
            Self::Num(number) if number.is_integer() => "Integer",
            Self::Num(_) => "Decimal",
            Self::Long(_) => "Long",
            Self::Str(_) => "String",
            Self::Quantity(_) => "Quantity",
            Self::Moment(moment) => match moment.kind {
                Kind::Date => "Date",
                Kind::Time => "Time",
                Kind::DateTime | Kind::Instant => "DateTime",
            },
            Self::Null | Self::Json(_) | Self::Type(_) => "Object",
        })
    }

    pub fn json(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(flag) => Value::Bool(*flag),
            Self::Num(number) => json_number(number.value),
            Self::Str(text) => Value::String(text.to_string()),
            Self::Json(value) => (*value).clone(),
            Self::Type(info) => info.json(),
            Self::Long(_) | Self::Quantity(_) | Self::Moment(_) => Value::String(self.to_string()),
        }
    }
}

/// As `String(value)` writes it.
impl std::fmt::Display for Val<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(flag) => write!(f, "{flag}"),
            Self::Num(number) => write!(f, "{number}"),
            Self::Long(number) => write!(f, "{number}"),
            Self::Str(text) => f.write_str(text),
            Self::Quantity(quantity) => write!(f, "{quantity}"),
            Self::Moment(moment) => f.write_str(&moment.text),
            Self::Json(Value::Array(items)) => {
                let items: Vec<String> = items.iter().map(|item| Val::within(item).to_string()).collect();
                f.write_str(&items.join(","))
            }
            Self::Json(_) => f.write_str("[object Object]"),
            Self::Type(info) => write!(f, "{info}"),
        }
    }
}

impl<'a> From<Val<'a>> for Item<'a> {
    fn from(value: Val<'a>) -> Self {
        Self::Val(value)
    }
}

impl<'a> Item<'a> {
    /// A resource or another object the expression is evaluated against.
    pub fn root(value: &'a Value) -> Self {
        match value.get("resourceType").and_then(Value::as_str) {
            Some(name) if !name.is_empty() => Self::Node(Rc::new(Node::new(value, None, None, None, None))),
            _ => Self::Val(Val::within(value)),
        }
    }

    pub fn data(&self) -> &Val<'a> {
        match self {
            Self::Node(node) => &node.data,
            Self::Val(value) => value,
        }
    }

    /// Its value, a date or a quantity of a resource read as one.
    pub fn converted(&self) -> Result<Val<'a>, String> {
        match self {
            Self::Node(node) => node.converted(),
            Self::Val(value) => Ok(value.clone()),
        }
    }

    pub fn type_info(&self) -> TypeInfo {
        match self {
            Self::Node(node) => node.type_info(),
            Self::Val(value) => value.type_info(),
        }
    }

    pub fn is_primitive(&self) -> bool {
        match self {
            Self::Node(node) => PRIMITIVES.contains(&node.type_info().name.as_str()),
            Self::Val(value) => !matches!(value, Val::Null | Val::Json(_) | Val::Type(_) | Val::Quantity(_)),
        }
    }

    /// Whether JavaScript takes it for true, as every element is.
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Node(_) => true,
            Self::Val(value) => match value {
                Val::Null => false,
                Val::Bool(flag) => *flag,
                Val::Num(number) => !number.raw || number.value != 0.0 && !number.value.is_nan(),
                Val::Long(number) => *number != 0,
                Val::Str(text) => !text.is_empty(),
                _ => true,
            },
        }
    }

    pub fn same_node(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Node(a), Self::Node(b)) if Rc::ptr_eq(a, b))
    }
}

/// A list as `JSON.stringify` writes it.
pub fn list_json(items: &[Item]) -> String {
    stringify(&Value::Array(items.iter().map(|item| item.data().json()).collect()))
}

impl<'a> Node<'a> {
    pub fn new(
        value: &'a Value,
        under: Option<&'a Value>,
        parent: Option<Rc<Node<'a>>>,
        path: Option<String>,
        kind: Option<&'a str>,
    ) -> Self {
        let own = value
            .get("resourceType")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty());
        Self {
            data: Val::of(value),
            under: under.filter(|under| !under.is_null()),
            parent,
            path: own.map(str::to_owned).or(path),
            kind: own.or(kind),
            name: None,
            index: None,
        }
    }

    fn converted(&self) -> Result<Val<'a>, String> {
        let path = self.path.as_deref().unwrap_or_default();
        let kind = match path {
            "date" => Kind::Date,
            "dateTime" => Kind::DateTime,
            "instant" => Kind::Instant,
            "time" => Kind::Time,
            _ => {
                return match &self.data {
                    Val::Json(value) if model::is_type(path, "Quantity") => Ok(match quantity(value)? {
                        Some(quantity) => Val::Quantity(quantity.into()),
                        None => self.data.clone(),
                    }),
                    data => Ok(data.clone()),
                };
            }
        };
        if let Val::Str(text) = &self.data
            && let Some(moment) = Moment::read(kind, text)
        {
            return Ok(Val::Moment(moment.into()));
        }
        Ok(self.data.clone())
    }

    fn type_info(&self) -> TypeInfo {
        let Some(kind) = self.kind else {
            return self.data.type_info();
        };
        if let Some(name) = kind.strip_prefix("System.") {
            return TypeInfo::system(name);
        }
        let targets = self.parent.as_ref().and_then(|parent| {
            let path = parent.path.as_deref().unwrap_or("null");
            model::targets(&format!("{path}.{}", self.name.as_deref()?))
        });
        TypeInfo {
            namespace: Some("FHIR".to_owned()),
            name: kind.to_owned(),
            targets,
        }
    }

    /// Its element's name, a choice's without the type after it.
    pub fn element_name(&self) -> Option<&str> {
        let name = self.name.as_deref()?;
        let bare = self.parent.as_ref().zip(self.kind).and_then(|(parent, kind)| {
            let bare = name.strip_suffix(capitalized(kind).as_str())?;
            model::choices(&format!("{}.{bare}", parent.path.as_deref()?)).map(|_| bare)
        });
        Some(bare.unwrap_or(name))
    }

    /// The elements of a name it has.
    pub fn child(self: &Rc<Self>, name: &str, out: &mut Vec<Item<'a>>) {
        let own = match &self.data {
            Val::Json(value) => value.as_object(),
            Val::Str(text) if name == "length" => {
                let length = Val::decimal(crate::js::len16(text) as f64);
                out.push(self.leaf(length, name));
                return;
            }
            _ => None,
        };
        let of = |name: &str| own.and_then(|own| own.get(name));
        let below = |name: &str| of(&format!("_{name}"));
        let mut path = None;
        let mut kind = None;
        let (mut value, mut under) = (None, None);
        let plain = |value: &mut Option<&'a Value>, under: &mut Option<&'a Value>| {
            (*value, *under) = (of(name), below(name));
            if value.is_none() && under.is_none() {
                *value = self.under.and_then(|under| under.get(name));
            }
        };
        if let Some(own_path) = &self.path {
            let mut at = model::defined_at(format!("{own_path}.{name}"));
            if let Some(types) = model::choices(&at) {
                for kind in types {
                    let field = format!("{name}{kind}");
                    (value, under) = (of(&field), below(&field));
                    if value.is_some() || under.is_some() {
                        at.push_str(kind);
                        break;
                    }
                }
            } else {
                plain(&mut value, &mut under);
                if name == "extension" {
                    "Extension".clone_into(&mut at);
                }
            }
            kind = model::element(&at);
            path = Some(match kind {
                Some(kind) if kind != "Element" && kind != "BackboneElement" => kind.to_owned(),
                _ => at,
            });
        } else {
            plain(&mut value, &mut under);
        }
        let some = |value: Option<&Value>| match value {
            None | Some(Value::Null) => false,
            Some(Value::Array(items)) => !items.is_empty(),
            Some(_) => true,
        };
        if !some(value) && !some(under) {
            return;
        }
        let mut add = |value: &'a Value, under: Option<&'a Value>, index: Option<usize>| {
            out.push(Item::Node(Rc::new(Node {
                name: Some(name.to_owned()),
                index,
                ..Node::new(value, under, Some(self.clone()), path.clone(), kind)
            })));
        };
        let unders = under.and_then(Value::as_array);
        match value {
            Some(Value::Array(items)) => {
                let count = items.len().max(unders.map_or(0, Vec::len));
                for at in 0..count {
                    add(
                        items.get(at).unwrap_or(&Value::Null),
                        unders.and_then(|unders| unders.get(at)),
                        Some(at),
                    );
                }
            }
            None | Some(Value::Null) if unders.is_some() => {
                for (at, under) in unders.into_iter().flatten().enumerate() {
                    add(&Value::Null, Some(under), Some(at));
                }
            }
            value => add(value.unwrap_or(&Value::Null), under, None),
        }
    }

    /// An element made of a value of the engine's own.
    fn leaf(self: &Rc<Self>, data: Val<'a>, name: &str) -> Item<'a> {
        Item::Node(Rc::new(Node {
            data,
            under: None,
            parent: Some(self.clone()),
            path: None,
            kind: None,
            name: Some(name.to_owned()),
            index: None,
        }))
    }
}

/// The elements of a name a value of the expression's own has.
pub fn value_child<'a>(value: &Val<'a>, name: &str, out: &mut Vec<Item<'a>>) {
    let mut add = |data: Val<'a>, index: Option<usize>| {
        out.push(Item::Node(Rc::new(Node {
            data,
            under: None,
            parent: None,
            path: None,
            kind: None,
            name: Some(name.to_owned()),
            index,
        })));
    };
    match (value, name) {
        (Val::Json(value), _) => {
            let node = Rc::new(Node::new(value, None, None, None, None));
            node.child(name, out);
        }
        (Val::Str(text), "length") => add(Val::decimal(crate::js::len16(text) as f64), None),
        (Val::Quantity(quantity), "value") => add(Val::Num(quantity.value.clone()), None),
        (Val::Quantity(quantity), "unit") => add(Val::text(quantity.unit.as_str()), None),
        (Val::Type(info), "name") => add(Val::text(info.name.as_str()), None),
        (Val::Type(info), "namespace") => {
            if let Some(namespace) = &info.namespace {
                add(Val::text(namespace.as_str()), None);
            }
        }
        (Val::Type(info), "refType") => {
            for (at, target) in info.targets.into_iter().flatten().enumerate() {
                add(Val::text(*target), Some(at));
            }
        }
        _ => {}
    }
}

fn capitalized(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A resource's Quantity in UCUM as the engine's.
fn quantity(value: &Value) -> Result<Option<Quantity>, String> {
    let (Some(amount), Some(code)) = (
        value.get("value").and_then(Value::as_f64),
        value.get("code").and_then(Value::as_str),
    ) else {
        return Ok(None);
    };
    if value.get("system").and_then(Value::as_str) != Some(UCUM) {
        return Ok(None);
    }
    if value.get("comparator").is_some() {
        return Err("Cannot convert a FHIR.Quantity that has a comparator".to_owned());
    }
    Ok(Some(Quantity {
        calendar: calendar_word(code),
        ..Quantity::new(amount, format!("'{code}'"))
    }))
}

/// A plain number's text, for a key.
pub fn plain_key(value: f64) -> String {
    number_to_string(super::number::to_most_places(value))
}
