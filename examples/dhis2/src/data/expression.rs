//! The simulated server's reading of its two expression languages, after the web's
//! `data/expression.ts`: a tokenizer and a parser for the subset the example runs. `evaluate` works
//! a tree out and `check` says what is wrong with one.
//!
//! Every place in an expression counts UTF-16 units from its start, as the web's string indexes do.
//!
//! An expression is typed or pasted by a person, so its length and its nesting have a most. The
//! tree lies in one list, its nodes naming each other by their places: a sum of thousands of terms
//! is a tree as deep, and is walked, worked out and dropped without recursion.

use crate::js::{is_space, number_of_text};

/// The most UTF-16 units an expression may have.
pub const LONGEST: usize = 20_000;
/// The most parentheses, calls and signs within each other.
pub const DEEPEST: usize = 100;
/// The most steps down a tree, a flat chain of operators being one.
const TALLEST: usize = 300;

/// The two languages: aggregate expressions (indicators, validation rules) and program rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    Expression,
    Rule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub from: usize,
    pub to: usize,
}

/// What an item names: `#{}` a data element (or a rule variable), `A{}` an attribute, `C{}` a
/// constant, `R{}` a reporting rate, `I{}` a program indicator, `D{}` a program data element,
/// `N{}` an indicator, `OUG{}` an organization unit group, `V{}` a program variable, `[days]` the
/// days in the period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Hash,
    A,
    C,
    R,
    I,
    D,
    N,
    Oug,
    V,
    Days,
}

impl ItemKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Hash => "#",
            Self::A => "A",
            Self::C => "C",
            Self::R => "R",
            Self::I => "I",
            Self::D => "D",
            Self::N => "N",
            Self::Oug => "OUG",
            Self::V => "V",
            Self::Days => "days",
        }
    }

    fn of(unit: u16) -> Option<Self> {
        Some(match u8::try_from(unit).ok()? {
            b'#' => Self::Hash,
            b'A' => Self::A,
            b'C' => Self::C,
            b'R' => Self::R,
            b'I' => Self::I,
            b'D' => Self::D,
            b'N' => Self::N,
            b'V' => Self::V,
            _ => return None,
        })
    }
}

/// A binary operator, `and` and `or` read as `&&` and `||`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    More,
    AtMost,
    AtLeast,
    Plus,
    Minus,
    Times,
    Over,
    Modulo,
    Power,
}

impl BinaryOp {
    fn of(text: &str) -> Option<Self> {
        Some(match text {
            "||" | "or" => Self::Or,
            "&&" | "and" => Self::And,
            "==" => Self::Equal,
            "!=" => Self::NotEqual,
            "<" => Self::Less,
            ">" => Self::More,
            "<=" => Self::AtMost,
            ">=" => Self::AtLeast,
            "+" => Self::Plus,
            "-" => Self::Minus,
            "*" => Self::Times,
            "/" => Self::Over,
            "%" => Self::Modulo,
            "^" => Self::Power,
            _ => return None,
        })
    }

    pub fn sign(self) -> &'static str {
        match self {
            Self::Or => "||",
            Self::And => "&&",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::More => ">",
            Self::AtMost => "<=",
            Self::AtLeast => ">=",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Times => "*",
            Self::Over => "/",
            Self::Modulo => "%",
            Self::Power => "^",
        }
    }

    fn precedence(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::Equal | Self::NotEqual => 3,
            Self::Less | Self::More | Self::AtMost | Self::AtLeast => 4,
            Self::Plus | Self::Minus => 5,
            Self::Times | Self::Over | Self::Modulo => 6,
            Self::Power => 8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Minus,
    Plus,
    Not,
}

impl UnaryOp {
    fn of(text: &str) -> Option<Self> {
        Some(match text {
            "-" => Self::Minus,
            "+" => Self::Plus,
            "!" | "not" => Self::Not,
            _ => return None,
        })
    }

    pub fn sign(self) -> &'static str {
        match self {
            Self::Minus => "-",
            Self::Plus => "+",
            Self::Not => "!",
        }
    }
}

/// A node by its place in its tree.
pub type NodeId = usize;

#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    Number(f64),
    Text(String),
    Boolean(bool),
    Item {
        kind: ItemKind,
        body: String,
    },
    Name(String),
    Call {
        name: String,
        args: Vec<NodeId>,
        name_span: Span,
    },
    /// A function written after a value and a dot, such as `.periodOffset(-1)`.
    After {
        name: String,
        target: NodeId,
        args: Vec<NodeId>,
        name_span: Span,
    },
    Unary {
        op: UnaryOp,
        arg: NodeId,
    },
    Binary {
        op: BinaryOp,
        left: NodeId,
        right: NodeId,
    },
}

/// A node with the span it was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub span: Span,
    pub kind: NodeKind,
}

/// An expression as read.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    nodes: Vec<Node>,
    root: NodeId,
}

impl Tree {
    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    /// Every node, the root first and each before those it holds.
    pub fn walk(&self) -> impl Iterator<Item = &Node> {
        let mut waiting = vec![self.root];
        std::iter::from_fn(move || {
            let node = self.node(waiting.pop()?);
            match &node.kind {
                NodeKind::Call { args, .. } => waiting.extend(args.iter().rev()),
                NodeKind::After { target, args, .. } => {
                    waiting.extend(args.iter().rev());
                    waiting.push(*target);
                }
                NodeKind::Unary { arg, .. } => waiting.push(*arg),
                NodeKind::Binary { left, right, .. } => waiting.extend([*right, *left]),
                _ => {}
            }
            Some(node)
        })
    }
}

/// Where an expression cannot be read, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpressionError {
    pub message: String,
    pub span: Span,
}

fn fail<T>(message: impl Into<String>, from: usize, to: usize) -> Result<T, ExpressionError> {
    Err(ExpressionError {
        message: message.into(),
        span: Span { from, to },
    })
}

#[derive(Clone, Debug, PartialEq)]
enum TokenKind {
    Number(f64),
    Text(String),
    Item(ItemKind, String),
    Name(String),
    Op(&'static str),
    End,
}

#[derive(Clone, Debug, PartialEq)]
struct Token {
    span: Span,
    kind: TokenKind,
}

impl Token {
    /// The text an operator or a name is written with.
    fn word(&self) -> Option<&str> {
        match &self.kind {
            TokenKind::Op(text) => Some(text),
            TokenKind::Name(text) => Some(text),
            _ => None,
        }
    }
}

const OPERATORS: [&str; 19] = [
    "&&", "||", "==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "%", "^", "!", "(", ")", ",", ".",
];

fn written(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

fn starts(units: &[u16], at: usize, what: &str) -> bool {
    let rest = units.get(at..).unwrap_or_default();
    rest.len() >= what.len() && what.bytes().zip(rest).all(|(byte, unit)| u16::from(byte) == *unit)
}

fn unit_is(units: &[u16], at: usize, test: impl Fn(char) -> bool) -> bool {
    let unit = units.get(at).and_then(|unit| char::from_u32(u32::from(*unit)));
    unit.is_some_and(test)
}

/// Where the run of units that pass `test` from `at` ends.
fn past(units: &[u16], mut at: usize, test: impl Fn(char) -> bool) -> usize {
    while unit_is(units, at, &test) {
        at += 1;
    }
    at
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

/// Where a number at `at` ends, as `(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?` matches it.
fn number_end(units: &[u16], at: usize) -> Option<usize> {
    let mut end = past(units, at, is_digit);
    let dot = unit_is(units, end, |c| c == '.');
    if dot && (end > at || unit_is(units, end + 1, is_digit)) {
        end = past(units, end + 1, is_digit);
    }
    if end == at {
        return None;
    }
    if unit_is(units, end, |c| matches!(c, 'e' | 'E')) {
        let sign = unit_is(units, end + 1, |c| matches!(c, '+' | '-'));
        let digits = end + 1 + usize::from(sign);
        if unit_is(units, digits, is_digit) {
            end = past(units, digits, is_digit);
        }
    }
    Some(end)
}

/// Where a name at `at` ends, as `(?:d2:)?[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*` matches it.
fn name_end(units: &[u16], at: usize) -> Option<usize> {
    let from = |start: usize| {
        if !unit_is(units, start, is_name_start) {
            return None;
        }
        let mut end = past(units, start, is_word);
        while unit_is(units, end, |c| c == '.') && unit_is(units, end + 1, is_name_start) {
            end = past(units, end + 1, is_word);
        }
        Some(end)
    };
    let prefix = if starts(units, at, "d2:") { 3 } else { 0 };
    from(at + prefix).or_else(|| from(at))
}

/// The tokens of an expression, comments and spaces left out.
fn tokenize(source: &str) -> Result<Vec<Token>, ExpressionError> {
    let units: Vec<u16> = source.encode_utf16().collect();
    let len = units.len();
    if len > LONGEST {
        let message = format!("The expression is longer than the {LONGEST} characters this server reads.");
        return fail(message, LONGEST, len);
    }
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < len {
        if unit_is(&units, at, is_space) {
            at = past(&units, at, is_space);
            continue;
        }
        if starts(&units, at, "/*") {
            let Some(end) = (at + 2..len).find(|end| starts(&units, *end, "*/")) else {
                return fail("The comment is not closed with */.", at, len);
            };
            at = end + 2;
            continue;
        }
        if starts(&units, at, "//") {
            let line = units[at..].iter().position(|unit| *unit == u16::from(b'\n'));
            at = line.map_or(len, |line| at + line);
            continue;
        }
        let from = at;
        let item = if starts(&units, at, "OUG{") {
            Some(ItemKind::Oug)
        } else {
            ItemKind::of(units[at]).filter(|_| starts(&units, at + 1, "{"))
        };
        let kind = if let Some(kind) = item {
            let open = at + kind.key().len() + 1;
            let ends = |unit: &u16| *unit == u16::from(b'}') || *unit == u16::from(b'\n');
            let end = units[open..].iter().position(ends).map_or(len, |end| open + end);
            if !starts(&units, end, "}") {
                return fail(format!("The braces of {}{{ are not closed.", kind.key()), at, end);
            }
            at = end + 1;
            TokenKind::Item(kind, written(&units[open..end]))
        } else if starts(&units, at, "[days]") {
            at += 6;
            TokenKind::Item(ItemKind::Days, String::new())
        } else if unit_is(&units, at, |c| matches!(c, '\'' | '"')) {
            let mut text = Vec::new();
            at += 1;
            while at < len && units[at] != units[from] {
                if units[at] == u16::from(b'\\') && at + 1 < len {
                    at += 1;
                }
                text.push(units[at]);
                at += 1;
            }
            if at >= len {
                return fail("The text is not closed with its quote.", from, len);
            }
            at += 1;
            TokenKind::Text(written(&text))
        } else if let Some(end) = number_end(&units, at) {
            at = end;
            TokenKind::Number(number_of_text(&written(&units[from..end])))
        } else if let Some(end) = name_end(&units, at) {
            at = end;
            TokenKind::Name(written(&units[from..end]))
        } else if let Some(op) = OPERATORS.iter().find(|op| starts(&units, at, op)) {
            at += op.len();
            TokenKind::Op(op)
        } else {
            let stray = written(&units[at..=at]);
            return fail(format!("\"{stray}\" has no meaning here."), at, at + 1);
        };
        let span = Span { from, to: at };
        tokens.push(Token { span, kind });
    }
    tokens.push(Token {
        span: Span { from: len, to: len },
        kind: TokenKind::End,
    });
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    /// How many expressions the one being read is inside.
    depth: usize,
    nodes: Vec<Node>,
    /// How far down each node goes as it is worked out.
    heights: Vec<usize>,
}

type Parsed<T = NodeId> = Result<T, ExpressionError>;

fn too_deep(span: Span) -> Parsed {
    let message = format!("This nests deeper than the {DEEPEST} levels this server reads.");
    fail(message, span.from, span.to)
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.at]
    }

    /// The token here, stepped past; the end stays.
    fn next(&mut self) -> Token {
        let token = self.tokens[self.at].clone();
        if token.kind != TokenKind::End {
            self.at += 1;
        }
        token
    }

    fn is(&self, text: &str) -> bool {
        self.peek().word() == Some(text)
    }

    fn put(&mut self, from: usize, to: usize, height: usize, kind: NodeKind) -> Parsed {
        let span = Span { from, to };
        if height > TALLEST {
            return too_deep(span);
        }
        self.nodes.push(Node { span, kind });
        self.heights.push(height);
        Ok(self.nodes.len() - 1)
    }

    fn tallest(&self, of: &[NodeId]) -> usize {
        of.iter().map(|id| self.heights[*id]).max().unwrap_or(0)
    }

    fn expect(&mut self, text: &str, what: &str) -> Parsed<Token> {
        if self.is(text) {
            return Ok(self.next());
        }
        let token = self.peek();
        let message = if token.kind == TokenKind::End {
            format!("{what} is missing at the end.")
        } else {
            format!("{what} was expected here.")
        };
        fail(message, token.span.from, token.span.to)
    }

    fn expression(&mut self, least: u8) -> Parsed {
        if self.depth >= DEEPEST {
            return too_deep(self.peek().span);
        }
        self.depth += 1;
        let read = self.chain(least);
        self.depth -= 1;
        read
    }

    fn chain(&mut self, least: u8) -> Parsed {
        let mut left = self.unary()?;
        loop {
            let op = self.peek().word().and_then(BinaryOp::of);
            let Some(op) = op.filter(|op| op.precedence() >= least) else {
                return Ok(left);
            };
            self.next();
            let right = self.expression(op.precedence() + u8::from(op != BinaryOp::Power))?;
            let chained = matches!(self.nodes[left].kind, NodeKind::Binary { .. });
            let height = (self.heights[left] + usize::from(!chained)).max(self.heights[right] + 1);
            let (from, to) = (self.nodes[left].span.from, self.nodes[right].span.to);
            left = self.put(from, to, height, NodeKind::Binary { op, left, right })?;
        }
    }

    fn unary(&mut self) -> Parsed {
        let token = self.peek();
        let from = token.span.from;
        if let Some(op) = token.word().and_then(UnaryOp::of) {
            self.next();
            let arg = self.expression(7)?;
            let (to, height) = (self.nodes[arg].span.to, self.heights[arg] + 1);
            return self.put(from, to, height, NodeKind::Unary { op, arg });
        }
        let primary = self.primary()?;
        self.postfix(primary)
    }

    /// The arguments between parentheses, and where they close.
    fn args(&mut self) -> Parsed<(Vec<NodeId>, usize)> {
        self.expect("(", "An opening parenthesis")?;
        let mut list = Vec::new();
        if !self.is(")") {
            loop {
                list.push(self.expression(1)?);
                if !self.is(",") {
                    break;
                }
                self.next();
            }
        }
        let close = self.expect(")", "A closing parenthesis")?;
        Ok((list, close.span.to))
    }

    fn postfix(&mut self, mut target: NodeId) -> Parsed {
        while self.peek().kind == TokenKind::Op(".")
            && let Some(Token {
                span,
                kind: TokenKind::Name(name),
            }) = self.tokens.get(self.at + 1).cloned()
        {
            self.at += 2;
            let (args, to) = self.args()?;
            let height = self.heights[target].max(self.tallest(&args)) + 1;
            let from = self.nodes[target].span.from;
            let kind = NodeKind::After {
                name: format!(".{name}"),
                target,
                args,
                name_span: Span {
                    from: span.from - 1,
                    to: span.to,
                },
            };
            target = self.put(from, to, height, kind)?;
        }
        Ok(target)
    }

    fn primary(&mut self) -> Parsed {
        let first = self.at == 0;
        let Token { span, kind } = self.next();
        let Span { from, to } = span;
        match kind {
            TokenKind::Number(value) => self.put(from, to, 1, NodeKind::Number(value)),
            TokenKind::Text(value) => self.put(from, to, 1, NodeKind::Text(value)),
            TokenKind::Item(kind, body) => self.put(from, to, 1, NodeKind::Item { kind, body }),
            TokenKind::Name(name) if name == "true" || name == "false" => {
                self.put(from, to, 1, NodeKind::Boolean(name == "true"))
            }
            TokenKind::Name(name) if self.is("(") => {
                let (args, end) = self.args()?;
                let height = self.tallest(&args) + 1;
                let kind = NodeKind::Call {
                    name,
                    args,
                    name_span: span,
                };
                self.put(from, end, height, kind)
            }
            TokenKind::Name(name) => self.put(from, to, 1, NodeKind::Name(name)),
            TokenKind::Op("(") => {
                let inner = self.expression(1)?;
                let to = self.expect(")", "A closing parenthesis")?.span.to;
                self.nodes[inner].span = Span { from, to };
                Ok(inner)
            }
            TokenKind::Op(text) => fail(format!("\"{text}\" cannot start a value."), from, to),
            TokenKind::End if first => fail("The expression is empty.", from, to),
            TokenKind::End => fail("A value is missing at the end.", from, to),
        }
    }
}

/// An expression as a tree, or where it cannot be read.
pub fn parse(source: &str) -> Result<Tree, ExpressionError> {
    let mut parser = Parser {
        tokens: tokenize(source)?,
        at: 0,
        depth: 0,
        nodes: Vec::new(),
        heights: Vec::new(),
    };
    let root = parser.expression(1)?;
    let left = parser.peek();
    if left.kind != TokenKind::End {
        let end = parser.tokens.last().map_or(left.span.to, |end| end.span.to);
        return fail("This is left over after the expression ends.", left.span.from, end);
    }
    Ok(Tree {
        nodes: parser.nodes,
        root,
    })
}

/// The text with each closed block comment left out; an unclosed one stays.
pub fn without_block_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("/*")
        && let Some((_, after)) = comment.split_once("*/")
    {
        out.push_str(before);
        rest = after;
    }
    out + rest
}

/// The source with each item written by `name`, as the server describes an expression in words.
pub fn describe(source: &str, name: impl Fn(ItemKind, &str) -> Option<String>) -> String {
    let Ok(tokens) = tokenize(source) else {
        return source.to_owned();
    };
    let units: Vec<u16> = source.encode_utf16().collect();
    let mut out = String::new();
    let mut at = 0;
    for token in &tokens {
        if let TokenKind::Item(kind, body) = &token.kind
            && let Some(said) = name(*kind, body)
        {
            out.push_str(&written(&units[at..token.span.from]));
            out.push_str(&said);
            at = token.span.to;
        }
    }
    out.push_str(&written(&units[at..]));
    let plain = without_block_comments(&out);
    let lines = plain
        .split('\n')
        .map(|line| line.split("//").next().unwrap_or_default());
    let words = lines
        .flat_map(|line| line.split(is_space))
        .filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}
