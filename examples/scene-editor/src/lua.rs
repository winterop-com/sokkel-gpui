//! The small part of Lua the scene's scripts are written in, as the web's `lua.ts` reads and runs
//! it: numbers, strings joined with `..`, `local` values, `print`, `if` with comparisons and
//! `and`/`or`/`not`, the `math` functions and a `function update(dt)` the scene calls on every
//! frame while it plays. A script moves its object through `self.position`, `self.rotation` and
//! `self.scale`, each with `x`, `y` and `z`, and reads `time`, the seconds since play began.
//!
//! It is the web's interpreter line for line, not a Lua runtime. The web leaves a script that never
//! ends to the browser. Here what one may do is bounded ([`STEPS`], [`FRAME_STEPS`], [`DEPTH`],
//! [`TEXT`]), and what one may be written as ([`VALUES`], [`BRACKETS`], [`BLOCKS`]): past a bound it
//! stops with an error at its line, as for any other mistake.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use crate::js::{is_space, number_of_text, number_to_string, round as js_round, trim};

/// How much one start or one `update` may do: a value read, a statement done, 64 bytes of a text
/// written.
pub const STEPS: u32 = 20_000;

/// How much all the scripts of a scene may do in one frame, together.
pub const FRAME_STEPS: u32 = 200_000;

/// How deep a running script nests: each function called, and each statement and value in it, stands
/// in the one before.
pub const DEPTH: usize = 200;

/// How long a text may grow, in bytes.
pub const TEXT: usize = 10_000;

/// How many values one expression is made of.
pub const VALUES: usize = 200;

/// How deep brackets stand in each other, those of a call too.
pub const BRACKETS: usize = 30;

/// How deep `if` and `function` stand in each other.
pub const BLOCKS: usize = 30;

/// What the scripts of one frame may still do.
#[derive(Debug)]
pub struct Work(u32);

impl Default for Work {
    fn default() -> Self {
        Self(FRAME_STEPS)
    }
}

/// A problem in a script, at its line.
#[derive(Clone, Debug, PartialEq)]
pub struct LuaError {
    pub message: String,
    pub line: usize,
}

impl LuaError {
    fn new(message: impl Into<String>, line: usize) -> Self {
        Self {
            message: message.into(),
            line,
        }
    }
}

impl fmt::Display for LuaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for LuaError {}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Num(f64),
    Str(String),
    Name(String),
    Op(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Token {
    kind: Kind,
    line: usize,
}

const KEYWORDS: [&str; 14] = [
    "local", "function", "end", "if", "then", "else", "elseif", "and", "or", "not", "true", "false", "nil", "return",
];

/// The length of the number at the start of `rest`, as `/^[0-9]*\.?[0-9]+(?:[eE][-+]?[0-9]+)?/`
/// finds it, or 0.
fn number_length(rest: &[char]) -> usize {
    let digits = |from: usize| rest[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let whole = digits(0);
    let mut at = if rest.get(whole) == Some(&'.') && digits(whole + 1) > 0 {
        whole + 1 + digits(whole + 1)
    } else if whole > 0 {
        whole
    } else {
        return 0;
    };
    if matches!(rest.get(at), Some('e' | 'E')) {
        let sign = usize::from(matches!(rest.get(at + 1), Some('-' | '+')));
        let power = digits(at + 1 + sign);
        if power > 0 {
            at += 1 + sign + power;
        }
    }
    at
}

fn tokenize(source: &str) -> Result<Vec<Token>, LuaError> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut line = 1;
    let mut at = 0;
    while at < chars.len() {
        let char = chars[at];
        let next = chars.get(at + 1).copied();
        if char == '\n' {
            line += 1;
            at += 1;
        } else if is_space(char) {
            at += 1;
        } else if char == '-' && next == Some('-') {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
        } else if char.is_ascii_digit() || (char == '.' && next.is_some_and(|c| c.is_ascii_digit())) {
            let length = number_length(&chars[at..]).max(1);
            let found: String = chars[at..at + length].iter().collect();
            tokens.push(Token {
                kind: Kind::Num(number_of_text(&found)),
                line,
            });
            at += length;
        } else if char.is_ascii_alphabetic() || char == '_' {
            let length = chars[at..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || **c == '_')
                .count();
            tokens.push(Token {
                kind: Kind::Name(chars[at..at + length].iter().collect()),
                line,
            });
            at += length;
        } else if char == '"' || char == '\'' {
            let end = chars[at + 1..].iter().position(|c| *c == char).map(|i| at + 1 + i);
            match end {
                Some(end) if !chars[at..end].contains(&'\n') => {
                    tokens.push(Token {
                        kind: Kind::Str(chars[at + 1..end].iter().collect()),
                        line,
                    });
                    at = end + 1;
                }
                _ => return Err(LuaError::new("A string is not closed", line)),
            }
        } else {
            let two: String = chars[at..(at + 2).min(chars.len())].iter().collect();
            let op = if ["..", "==", "~=", "<=", ">="].contains(&two.as_str()) {
                two
            } else {
                char.to_string()
            };
            if op.chars().count() == 1 && !"+-*/%^()=.,<>".contains(char) {
                return Err(LuaError::new(format!("Unexpected \"{char}\""), line));
            }
            at += op.chars().count();
            tokens.push(Token {
                kind: Kind::Op(op),
                line,
            });
        }
    }
    Ok(tokens)
}

/// A value a script holds: a number, a string, a boolean or nil.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Str(Rc<str>),
    Bool(bool),
    Nil,
}

#[derive(Clone, Debug)]
enum Expr {
    Value(Value),
    Path(Vec<String>, usize),
    Call(Vec<String>, Vec<Expr>, usize),
    Binary(String, Box<Expr>, Box<Expr>, usize),
    Unary(String, Box<Expr>, usize),
}

#[derive(Debug)]
struct Function {
    params: Vec<String>,
    body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
enum Stmt {
    Local(String, Expr),
    Set(Vec<String>, Expr, usize),
    Call(Expr),
    Function(String, Rc<Function>),
    If(Vec<(Expr, Vec<Stmt>)>, Vec<Stmt>),
}

/// The binary operators, loosest first; `..` and `^` bind to the right.
const LEVELS: [&[&str]; 6] = [
    &["or"],
    &["and"],
    &["<", ">", "<=", ">=", "==", "~="],
    &[".."],
    &["+", "-"],
    &["*", "/", "%"],
];

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    /// The values met in the expression being read.
    values: usize,
    /// The brackets open around it.
    brackets: usize,
    /// The blocks open around the statement being read.
    blocks: usize,
}

type Parsed<T> = Result<T, LuaError>;

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn line(&self) -> usize {
        self.peek().or(self.tokens.last()).map_or(1, |token| token.line)
    }

    fn is(&self, value: &str) -> bool {
        matches!(self.peek().map(|t| &t.kind), Some(Kind::Op(v) | Kind::Name(v)) if v == value)
    }

    fn expect(&mut self, value: &str) -> Parsed<()> {
        if !self.is(value) {
            let end = if self.peek().is_none() { " before the end" } else { "" };
            return Err(LuaError::new(format!("Expected \"{value}\"{end}"), self.line()));
        }
        self.at += 1;
        Ok(())
    }

    fn name(&mut self) -> Parsed<String> {
        match self.peek().map(|t| &t.kind) {
            Some(Kind::Name(name)) if !KEYWORDS.contains(&name.as_str()) => {
                let name = name.clone();
                self.at += 1;
                Ok(name)
            }
            _ => Err(LuaError::new("Expected a name", self.line())),
        }
    }

    fn block(&mut self, ends: &[&str]) -> Parsed<Vec<Stmt>> {
        if self.blocks > BLOCKS {
            return Err(LuaError::new("Too many blocks in each other", self.line()));
        }
        self.blocks += 1;
        let mut body = Vec::new();
        while self.peek().is_some() && !ends.iter().any(|end| self.is(end)) {
            self.values = 0;
            body.push(self.statement()?);
        }
        self.blocks -= 1;
        Ok(body)
    }

    fn statement(&mut self) -> Parsed<Stmt> {
        let line = self.line();
        if self.is("local") {
            self.at += 1;
            let name = self.name()?;
            self.expect("=")?;
            return Ok(Stmt::Local(name, self.expression(0)?));
        }
        if self.is("function") {
            self.at += 1;
            let name = self.name()?;
            self.expect("(")?;
            let mut params = Vec::new();
            while !self.is(")") {
                params.push(self.name()?);
                if !self.is(")") {
                    self.expect(",")?;
                }
            }
            self.expect(")")?;
            let body = self.block(&["end"])?;
            self.expect("end")?;
            return Ok(Stmt::Function(name, Rc::new(Function { params, body })));
        }
        if self.is("if") {
            self.at += 1;
            let mut branches = Vec::new();
            let mut otherwise = Vec::new();
            let test = self.expression(0)?;
            self.expect("then")?;
            branches.push((test, self.block(&["elseif", "else", "end"])?));
            while self.is("elseif") {
                self.at += 1;
                self.values = 0;
                let next = self.expression(0)?;
                self.expect("then")?;
                branches.push((next, self.block(&["elseif", "else", "end"])?));
            }
            if self.is("else") {
                self.at += 1;
                otherwise = self.block(&["end"])?;
            }
            self.expect("end")?;
            return Ok(Stmt::If(branches, otherwise));
        }
        let path = self.path()?;
        if self.is("(") {
            return Ok(Stmt::Call(self.call(path, line)?));
        }
        self.expect("=")?;
        Ok(Stmt::Set(path, self.expression(0)?, line))
    }

    fn path(&mut self) -> Parsed<Vec<String>> {
        let mut path = vec![self.name()?];
        while self.is(".") {
            self.at += 1;
            path.push(self.name()?);
        }
        Ok(path)
    }

    fn call(&mut self, path: Vec<String>, line: usize) -> Parsed<Expr> {
        self.expect("(")?;
        let mut args = Vec::new();
        while !self.is(")") {
            args.push(self.bracketed()?);
            if !self.is(")") {
                self.expect(",")?;
            }
        }
        self.expect(")")?;
        Ok(Expr::Call(path, args, line))
    }

    /// An expression in brackets or among a call's, which stand only so deep in each other.
    fn bracketed(&mut self) -> Parsed<Expr> {
        self.brackets += 1;
        if self.brackets > BRACKETS {
            return Err(LuaError::new("Too many brackets in each other", self.line()));
        }
        let inner = self.expression(0)?;
        self.brackets -= 1;
        Ok(inner)
    }

    fn expression(&mut self, level: usize) -> Parsed<Expr> {
        if level == LEVELS.len() {
            return self.unary();
        }
        let ops = LEVELS[level];
        let mut left = self.expression(level + 1)?;
        while ops.iter().any(|op| self.is(op)) {
            let line = self.line();
            let op = match self.peek().map(|t| &t.kind) {
                Some(Kind::Op(v) | Kind::Name(v)) => v.clone(),
                _ => unreachable!("an operator was seen"),
            };
            self.at += 1;
            // `..` binds to the right: the rest of the chain is its right side.
            let right = if op == ".." {
                self.expression(level)?
            } else {
                self.expression(level + 1)?
            };
            left = Expr::Binary(op, Box::new(left), Box::new(right), line);
        }
        Ok(left)
    }

    fn unary(&mut self) -> Parsed<Expr> {
        let line = self.line();
        // every value comes through here, and so the operators, which nest in each other as they do
        self.values += 1;
        if self.values > VALUES {
            return Err(LuaError::new("The expression is too long", line));
        }
        if self.is("-") || self.is("not") {
            let op = if self.is("-") { "-" } else { "not" };
            self.at += 1;
            return Ok(Expr::Unary(op.into(), Box::new(self.unary()?), line));
        }
        let base = self.primary()?;
        if self.is("^") {
            self.at += 1;
            return Ok(Expr::Binary("^".into(), Box::new(base), Box::new(self.unary()?), line));
        }
        Ok(base)
    }

    fn primary(&mut self) -> Parsed<Expr> {
        let line = self.line();
        let Some(token) = self.peek().cloned() else {
            return Err(LuaError::new("Expected a value before the end", line));
        };
        match &token.kind {
            Kind::Num(value) => {
                self.at += 1;
                return Ok(Expr::Value(Value::Num(*value)));
            }
            Kind::Str(value) => {
                self.at += 1;
                return Ok(Expr::Value(Value::Str(value.as_str().into())));
            }
            _ => {}
        }
        if self.is("true") || self.is("false") || self.is("nil") {
            self.at += 1;
            let value = match &token.kind {
                Kind::Name(v) if v == "nil" => Value::Nil,
                Kind::Name(v) => Value::Bool(v == "true"),
                _ => Value::Bool(false),
            };
            return Ok(Expr::Value(value));
        }
        if self.is("(") {
            self.at += 1;
            let inner = self.bracketed()?;
            self.expect(")")?;
            return Ok(inner);
        }
        let path = self.path()?;
        if self.is("(") {
            self.call(path, line)
        } else {
            Ok(Expr::Path(path, line))
        }
    }
}

/// A script read into what it does.
#[derive(Debug)]
pub struct Program {
    body: Vec<Stmt>,
}

/// A script read, or the first problem in it.
pub fn parse(source: &str) -> Result<Rc<Program>, LuaError> {
    let mut parser = Parser {
        tokens: tokenize(source)?,
        at: 0,
        values: 0,
        brackets: 0,
        blocks: 0,
    };
    let body = parser.block(&[])?;
    Ok(Rc::new(Program { body }))
}

/// One of a pose's three vectors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Xyz {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Xyz {
    pub fn of(vector: [f64; 3]) -> Self {
        Self {
            x: vector[0],
            y: vector[1],
            z: vector[2],
        }
    }

    pub fn array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    fn axis(&mut self, axis: &str) -> Option<&mut f64> {
        match axis {
            "x" => Some(&mut self.x),
            "y" => Some(&mut self.y),
            "z" => Some(&mut self.z),
            _ => None,
        }
    }
}

/// Where a running script's object stands, as `self` shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub position: Xyz,
    pub rotation: Xyz,
    pub scale: Xyz,
}

impl Pose {
    fn axis(&mut self, part: &str, axis: &str) -> Option<&mut f64> {
        match part {
            "position" => self.position.axis(axis),
            "rotation" => self.rotation.axis(axis),
            "scale" => self.scale.axis(axis),
            _ => None,
        }
    }
}

fn math(name: &str, args: &[f64]) -> Option<f64> {
    let first = args.first().copied().unwrap_or(f64::NAN);
    Some(match name {
        "sin" => first.sin(),
        "cos" => first.cos(),
        "abs" => first.abs(),
        "floor" => first.floor(),
        "sqrt" => first.sqrt(),
        // Math.min and Math.max: NaN when any is, and the sign of a zero kept
        "min" => args.iter().fold(f64::INFINITY, |a, &b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else if b < a || (b == 0.0 && a == 0.0 && b.is_sign_negative()) {
                b
            } else {
                a
            }
        }),
        "max" => args.iter().fold(f64::NEG_INFINITY, |a, &b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else if b > a || (b == 0.0 && a == 0.0 && b.is_sign_positive()) {
                b
            } else {
                a
            }
        }),
        "rad" => first * std::f64::consts::PI / 180.0,
        _ => return None,
    })
}

/// `a ** b` as JavaScript gives it, NaN where Rust's `powf` would say 1.
fn power(a: f64, b: f64) -> f64 {
    if b.is_nan() || (a.abs() == 1.0 && b.is_infinite()) {
        f64::NAN
    } else {
        a.powf(b)
    }
}

/// A value as `print` and `..` write it: a number to six places.
pub fn text(value: &Value) -> String {
    match value {
        Value::Nil => "nil".into(),
        Value::Num(n) if n.is_finite() && n.fract() == 0.0 => number_to_string(*n),
        Value::Num(n) => number_to_string(js_round(n * 1e6) / 1e6),
        Value::Str(s) => s.to_string(),
        Value::Bool(b) => b.to_string(),
    }
}

fn truthy(value: &Value) -> bool {
    !matches!(value, Value::Nil | Value::Bool(false))
}

/// `===` between two values.
fn strictly_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(a), Value::Num(b)) => a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Nil, Value::Nil) => true,
        _ => false,
    }
}

/// Where a statement reads and sets its names: the script's top (its own values), or a function's.
type Scope = Option<HashMap<String, Value>>;

/// One script running on one object: its own values, and its `update` if it has one.
#[derive(Debug)]
pub struct Run {
    program: Rc<Program>,
    locals: HashMap<String, Value>,
    functions: HashMap<String, Rc<Function>>,
    pub time: f64,
    pub pose: Pose,
    /// What `print` said since it was last taken.
    pub printed: Vec<String>,
    /// What the start or the update under way may still do.
    left: u32,
    depth: usize,
    /// The line it is at, for a bound met where no line is kept.
    line: usize,
}

impl Run {
    pub fn new(program: Rc<Program>, pose: Pose) -> Self {
        Self {
            program,
            locals: HashMap::new(),
            functions: HashMap::new(),
            time: 0.0,
            pose,
            printed: Vec::new(),
            left: 0,
            depth: 0,
            line: 1,
        }
    }

    /// Does `what` within the bounds of one start or update and what `work` has left.
    fn bounded(
        &mut self,
        work: &mut Work,
        what: impl FnOnce(&mut Self) -> Result<(), LuaError>,
    ) -> Result<(), LuaError> {
        let given = STEPS.min(work.0);
        self.left = given;
        self.depth = 0;
        let result = what(self);
        work.0 -= given - self.left;
        result
    }

    /// Goes one deeper, or stops the script.
    fn deeper(&mut self) -> Result<(), LuaError> {
        self.depth += 1;
        if self.depth > DEPTH {
            return Err(LuaError::new("Functions call each other too deep", self.line));
        }
        Ok(())
    }

    /// Takes `steps` of what is left, or stops the script.
    fn spend(&mut self, steps: usize) -> Result<(), LuaError> {
        match u32::try_from(steps).ok().and_then(|steps| self.left.checked_sub(steps)) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => {
                self.left = 0;
                Err(LuaError::new("Too much work for one frame", self.line))
            }
        }
    }

    /// A text the script made, no longer than one may be.
    fn written(&mut self, text: String) -> Result<String, LuaError> {
        if text.len() > TEXT {
            return Err(LuaError::new("The text is too long", self.line));
        }
        self.spend(text.len() / 64)?;
        Ok(text)
    }

    /// Runs the script's top: its values set, its prints said and its functions kept.
    pub fn start(&mut self, work: &mut Work) -> Result<(), LuaError> {
        let program = self.program.clone();
        self.bounded(work, |run| run.exec(&program.body, &mut None))
    }

    /// Calls `update(dt)`, when the script has one.
    pub fn update(&mut self, dt: f64, work: &mut Work) -> Result<(), LuaError> {
        let Some(update) = self.functions.get("update").cloned() else {
            return Ok(());
        };
        let scope = update
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| (param.clone(), if index == 0 { Value::Num(dt) } else { Value::Nil }))
            .collect();
        self.bounded(work, |run| run.exec(&update.body, &mut Some(scope)))
    }

    pub fn has_update(&self) -> bool {
        self.functions.contains_key("update")
    }

    fn scope_has(&self, scope: &Scope, name: &str) -> bool {
        scope.as_ref().unwrap_or(&self.locals).contains_key(name)
    }

    fn scope_set(&mut self, scope: &mut Scope, name: &str, value: Value) {
        scope
            .as_mut()
            .unwrap_or(&mut self.locals)
            .insert(name.to_owned(), value);
    }

    fn exec(&mut self, body: &[Stmt], scope: &mut Scope) -> Result<(), LuaError> {
        self.deeper()?;
        for stmt in body {
            self.spend(1)?;
            match stmt {
                Stmt::Local(name, value) => {
                    let value = self.eval(value, scope)?;
                    self.scope_set(scope, name, value);
                }
                Stmt::Function(name, function) => {
                    self.functions.insert(name.clone(), function.clone());
                }
                Stmt::Call(call) => {
                    self.eval(call, scope)?;
                }
                Stmt::If(branches, otherwise) => {
                    let mut chosen = otherwise;
                    for (test, body) in branches {
                        if truthy(&self.eval(test, scope)?) {
                            chosen = body;
                            break;
                        }
                    }
                    self.exec(chosen, scope)?;
                }
                Stmt::Set(path, value, line) => {
                    let value = self.eval(value, scope)?;
                    self.assign(path, value, scope, *line)?;
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn assign(&mut self, path: &[String], value: Value, scope: &mut Scope, line: usize) -> Result<(), LuaError> {
        if let [head] = path {
            if self.scope_has(scope, head) {
                self.scope_set(scope, head, value);
            } else if self.locals.contains_key(head) {
                self.locals.insert(head.clone(), value);
            } else {
                return Err(LuaError::new(
                    format!("\"{head}\" is not declared: write local {head} = ..."),
                    line,
                ));
            }
            return Ok(());
        }
        if let [head, part, axis] = path
            && head == "self"
            && let Some(slot) = self.pose.axis(part, axis)
        {
            match value {
                Value::Num(n) if n.is_finite() => {
                    *slot = n;
                    return Ok(());
                }
                _ => return Err(LuaError::new(format!("self.{part}.{axis} takes a number"), line)),
            }
        }
        Err(LuaError::new(format!("Cannot set {}", path.join(".")), line))
    }

    fn read(&mut self, path: &[String], scope: &Scope, line: usize) -> Result<Value, LuaError> {
        if let [head] = path {
            if let Some(value) = scope.as_ref().unwrap_or(&self.locals).get(head) {
                return Ok(value.clone());
            }
            if let Some(value) = self.locals.get(head) {
                return Ok(value.clone());
            }
            if head == "time" {
                return Ok(Value::Num(self.time));
            }
            return Err(LuaError::new(format!("\"{head}\" is not declared"), line));
        }
        if let [head, part] = path
            && head == "math"
            && part == "pi"
        {
            return Ok(Value::Num(std::f64::consts::PI));
        }
        if let [head, part, axis] = path
            && head == "self"
            && let Some(slot) = self.pose.axis(part, axis)
        {
            return Ok(Value::Num(*slot));
        }
        Err(LuaError::new(format!("Cannot read {}", path.join(".")), line))
    }

    fn eval(&mut self, expr: &Expr, scope: &mut Scope) -> Result<Value, LuaError> {
        self.deeper()?;
        let value = self.value(expr, scope)?;
        self.depth -= 1;
        Ok(value)
    }

    fn value(&mut self, expr: &Expr, scope: &mut Scope) -> Result<Value, LuaError> {
        if let Expr::Path(_, line) | Expr::Call(_, _, line) | Expr::Unary(_, _, line) | Expr::Binary(_, _, _, line) =
            expr
        {
            self.line = *line;
        }
        self.spend(1)?;
        match expr {
            Expr::Value(value) => Ok(value.clone()),
            Expr::Path(path, line) => self.read(path, scope, *line),
            Expr::Call(path, args, line) => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg, scope)?);
                }
                if let Some(value) = self.built_in(path, &values, *line)? {
                    return Ok(value);
                }
                if path.len() == 1
                    && let Some(own) = self.functions.get(&path[0]).cloned()
                {
                    let inner = own
                        .params
                        .iter()
                        .enumerate()
                        .map(|(index, param)| (param.clone(), values.get(index).cloned().unwrap_or(Value::Nil)))
                        .collect();
                    self.exec(&own.body, &mut Some(inner))?;
                    return Ok(Value::Nil);
                }
                Err(LuaError::new(format!("There is no function {}", path.join(".")), *line))
            }
            Expr::Unary(op, operand, line) => {
                let value = self.eval(operand, scope)?;
                if op == "not" {
                    Ok(Value::Bool(!truthy(&value)))
                } else {
                    Ok(Value::Num(-self.number(&value, *line)?))
                }
            }
            Expr::Binary(op, left, right, line) => {
                if op == "and" {
                    let left = self.eval(left, scope)?;
                    return if truthy(&left) {
                        self.eval(right, scope)
                    } else {
                        Ok(left)
                    };
                }
                if op == "or" {
                    let left = self.eval(left, scope)?;
                    return if truthy(&left) {
                        Ok(left)
                    } else {
                        self.eval(right, scope)
                    };
                }
                let left = self.eval(left, scope)?;
                let right = self.eval(right, scope)?;
                self.combined(op, &left, &right, *line)
            }
        }
    }

    /// What `print`, `tostring` and the `math` functions give; none for another function.
    fn built_in(&mut self, path: &[String], values: &[Value], line: usize) -> Result<Option<Value>, LuaError> {
        match path {
            [name] if name == "print" => {
                let said: Vec<String> = values.iter().map(text).collect();
                let said = self.written(said.join("\t"))?;
                self.printed.push(said);
                Ok(Some(Value::Nil))
            }
            [name] if name == "tostring" => {
                let said = text(values.first().unwrap_or(&Value::Nil));
                Ok(Some(Value::Str(said.into())))
            }
            [of, name] if of == "math" && math(name, &[]).is_some() => {
                let mut numbers = Vec::with_capacity(values.len());
                for value in values {
                    numbers.push(self.number(value, line)?);
                }
                Ok(Some(Value::Num(math(name, &numbers).unwrap_or(f64::NAN))))
            }
            _ => Ok(None),
        }
    }

    /// Two values under any operator but `and` and `or`, which may leave the second unread.
    fn combined(&mut self, op: &str, left: &Value, right: &Value, line: usize) -> Result<Value, LuaError> {
        match op {
            ".." => return Ok(Value::Str(self.written(text(left) + &text(right))?.into())),
            "==" => return Ok(Value::Bool(strictly_equal(left, right))),
            "~=" => return Ok(Value::Bool(!strictly_equal(left, right))),
            _ => {}
        }
        let a = self.number(left, line)?;
        let b = self.number(right, line)?;
        Ok(match op {
            "+" => Value::Num(a + b),
            "-" => Value::Num(a - b),
            "*" => Value::Num(a * b),
            "/" => Value::Num(a / b),
            "%" => Value::Num(a - (a / b).floor() * b),
            "^" => Value::Num(power(a, b)),
            "<" => Value::Bool(a < b),
            ">" => Value::Bool(a > b),
            "<=" => Value::Bool(a <= b),
            _ => Value::Bool(a >= b),
        })
    }

    fn number(&mut self, value: &Value, line: usize) -> Result<f64, LuaError> {
        if let Value::Str(text) = value {
            self.spend(text.len() / 64)?;
        }
        match value {
            Value::Num(n) => Ok(*n),
            Value::Str(s) if !trim(s).is_empty() && number_of_text(s).is_finite() => Ok(number_of_text(s)),
            other => {
                let kind = match other {
                    Value::Nil => "nil",
                    Value::Str(_) => "string",
                    Value::Bool(_) => "boolean",
                    Value::Num(_) => "number",
                };
                Err(LuaError::new(format!("Expected a number, found {kind}"), line))
            }
        }
    }
}

/// The first problem in a script, or none.
pub fn problem_of(source: &str) -> Option<LuaError> {
    parse(source).err()
}

/// Where a line starts, as a multiline `^` finds it: the start, and after each line's end.
fn line_starts(source: &str) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(0).chain(
        source
            .char_indices()
            .filter(|(_, c)| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
            .map(|(at, c)| at + c.len_utf8()),
    )
}

/// Where `local <name> = ` ends and the number after it, at the line starting at `at`, as
/// `/^(local\s+<name>\s*=\s*)(-?[0-9.]+)/m` finds them.
fn local_at(source: &str, at: usize, name: &str) -> Option<(usize, usize)> {
    let rest = source[at..].strip_prefix("local")?;
    let spaced = rest.len() - rest.trim_start_matches(is_space).len();
    if spaced == 0 {
        return None;
    }
    let rest = rest[spaced..].strip_prefix(name)?;
    let rest = rest.trim_start_matches(is_space).strip_prefix('=')?;
    let rest = rest.trim_start_matches(is_space);
    let start = source.len() - rest.len();
    let sign = usize::from(rest.starts_with('-'));
    let figures = rest[sign..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .count();
    if figures == 0 {
        return None;
    }
    Some((start, start + sign + figures))
}

/// The number a top-level `local <name> = <number>` sets, for the chat to read and change.
pub fn local_number(source: &str, name: &str) -> Option<f64> {
    line_starts(source)
        .find_map(|at| local_at(source, at, name))
        .map(|(start, end)| number_of_text(&source[start..end]))
}

/// The script with a top-level `local <name> = <number>` set to `value`.
pub fn set_local_number(source: &str, name: &str, value: f64) -> String {
    match line_starts(source).find_map(|at| local_at(source, at, name)) {
        Some((start, end)) => format!("{}{}{}", &source[..start], number_to_string(value), &source[end..]),
        None => source.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> Run {
        let mut run = Run::new(parse(source).expect("it reads"), Pose::default());
        run.start(&mut Work::default()).expect("it starts");
        run
    }

    #[test]
    fn concatenation_and_numbers_print_as_the_web_writes_them() {
        let run = run("local a = 1 / 3\nprint(\"a \" .. a .. \" b\", 2 ^ 10, -2 ^ 2, 7 % -3)");
        assert_eq!(run.printed, vec!["a 0.333333 b\t1024\t-4\t-2"]);
    }

    #[test]
    fn a_problem_says_its_line() {
        let error = problem_of("local a = 1\nif a then\nprint(a)\n").expect("a problem");
        assert_eq!(error.message, "Expected \"end\" before the end");
        assert_eq!(error.line, 3);
        assert_eq!(
            problem_of("x = 'a\n'").map(|e| e.message),
            Some("A string is not closed".into())
        );
        assert_eq!(problem_of("a = {}").map(|e| e.message), Some("Unexpected \"{\"".into()));
    }

    /// What stops a script as it starts.
    fn stopped(source: &str) -> LuaError {
        let mut run = Run::new(parse(source).expect("it reads"), Pose::default());
        run.start(&mut Work::default()).expect_err("it is stopped")
    }

    #[test]
    fn no_script_runs_without_end() {
        let error = stopped("function again()\n  again()\nend\nagain()");
        assert_eq!(error, LuaError::new("Functions call each other too deep", 2));
        // two calls each time: not deep, but two to the power of 50 of them
        let doubled = "function f(n)\n  if n > 0 then\n    f(n - 1)\n    f(n - 1)\n  end\nend\nf(50)";
        assert_eq!(stopped(doubled).message, "Too much work for one frame");
        let grown = "local s = '0123456789'\nfunction f(n)\n  s = s .. s\n  if n > 0 then f(n - 1) end\nend\nf(20)";
        assert_eq!(stopped(grown), LuaError::new("The text is too long", 3));
    }

    /// Runs `what` on a stack of a megabyte, the least a window's thread has (on Windows).
    fn on_a_small_stack(what: impl FnOnce() + Send + 'static) {
        let thread = std::thread::Builder::new().stack_size(1 << 20).spawn(what);
        thread.expect("a thread starts").join().expect("it holds");
    }

    #[test]
    fn a_function_calls_itself_as_deep_as_it_may() {
        on_a_small_stack(deep_calls);
    }

    fn deep_calls() {
        let count = |to: usize| {
            format!("local n = 0\nfunction f()\n  n = n + 1\n  if n < {to} then f() end\nend\nf()\nprint(n)")
        };
        assert_eq!(run(&count(60)).printed, ["60"]);
        assert_eq!(stopped(&count(70)).message, "Functions call each other too deep");
        // each call at the end of the longest expression a script may hold
        let deep = VALUES - 4;
        let nots = format!("function f()\n  local a = {}f()\nend\nf()", "not ".repeat(deep));
        assert_eq!(stopped(&nots).message, "Functions call each other too deep");
    }

    #[test]
    fn a_script_is_written_no_deeper_than_can_be_read() {
        on_a_small_stack(deep_sources);
    }

    fn deep_sources() {
        let brackets = format!("local a = {}1{}", "(".repeat(100_000), ")".repeat(100_000));
        let sum = format!("local a = 1{}", " + 1".repeat(100_000));
        let nots = format!("local a = {}1", "not ".repeat(100_000));
        assert_eq!(
            problem_of(&brackets),
            Some(LuaError::new("Too many brackets in each other", 1))
        );
        for source in [sum, nots] {
            assert_eq!(
                problem_of(&source),
                Some(LuaError::new("The expression is too long", 1))
            );
        }
        let blocks = "if 1 then\n".repeat(100_000);
        assert_eq!(
            problem_of(&blocks).map(|error| error.message),
            Some("Too many blocks in each other".into())
        );
    }

    #[test]
    fn the_scripts_of_a_frame_share_its_work() {
        let source = "function f(n)\n  if n > 0 then f(n - 1) end\nend\nfunction update()\n  f(60) f(60) f(60)\nend";
        let mut work = Work::default();
        let mut left = Vec::new();
        for _ in 0..200 {
            let mut one = run(source);
            left.push(one.update(0.1, &mut work).is_ok());
        }
        assert!(left[0] && !left[199]);
        assert!(run(source).update(0.1, &mut Work::default()).is_ok());
    }

    #[test]
    fn a_local_number_is_read_and_set() {
        let source = "-- top\nlocal speed = 40 -- degrees\n";
        assert_eq!(local_number(source, "speed"), Some(40.0));
        assert_eq!(local_number(source, "spee"), None);
        assert_eq!(
            set_local_number(source, "speed", 80.5),
            "-- top\nlocal speed = 80.5 -- degrees\n"
        );
    }
}
