//! An expression read into a tree as the grammar of the `fhirpath` package reads it, and refused in
//! ANTLR's words: each rule is a function here, and an error is told and gotten over as ANTLR's
//! default strategy does it (one token left out or taken as there, else on to a token that can
//! follow), so that every error after the first is the web's too.

use super::lex::*;

/// How deep parentheses, arguments, indexes and signs may nest.
const MAX_DEPTH: usize = 64;

/// An expression read. What is written in a row (a path, operators of one side) is kept in a row,
/// so that a long expression is not a deep one.
#[derive(Clone, Debug)]
pub enum Expr {
    /// `{}`.
    Null,
    Bool(bool),
    Text(String),
    Number(String),
    Long(String),
    Date(String),
    DateTime(String),
    Time(String),
    /// Its unit as it is written, a UCUM code in its quotes.
    Quantity(String, Option<String>),
    This,
    Index,
    Total,
    /// `%name`.
    Constant(String),
    /// A name at the start of a path, and whether it stands within a function's arguments.
    Root(String, bool),
    Call(Call),
    /// `Type { element: value }`, which this engine does not make.
    Selector,
    Path(Box<Expr>, Vec<Step>),
    /// A sign, its operand, and where the sign stands, as `line:column` from 1.
    Sign(char, Box<Expr>, String),
    Ops(Box<Expr>, Vec<Op>),
}

/// A function and its arguments.
#[derive(Clone, Debug)]
pub struct Call {
    pub name: String,
    pub args: Vec<Arg>,
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub expr: Expr,
    /// The argument as it is written, for one that names a type.
    pub text: String,
    /// `desc` after a key of `sort`.
    pub descending: bool,
}

/// What follows in a path.
#[derive(Clone, Debug)]
pub enum Step {
    Member(String),
    Call(Call),
    This,
    Index,
    Total,
    At(Expr),
}

/// An operator and what stands to its right.
#[derive(Clone, Debug)]
pub enum Op {
    Infix(&'static str, Expr),
    /// `is` or `as` a type.
    Type(&'static str, String),
}

/// A set of token types, with one more member for the end of the rule.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Set(u128);

const END: Set = Set(1 << 127);

const fn set(kinds: &[Kind]) -> Set {
    let mut bits = 0;
    let mut at = 0;
    while at < kinds.len() {
        bits |= 1 << kinds[at];
        at += 1;
    }
    Set(bits)
}

impl Set {
    const fn and(self, other: Set) -> Set {
        Set(self.0 | other.0)
    }

    const fn has(self, kind: Kind) -> bool {
        self.0 & (1 << kind) != 0
    }

    const fn ends(self) -> bool {
        self.0 & END.0 != 0
    }

    const fn without_end(self) -> Set {
        Set(self.0 & !END.0)
    }

    fn words(self) -> String {
        let names: Vec<String> = (0..127).filter(|kind| self.has(*kind)).map(kind_name).collect();
        match names.as_slice() {
            [one] => one.clone(),
            _ => format!("{{{}}}", names.join(", ")),
        }
    }
}

const NAMES: Set = set(&[AS, IS, 22, 23, SORT, ASC, DESC, IDENTIFIER, DELIMITED]);
const INVOCATIONS: Set = NAMES.and(set(&[THIS, INDEX, TOTAL, SORT_QUOTED]));
const STARTS: Set = INVOCATIONS.and(set(&[
    PLUS, MINUS, OPEN, OPEN_BRACE, TRUE, FALSE, PERCENT, DATE, DATETIME, TIME, STRING, INTEGER, DECIMAL, LONG,
]));
/// Every operator there can be after an expression, from `.` to `implies`.
const OPERATORS: Set = Set(((1 << OPEN) - 2) & !(1 << CLOSE_INDEX));
const GOES_ON: Set = OPERATORS.and(END);
/// What can follow a literal somewhere.
const FOLLOWS: Set = OPERATORS.and(set(&[EOF, CLOSE_INDEX, CLOSE, CLOSE_BRACE, COMMA, ASC, DESC]));

/// The binary operators' precedence, by their token.
fn precedence(kind: Kind) -> Option<u8> {
    Some(match kind {
        DOT | OPEN_INDEX => 12,
        6..=9 => 10,
        PLUS | MINUS | 10 => 9,
        IS | AS => 8,
        13 => 7,
        14..=17 => 6,
        18..=21 => 5,
        22 | 23 => 4,
        24 => 3,
        25 | 26 => 2,
        27 => 1,
        _ => return None,
    })
}

fn operator(kind: Kind) -> &'static str {
    const WORDS: [&str; 22] = [
        "*", "/", "div", "mod", "&", "is", "as", "|", "<=", "<", ">", ">=", "=", "~", "!=", "!~", "in", "contains",
        "and", "or", "xor", "implies",
    ];
    match kind {
        PLUS => "+",
        MINUS => "-",
        _ => usize::from(kind)
            .checked_sub(6)
            .and_then(|at| WORDS.get(at))
            .copied()
            .unwrap_or_default(),
    }
}

/// An error told, so the rule it is in ends here.
struct Told;

type Rule<T> = Result<T, Told>;

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    at: usize,
    faults: Vec<Fault>,
    /// What can come after each rule being read, the outermost first.
    follow: Vec<Set>,
    /// Whether an error was told and nothing read since.
    recovering: bool,
    last_recovery: Option<usize>,
    depth: usize,
    too_deep: bool,
    /// How many argument lists the parser is within.
    arguments: usize,
    /// While `sort`'s arguments are looked through first, the token an error stands at.
    looking: bool,
    failed: Option<usize>,
}

impl Parser<'_> {
    fn token(&self, ahead: usize) -> Token {
        self.tokens[(self.at + ahead).min(self.tokens.len() - 1)]
    }

    fn kind(&self) -> Kind {
        self.token(0).kind
    }

    fn written(&self, token: Token) -> &str {
        &self.text[token.start..token.end]
    }

    fn consume(&mut self) {
        if self.at + 1 < self.tokens.len() {
            self.at += 1;
        }
    }

    /// `here`, with what follows the rules being read where they can end.
    fn expected(&self, here: Set) -> Set {
        let mut all = here;
        for follow in self.follow.iter().rev() {
            if !all.ends() {
                return all;
            }
            all = all.without_end().and(*follow);
        }
        if all.ends() {
            all = all.without_end().and(set(&[EOF]));
        }
        all
    }

    fn tell(&mut self, message: String) {
        if self.recovering {
            return;
        }
        self.recovering = true;
        if self.looking {
            self.failed.get_or_insert(self.at);
            return;
        }
        let token = self.token(0);
        self.faults.push(Fault {
            line: token.line,
            column: token.column,
            message,
        });
    }

    fn shown(&self, token: Token) -> String {
        if token.kind == EOF {
            "'<EOF>'".to_owned()
        } else {
            quoted(self.written(token))
        }
    }

    fn unwanted(&mut self, expected: Set) {
        let message = format!(
            "extraneous input {} expecting {}",
            self.shown(self.token(0)),
            expected.words()
        );
        self.tell(message);
    }

    fn mismatched(&mut self, expected: Set) -> Told {
        let message = format!(
            "mismatched input {} expecting {}",
            self.shown(self.token(0)),
            expected.words()
        );
        self.tell(message);
        Told
    }

    fn no_alternative(&mut self, start: usize) -> Told {
        let token = self.token(0);
        let end = if token.kind == EOF { self.text.len() } else { token.end };
        let from = self.tokens[start];
        let message = format!(
            "no viable alternative at input {}",
            if from.kind == EOF {
                "'<EOF>'".to_owned()
            } else {
                quoted(&self.text[from.start..end])
            }
        );
        self.tell(message);
        Told
    }

    /// On to a token that can follow one of the rules being read.
    fn recover(&mut self) {
        if self.last_recovery == Some(self.at) {
            self.consume();
        }
        self.last_recovery = Some(self.at);
        let all = self.follow.iter().fold(Set(0), |all, one| all.and(*one)).without_end();
        while self.kind() != EOF && !all.has(self.kind()) {
            self.consume();
        }
    }

    /// Before a choice between alternatives that start with `here`: a token too many is left out.
    fn sync(&mut self, here: Set) -> Rule<()> {
        if self.recovering || here.has(self.kind()) || here.ends() {
            return Ok(());
        }
        let expected = self.expected(here);
        if expected.has(self.token(1).kind) {
            self.unwanted(expected);
            self.consume();
            self.recovering = false;
            return Ok(());
        }
        Err(self.mismatched(expected))
    }

    /// One of `here`, before what starts with `next`; none where it is missing and taken as there.
    fn expect(&mut self, here: Set, next: Set) -> Rule<Option<Token>> {
        if !here.has(self.kind()) {
            let after = self.token(1).kind;
            if here.has(after) {
                self.unwanted(here);
                self.consume();
            } else if self.expected(next).has(self.kind()) {
                let message = format!("missing {} at {}", here.words(), self.shown(self.token(0)));
                self.tell(message);
                return Ok(None);
            } else {
                return Err(self.mismatched(here));
            }
        }
        let token = self.token(0);
        self.recovering = false;
        self.consume();
        Ok(Some(token))
    }

    /// Reads a rule that `follow` can come after, and gets over the error it ends in.
    fn rule<T>(&mut self, follow: Set, fallback: T, read: impl FnOnce(&mut Self) -> Rule<T>) -> T {
        self.follow.push(follow);
        let read = read(self);
        let out = read.unwrap_or_else(|Told| {
            self.recover();
            fallback
        });
        self.follow.pop();
        out
    }

    fn expression(&mut self, min: u8, follow: Set) -> Expr {
        if self.depth == MAX_DEPTH {
            self.too_deep = true;
            self.at = self.tokens.len() - 1;
            return Expr::Null;
        }
        self.depth += 1;
        // an error ends the rule, and what was read before it goes with it
        let out = self.rule(follow, Expr::Null, |parser| parser.expression_rule(min));
        self.depth -= 1;
        out
    }

    fn expression_rule(&mut self, min: u8) -> Rule<Expr> {
        self.sync(STARTS)?;
        let head = match self.kind() {
            PLUS | MINUS => {
                let token = self.token(0);
                self.recovering = false;
                self.consume();
                let operand = self.expression(11, GOES_ON);
                Expr::Sign(
                    if token.kind == PLUS { '+' } else { '-' },
                    Box::new(operand),
                    format!("{}:{}", token.line, token.column + 1),
                )
            }
            kind if STARTS.has(kind) => self.rule(GOES_ON, Expr::Null, Self::term),
            _ => return Err(self.no_alternative(self.at)),
        };
        let mut steps = Vec::new();
        let mut ops = Vec::new();
        while let Some(own) = precedence(self.kind()).filter(|own| *own >= min) {
            let kind = self.kind();
            self.recovering = false;
            self.consume();
            match kind {
                DOT => {
                    if let Some(step) = self.rule(GOES_ON, None, |parser| parser.invocation().map(Some)) {
                        steps.push(step);
                    }
                }
                OPEN_INDEX => {
                    let index = self.expression(0, set(&[CLOSE_INDEX]));
                    self.expect(set(&[CLOSE_INDEX]), GOES_ON)?;
                    steps.push(Step::At(index));
                }
                IS | AS => {
                    let name = self.rule(GOES_ON, String::new(), Self::type_name);
                    ops.push(Op::Type(operator(kind), name));
                }
                _ => {
                    let right = self.expression(own + 1, GOES_ON);
                    ops.push(Op::Infix(operator(kind), right));
                }
            }
        }
        let path = if steps.is_empty() {
            head
        } else {
            Expr::Path(Box::new(head), steps)
        };
        Ok(if ops.is_empty() {
            path
        } else {
            Expr::Ops(Box::new(path), ops)
        })
    }

    fn term(&mut self) -> Rule<Expr> {
        match self.kind() {
            OPEN => {
                self.recovering = false;
                self.consume();
                let inner = self.expression(0, set(&[CLOSE]));
                self.expect(set(&[CLOSE]), END)?;
                Ok(inner)
            }
            PERCENT => {
                self.recovering = false;
                self.consume();
                Ok(self.rule(END, Expr::Null, |parser| {
                    let names = NAMES.and(set(&[STRING]));
                    parser.sync(names)?;
                    let token = parser.expect(names, END)?;
                    Ok(token.map_or(Expr::Null, |token| Expr::Constant(parser.name(token))))
                }))
            }
            kind if INVOCATIONS.has(kind) => {
                if self.starts_selector() {
                    return Ok(self.rule(END, Expr::Selector, Self::selector));
                }
                let within = self.arguments > 0;
                let step = self.rule(END, None, |parser| parser.invocation().map(Some));
                Ok(match step {
                    Some(Step::Member(name)) => Expr::Root(name, within),
                    Some(Step::Call(call)) => Expr::Call(call),
                    Some(Step::This) => Expr::This,
                    Some(Step::Index) => Expr::Index,
                    Some(Step::Total) => Expr::Total,
                    Some(Step::At(_)) | None => Expr::Null,
                })
            }
            _ => Ok(self.rule(END, Expr::Null, Self::literal)),
        }
    }

    fn literal(&mut self) -> Rule<Expr> {
        let token = self.token(0);
        let text = self.written(token).to_owned();
        if matches!(token.kind, INTEGER | DECIMAL) {
            let after = self.token(1).kind;
            let unit = after == STRING || (YEAR..=MILLISECONDS).contains(&after);
            // a number and a quantity without a unit read the same, so ANTLR looks at what is
            // open before it settles on the number
            if !unit && FOLLOWS.has(after) && !self.expected(GOES_ON).has(after) {
                let start = self.at;
                self.at += 1;
                let told = self.no_alternative(start);
                self.at = start;
                return Err(told);
            }
            self.recovering = false;
            self.consume();
            if !unit {
                return Ok(Expr::Number(text));
            }
            let unit = self.written(self.token(0)).to_owned();
            self.consume();
            return Ok(Expr::Quantity(text, Some(unit)));
        }
        self.recovering = false;
        self.consume();
        Ok(match token.kind {
            OPEN_BRACE => {
                self.expect(set(&[CLOSE_BRACE]), END)?;
                Expr::Null
            }
            TRUE | FALSE => Expr::Bool(token.kind == TRUE),
            STRING => Expr::Text(unquoted(&text)),
            LONG => Expr::Long(text.trim_end_matches('L').to_owned()),
            DATE => Expr::Date(text[1..].to_owned()),
            DATETIME => Expr::DateTime(text[1..].to_owned()),
            TIME => Expr::Time(text[1..].to_owned()),
            _ => Expr::Null,
        })
    }

    /// A name's token as the name it is.
    fn name(&self, token: Token) -> String {
        unquoted(self.written(token))
    }

    fn invocation(&mut self) -> Rule<Step> {
        self.sync(INVOCATIONS)?;
        let token = self.token(0);
        if self.token(1).kind == OPEN && !matches!(token.kind, THIS | INDEX | TOTAL) {
            let call = self.rule(END, None, |parser| parser.function().map(Some));
            return Ok(Step::Call(call.unwrap_or(Call {
                name: String::new(),
                args: Vec::new(),
            })));
        }
        if token.kind == SORT_QUOTED {
            // in back quotes it names the function alone
            self.consume();
            return Err(self.mismatched(set(&[OPEN])));
        }
        if !INVOCATIONS.has(token.kind) {
            return Err(self.no_alternative(self.at.saturating_sub(1)));
        }
        self.recovering = false;
        self.consume();
        Ok(match token.kind {
            THIS => Step::This,
            INDEX => Step::Index,
            TOTAL => Step::Total,
            _ => Step::Member(self.name(token)),
        })
    }

    fn function(&mut self) -> Rule<Call> {
        let token = self.token(0);
        let sort = matches!(token.kind, SORT | SORT_QUOTED);
        if sort && !self.looking {
            // whether `sort`'s keys or any function's arguments follow shows at their end alone
            let (at, last, recovering) = (self.at, self.last_recovery, self.recovering);
            self.looking = true;
            self.function_rule(true, true).ok();
            self.looking = false;
            (self.at, self.last_recovery, self.recovering) = (at, last, recovering);
            if let Some(failed) = self.failed.take() {
                self.at = failed;
                let told = self.no_alternative(at);
                self.at = at;
                return Err(told);
            }
        }
        self.function_rule(sort, false)
    }

    /// Reads a call; `probing`, only as far as to know that the arguments are `sort`'s keys.
    fn function_rule(&mut self, sort: bool, probing: bool) -> Rule<Call> {
        let name = self.name(self.token(0));
        self.recovering = false;
        self.consume();
        self.consume();
        let mut args = Vec::new();
        self.sync(STARTS.and(set(&[CLOSE])))?;
        if STARTS.has(self.kind()) {
            if sort {
                let mut directed = false;
                loop {
                    args.push(self.rule(set(&[COMMA, CLOSE]), None, |parser| {
                        let mut arg = parser.argument(set(&[ASC, DESC]).and(END));
                        if matches!(parser.kind(), ASC | DESC) {
                            arg.descending = parser.kind() == DESC;
                            parser.recovering = false;
                            parser.consume();
                            directed = true;
                        }
                        Ok(Some(arg))
                    }));
                    if probing && directed {
                        // only `sort` takes a direction
                        return Err(Told);
                    }
                    let after = set(&[COMMA, CLOSE]);
                    if args.len() > 1 && !self.recovering && !after.has(self.kind()) {
                        // a loop gone round once has its fault told and is read on from
                        let expected = self.expected(after);
                        self.unwanted(expected);
                        self.recover();
                    } else {
                        self.sync(after)?;
                    }
                    if self.kind() != COMMA {
                        break;
                    }
                    self.recovering = false;
                    self.consume();
                }
            } else {
                self.arguments += 1;
                self.follow.push(set(&[CLOSE]));
                loop {
                    args.push(Some(self.argument(set(&[COMMA]).and(END))));
                    if self.kind() != COMMA {
                        break;
                    }
                    self.recovering = false;
                    self.consume();
                }
                self.follow.pop();
                self.arguments -= 1;
            }
        }
        self.expect(set(&[CLOSE]), END)?;
        Ok(Call {
            name,
            args: args.into_iter().flatten().collect(),
        })
    }

    fn argument(&mut self, follow: Set) -> Arg {
        let from = self.at;
        let expr = self.expression(0, follow);
        let text = match &expr {
            Expr::Ops(_, ops) => match ops.last() {
                Some(Op::Infix(op, _) | Op::Type(op, _)) => (*op).to_owned(),
                None => String::new(),
            },
            Expr::Sign(sign, ..) => sign.to_string(),
            _ => self.tokens[from..self.at]
                .iter()
                .map(|one| self.written(*one))
                .collect(),
        };
        Arg {
            expr,
            text,
            descending: false,
        }
    }

    fn type_name(&mut self) -> Rule<String> {
        let mut name = String::new();
        loop {
            // the name of a type, whose rules are three within one another
            self.follow.extend([END, END]);
            let found = self.rule(set(&[DOT]).and(END), None, |parser| parser.expect(NAMES, END));
            self.follow.truncate(self.follow.len() - 2);
            if let Some(token) = found {
                name.push_str(self.written(token));
            }
            let more = self.kind() == DOT && NAMES.has(self.token(1).kind) && self.token(2).kind != OPEN;
            if !more {
                return Ok(name);
            }
            name.push('.');
            self.recovering = false;
            self.consume();
        }
    }

    /// Whether a type's name with a brace after it stands here.
    fn starts_selector(&self) -> bool {
        let mut ahead = 0;
        while NAMES.has(self.token(ahead).kind) {
            match self.token(ahead + 1).kind {
                OPEN_BRACE => return true,
                DOT => ahead += 2,
                _ => return false,
            }
        }
        false
    }

    fn selector(&mut self) -> Rule<Expr> {
        while self.kind() != OPEN_BRACE {
            self.consume();
        }
        self.recovering = false;
        self.consume();
        self.sync(NAMES.and(set(&[COLON])))?;
        if self.kind() == COLON {
            self.consume();
        } else {
            loop {
                let after = set(&[COMMA, CLOSE_BRACE]);
                self.rule(after, (), |parser| {
                    parser.rule(set(&[COLON]), None, |parser| parser.expect(NAMES, END));
                    parser.expect(set(&[COLON]), STARTS)?;
                    parser.expression(0, END);
                    Ok(())
                });
                self.sync(after)?;
                if self.kind() != COMMA {
                    break;
                }
                self.recovering = false;
                self.consume();
            }
        }
        self.expect(set(&[CLOSE_BRACE]), END)?;
        Ok(Expr::Selector)
    }
}

/// A text or a name without its quotes, its escapes read.
pub fn unquoted(text: &str) -> String {
    let quote = text.chars().next().unwrap_or_default();
    if text.len() < 2 || !(quote == '\'' || quote == '`') || !text.ends_with(quote) {
        return text.to_owned();
    }
    let mut out: Vec<u16> = Vec::new();
    let mut chars = text[1..text.len() - 1].chars();
    let mut unit = [0; 2];
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.extend_from_slice(c.encode_utf16(&mut unit));
            continue;
        }
        let rest = chars.as_str();
        let code = rest
            .strip_prefix('u')
            .and_then(|hex| hex.get(..4))
            .filter(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .and_then(|hex| u16::from_str_radix(hex, 16).ok());
        if let Some(code) = code {
            out.push(code);
            chars = rest[5..].chars();
            continue;
        }
        let c = match chars.next() {
            Some('r') => '\r',
            Some('n') => '\n',
            Some('t') => '\t',
            Some('f') => '\u{c}',
            Some('\n') => {
                out.push(u16::from(b'\\'));
                '\n'
            }
            Some(other) => other,
            None => '\\',
        };
        out.extend_from_slice(c.encode_utf16(&mut unit));
    }
    String::from_utf16_lossy(&out)
}

/// An expression read into its tree, or the words the engine refuses it with, an error to a line.
pub fn parse(text: &str) -> Result<Expr, String> {
    let (tokens, unread) = lex(text);
    let mut parser = Parser {
        text,
        tokens,
        at: 0,
        faults: Vec::new(),
        follow: Vec::new(),
        recovering: false,
        last_recovery: None,
        depth: 0,
        too_deep: false,
        arguments: 0,
        looking: false,
        failed: None,
    };
    let expr = parser.expression(0, set(&[EOF]));
    if parser.too_deep {
        return Err("The expression is nested too deeply.".to_owned());
    }
    parser.expect(set(&[EOF]), END).ok();
    let mut faults = unread;
    faults.append(&mut parser.faults);
    if faults.is_empty() {
        return Ok(expr);
    }
    // the lexer reads as the parser asks, so its errors stand among the parser's
    faults.sort_by_key(|fault| (fault.line, fault.column));
    let words: Vec<String> = faults
        .iter()
        .map(|fault| {
            format!(
                "line: {}; column: {}; message: {}",
                fault.line, fault.column, fault.message
            )
        })
        .collect();
    Err(words.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_in_a_row_is_no_depth() {
        let long = vec!["1"; 5_000].join(" + ");
        assert!(matches!(parse(&long), Ok(Expr::Ops(_, ops)) if ops.len() == 4_999));
        let deep = format!("{}1{}", "(".repeat(5_000), ")".repeat(5_000));
        assert_eq!(parse(&deep).unwrap_err(), "The expression is nested too deeply.");
        let signs = "-".repeat(5_000);
        assert_eq!(parse(&signs).unwrap_err(), "The expression is nested too deeply.");
    }

    #[test]
    fn escapes_are_read_in_texts_and_names() {
        assert_eq!(unquoted(r"'a\'b\u00e5\n\q'"), "a'b\u{e5}\nq");
        assert_eq!(unquoted("`div`"), "div");
        assert_eq!(unquoted("'"), "'");
    }
}
