//! An expression's tree evaluated against a resource, step by step as the `fhirpath` package does
//! it, so that a list, its order and its words are the web's. Every step is counted: an expression
//! that never ends or grows without bound is stopped, as is one nobody waits for any more.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use sokkel_gpui::dates::Zone;

use super::functions::{Param, Params, Shape, shape};
use super::math;
use super::moment::{Kind, Moment};
use super::number::Num;
use super::parse::{Arg, Call, Expr, Op, Step, unquoted};
use super::quantity::Quantity;
use super::same::{contains, distinct, equal_lists, order};
use super::value::{Item, List, Node, TypeInfo, UCUM, Val, list_json, value_child};

/// How many steps an expression may take: a second or so of them.
const MAX_WORK: u64 = 20_000_000;
/// The most bytes a text may grow to.
pub const MAX_TEXT: usize = 4_000_000;

pub const STOPPED: &str = "The expression does too much work and was stopped.";

pub type Out<T> = Result<T, String>;

/// What an expression sees besides its input: `$this`, `$index`, `$total` and its own variables.
#[derive(Clone, Default)]
pub struct Scope<'a> {
    pub this: Option<List<'a>>,
    pub index: Option<usize>,
    pub total: Option<List<'a>>,
    pub vars: Rc<BTreeMap<String, List<'a>>>,
}

pub struct Engine<'a, 'e> {
    pub now: i64,
    pub zone: &'e Zone,
    stop: &'e AtomicBool,
    work: Cell<u64>,
    root: List<'a>,
    /// The variables every expression has.
    known: Vec<(&'static str, List<'a>)>,
}

pub fn list<'a>(value: Val<'a>) -> List<'a> {
    Rc::new(vec![value.into()])
}

pub fn none<'a>() -> List<'a> {
    Rc::new(Vec::new())
}

impl<'a, 'e> Engine<'a, 'e> {
    pub fn new(
        subject: &'a Value,
        vars: &[(&'static str, &'a str)],
        now: i64,
        zone: &'e Zone,
        stop: &'e AtomicBool,
    ) -> Self {
        let root = Rc::new(vec![Item::root(subject)]);
        let mut known = vec![
            ("resource", Rc::new(vec![Item::root(subject)])),
            ("context", root.clone()),
            ("ucum", list(Val::text(UCUM))),
        ];
        known.extend(vars.iter().map(|(name, value)| (*name, list(Val::text(*value)))));
        Self {
            now,
            zone,
            stop,
            work: Cell::new(0),
            root,
            known,
        }
    }

    pub fn run(&self, expr: &Expr) -> Out<List<'a>> {
        self.eval(&mut Scope::default(), &self.root, expr)
    }

    /// Whether an element is of the resource the expression is evaluated against.
    pub fn is_root(&self, node: &Rc<Node<'a>>) -> bool {
        self.root.iter().any(|root| match (root, &node.data) {
            (Item::Node(root), Val::Json(value)) => {
                Rc::ptr_eq(root, node) || matches!(&root.data, Val::Json(own) if std::ptr::eq(*own, *value))
            }
            _ => false,
        })
    }

    /// Counts so many steps, and stops an expression that has taken too many.
    pub fn charge(&self, steps: usize) -> Out<()> {
        let before = self.work.get();
        let after = before + steps as u64;
        self.work.set(after);
        let stopped = before >> 12 != after >> 12 && self.stop.load(Ordering::Relaxed);
        if after > MAX_WORK || stopped {
            return Err(STOPPED.to_owned());
        }
        Ok(())
    }

    /// `$this`, or the resource outside of any.
    fn this(&self, scope: &Scope<'a>) -> List<'a> {
        scope.this.clone().unwrap_or_else(|| self.root.clone())
    }

    pub fn eval(&self, scope: &mut Scope<'a>, input: &List<'a>, expr: &Expr) -> Out<List<'a>> {
        self.charge(1)?;
        match expr {
            Expr::Path(head, steps) => self.path(scope, input, head, steps),
            Expr::Ops(head, ops) => self.ops(scope, head, ops),
            Expr::Call(call) => self.call(scope, input, call),
            Expr::Root(name, within) => self.member(scope, input, name, Some(*within)),
            Expr::Sign(sign, operand, at) => self.sign(scope, input, *sign, operand, at),
            Expr::Constant(name) => self.constant(scope, name),
            Expr::This => Ok(self.this(scope)),
            Expr::Index => Ok(Self::index(scope)),
            Expr::Total => Ok(scope.total.clone().unwrap_or_else(none)),
            _ => Self::literal(expr),
        }
    }

    fn index(scope: &Scope<'a>) -> List<'a> {
        scope.index.map_or_else(none, |index| list(Val::raw(index as f64)))
    }

    fn literal(expr: &Expr) -> Out<List<'a>> {
        let moment = |kind, text: &str, name: &str| {
            Moment::read(kind, text)
                .map(|moment| Val::Moment(moment.into()))
                .ok_or_else(|| format!("Invalid {name} literal: @{text}"))
        };
        let number = |text: &str| Num::read(text).ok_or_else(|| "Cannot convert string to decimal".to_owned());
        Ok(list(match expr {
            Expr::Bool(flag) => Val::Bool(*flag),
            Expr::Text(text) => Val::text(text.as_str()),
            Expr::Number(text) => Val::Num(number(text)?),
            Expr::Long(text) => Val::Long(text.parse().map_err(|_| math::too_large())?),
            Expr::Date(text) => moment(Kind::Date, text, "date")?,
            Expr::DateTime(text) => moment(Kind::DateTime, text, "date-time")?,
            Expr::Time(text) => moment(Kind::Time, text, "time")?,
            Expr::Quantity(value, unit) => {
                let unit = unit.as_deref().unwrap_or("'1'");
                Val::Quantity(Quantity::of(number(value)?, unit).into())
            }
            Expr::Selector => return Err("Instance selectors are not supported.".to_owned()),
            _ => return Ok(none()),
        }))
    }

    fn constant(&self, scope: &Scope<'a>, name: &str) -> Out<List<'a>> {
        self.known
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, value)| value)
            .or_else(|| scope.vars.get(name))
            .cloned()
            .ok_or_else(|| format!("Attempting to access an undefined environment variable: {name}"))
    }

    pub fn define(&self, scope: &mut Scope<'a>, name: &str, value: List<'a>) -> Out<()> {
        if name == "factory" || self.known.iter().any(|(known, _)| *known == name) {
            return Err(format!("Environment Variable %{name} already defined"));
        }
        if scope.vars.contains_key(name) {
            return Err(format!("Variable %{name} already defined"));
        }
        Rc::make_mut(&mut scope.vars).insert(name.to_owned(), value);
        Ok(())
    }

    fn sign(&self, scope: &mut Scope<'a>, input: &List<'a>, sign: char, operand: &Expr, at: &str) -> Out<List<'a>> {
        let value = self.eval(scope, input, operand)?;
        let [item] = value.as_slice() else {
            return Err(format!(
                "Unary {sign} can only be applied to an individual number or Quantity."
            ));
        };
        let minus = sign == '-';
        let signed = match item {
            Item::Val(Val::Num(number)) if minus => Val::Num(Num {
                raw: number.raw,
                ..Num::decimal(-number.value)
            }),
            Item::Val(Val::Long(number)) if minus => Val::Long(-number),
            Item::Val(Val::Quantity(quantity)) if minus => Val::Quantity(quantity.negate().into()),
            Item::Val(Val::Moment(moment)) if minus => {
                return Err(format!("Negation for {} is not implemented", moment.class()));
            }
            Item::Val(Val::Num(_) | Val::Long(_) | Val::Quantity(_) | Val::Moment(_)) => return Ok(value),
            _ => {
                return Err(format!(
                    "Unary {sign} can only be applied to a number or Quantity. (at {at})"
                ));
            }
        };
        Ok(list(signed))
    }

    fn path(&self, scope: &mut Scope<'a>, input: &List<'a>, head: &Expr, steps: &[Step]) -> Out<List<'a>> {
        let mut at = self.eval(scope, input, head)?;
        for step in steps {
            self.charge(1)?;
            at = match step {
                Step::Member(name) => self.member(scope, &at, name, None)?,
                Step::Call(call) => self.call(scope, &at, call)?,
                Step::This => self.this(scope),
                Step::Index => Self::index(scope),
                Step::Total => scope.total.clone().unwrap_or_else(none),
                // the index is evaluated against what the whole path is
                Step::At(index) => {
                    let index = self.eval(scope, input, index)?;
                    index
                        .first()
                        .and_then(whole)
                        .and_then(|index| at.get(index))
                        .map_or_else(none, |item| Rc::new(vec![item.clone()]))
                }
            };
        }
        Ok(at)
    }

    /// The elements of a name each item has, or the items themselves where a path starts with
    /// their type.
    fn member(&self, scope: &Scope<'a>, input: &List<'a>, name: &str, root: Option<bool>) -> Out<List<'a>> {
        let by_type = root.is_some_and(|within| {
            !within
                || match (&scope.this, scope.index) {
                    (Some(this), Some(index)) => self
                        .root
                        .get(index)
                        .zip(this.first())
                        .is_some_and(|(root, this)| root.same_node(this)),
                    (Some(this), None) => Rc::ptr_eq(this, &self.root),
                    (None, _) => false,
                }
        });
        let mut out = Vec::new();
        for item in input.iter() {
            let is_resource = matches!(item.data(), Val::Json(value) if value.get("resourceType").and_then(Value::as_str) == Some(name));
            if is_resource || by_type && item.type_info().is_named(name) {
                out.push(item.clone());
            } else {
                match item {
                    Item::Node(node) => node.child(name, &mut out),
                    Item::Val(value) => value_child(value, name, &mut out),
                }
            }
        }
        self.charge(input.len() + out.len())?;
        Ok(Rc::new(out))
    }

    /// Each operand is evaluated against `$this`, in a scope of its own.
    fn operand(&self, scope: &Scope<'a>, expr: &Expr) -> Out<List<'a>> {
        let this = self.this(scope);
        let mut own = Scope {
            this: Some(this.clone()),
            ..scope.clone()
        };
        self.eval(&mut own, &this, expr)
    }

    fn ops(&self, scope: &Scope<'a>, head: &Expr, ops: &[Op]) -> Out<List<'a>> {
        let mut left = self.operand(scope, head)?;
        for op in ops {
            self.charge(1)?;
            left = match op {
                Op::Type(op, name) => {
                    let info = type_named(name)?;
                    math::typed(op, &left, &info)?
                }
                Op::Infix(op, right) => self.infix(scope, op, left, right)?,
            };
        }
        Ok(left)
    }

    fn infix(&self, scope: &Scope<'a>, op: &str, left: List<'a>, right: &Expr) -> Out<List<'a>> {
        // what the left is held to be comes before the right is evaluated
        let kind = match op {
            "&" => Some(Shape::Text),
            "div" | "mod" => Some(Shape::Number),
            "and" | "or" | "xor" | "implies" => Some(Shape::Flag),
            _ => None,
        };
        if let Some(kind) = kind {
            let left = math::single(&left, kind)?;
            let right = math::single(&self.operand(scope, right)?, kind)?;
            return math::singles(op, &left, &right);
        }
        let right = self.operand(scope, right)?;
        let flag = |flag: bool| Ok(list(Val::Bool(flag)));
        match op {
            "|" => {
                let all = left.iter().chain(right.iter()).cloned().collect();
                Ok(Rc::new(distinct(self, all)?))
            }
            "~" => flag(equal_lists(self, &left, &right, true)? == Some(true)),
            "!~" => flag(equal_lists(self, &left, &right, true)? != Some(true)),
            "contains" => contains(self, &left, &right, op),
            "in" => contains(self, &right, &left, op),
            _ if left.is_empty() || right.is_empty() => Ok(none()),
            "=" | "!=" => {
                let same = equal_lists(self, &left, &right, false)?;
                Ok(same.map_or_else(none, |same| list(Val::Bool(same == (op == "=")))))
            }
            "<" | ">" | "<=" | ">=" => order(self, op, &left, &right),
            _ => math::arithmetic(self, op, &left, &right),
        }
    }

    fn call(&self, scope: &mut Scope<'a>, input: &List<'a>, call: &Call) -> Out<List<'a>> {
        let name = call.name.as_str();
        let Some(shape) = shape(name) else {
            return Err(format!("Not implemented: {name}"));
        };
        if shape.params.is_empty() {
            if !call.args.is_empty() {
                return Err(format!("{name} expects no params"));
            }
        } else if !shape.takes(call.args.len()) {
            return Ok(none());
        }
        let mut params = Vec::with_capacity(call.args.len());
        for (at, arg) in call.args.iter().enumerate() {
            params.push(self.param(scope, shape.param(call.args.len(), at), arg)?);
        }
        self.charge(input.len() + 1)?;
        (shape.run)(self, scope, name, input, &Params(params))
    }

    fn param<'x>(&self, scope: &Scope<'a>, kind: Shape, arg: &'x Arg) -> Out<Param<'a, 'x>> {
        Ok(match kind {
            Shape::Lazy | Shape::Current => Param::Lazy(arg),
            Shape::Type => Param::Type(type_named(&arg.text)?),
            Shape::Any => Param::List(self.operand(scope, &arg.expr)?),
            kind => Param::Value(math::single(&self.operand(scope, &arg.expr)?, kind)?),
        })
    }

    /// An argument evaluated for one item, `$this` in it.
    pub fn each(&self, scope: &Scope<'a>, item: &Item<'a>, arg: &Arg) -> Out<List<'a>> {
        self.within(scope, &Rc::new(vec![item.clone()]), arg)
    }

    /// An argument evaluated for a whole list, `$this` in it.
    pub fn within(&self, scope: &Scope<'a>, items: &List<'a>, arg: &Arg) -> Out<List<'a>> {
        let mut own = Scope {
            this: Some(items.clone()),
            ..scope.clone()
        };
        self.eval(&mut own, items, &arg.expr)
    }

    /// An argument evaluated for a whole list with `$this` as it is outside.
    pub fn beside(&self, scope: &Scope<'a>, items: &List<'a>, arg: &Arg) -> Out<List<'a>> {
        self.eval(&mut scope.clone(), items, &arg.expr)
    }
}

/// The whole number an item's text starts with, as `parseInt` reads it.
fn whole(item: &Item) -> Option<usize> {
    let Item::Val(value) = item else {
        return None;
    };
    let text = value.to_string();
    let text = text.trim_start().strip_prefix('+').unwrap_or(text.trim_start());
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if text.starts_with("-0") {
        return whole_is_zero(text).then_some(0);
    }
    text[..digits].parse().ok()
}

fn whole_is_zero(text: &str) -> bool {
    let digits = text[1..].trim_start_matches('0');
    !digits.starts_with(|c: char| c.is_ascii_digit())
}

/// The type a specifier names, its parts in back quotes or not.
fn type_named(text: &str) -> Out<TypeInfo> {
    let mut parts: Vec<String> = text.split('.').map(unquoted).collect();
    if parts.len() > 2 {
        return Err(format!("Expected TypeSpecifier node, got {text}"));
    }
    let name = parts.pop().unwrap_or_default();
    TypeInfo::named(parts.pop(), name)
}

/// Why a list that should have been one item is not.
pub fn not_single(items: &[Item], expected: &str) -> String {
    format!("Unexpected collection{}; expected {expected}", list_json(items))
}
