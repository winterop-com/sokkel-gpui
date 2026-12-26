//! Tool calls (sokkel-ui `ToolCalls`): the tools that an assistant called before its answer. Each call is a line that
//! opens into its arguments and its result, or all of them fold behind one line.
//!
//! The content of a call comes from a model or a tool, so the part that shows has a limit. The line shows a short form,
//! and an open call shows only the start of a long payload.

use std::borrow::Cow;
use std::io;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, HighlightStyle, Hsla, Role, SharedString, StyledText, Window, div, prelude::*, px,
};
use serde_json::Value;

use super::trace::{Fold, breathing, trace};
use super::{CodeBlock, CodeLanguage};
use crate::{TextExt, TextRole, Tokens, col, icons, one_line, phrase, probe, spinner, tokens, word};

/// How much of a payload is drawn, in bytes and in lines.
const PAYLOAD: usize = 32 * 1024;
const LINES: usize = 400;
/// How much of a name or a label is, on its one line.
const NAME: usize = 200;

/// The state of a call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolStatus {
    /// The call has not started yet.
    Pending,
    Running,
    #[default]
    Done,
    Failed,
}

/// A call that an assistant made to a tool.
#[derive(Clone, Debug)]
pub struct ToolCall {
    id: SharedString,
    name: SharedString,
    label: Option<SharedString>,
    args: Option<Rc<Value>>,
    result: Option<Rc<Value>>,
    status: ToolStatus,
    duration: Option<SharedString>,
}

impl ToolCall {
    /// `name` is the tool's own name: `runs.get`.
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            label: None,
            args: None,
            result: None,
            status: ToolStatus::default(),
            duration: None,
        }
    }

    /// What the call did, in words for a person: "Run failed at validate". The call itself then shows only when the
    /// user opens the line.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn args(mut self, args: impl Into<Value>) -> Self {
        self.args = Some(Rc::new(args.into()));
        self
    }

    /// The result of the call, or its error. A text shows as it is.
    pub fn result(mut self, result: impl Into<Value>) -> Self {
        self.result = Some(Rc::new(result.into()));
        self
    }

    pub fn status(mut self, status: ToolStatus) -> Self {
        self.status = status;
        self
    }

    /// The duration of the call, as the user reads it: `1.2s`.
    pub fn duration(mut self, duration: impl Into<SharedString>) -> Self {
        self.duration = Some(duration.into());
        self
    }

    /// Whether it has yet to answer.
    fn going(&self) -> bool {
        matches!(self.status, ToolStatus::Pending | ToolStatus::Running)
    }
}

pub(super) fn any_failed(calls: &[ToolCall]) -> bool {
    calls.iter().any(|call| call.status == ToolStatus::Failed)
}

pub(super) fn any_going(calls: &[ToolCall]) -> bool {
    calls.iter().any(ToolCall::going)
}

/// The line that stands for all of `calls`: how many failed, how many are done, or that all are.
pub(super) fn summary(calls: &[ToolCall], cx: &App) -> SharedString {
    let of = |status| calls.iter().filter(|call| call.status == status).count();
    let (failed, done) = (of(ToolStatus::Failed), of(ToolStatus::Done));
    let (state, count) = match failed {
        0 if done < calls.len() => ("working", done),
        0 => ("done", done),
        _ => ("failed", failed),
    };
    let args = [
        ("state", state.into()),
        ("count", count.into()),
        ("total", calls.len().into()),
    ];
    phrase(cx, "assistantReply.summary", &args)
}

fn clip(text: &str, most: usize) -> Cow<'_, str> {
    match text.char_indices().nth(most) {
        None => text.into(),
        Some(_) => {
            let (end, _) = text.char_indices().nth(most - 1).unwrap_or_default();
            format!("{}\u{2026}", &text[..end]).into()
        }
    }
}

/// One value inside a digest: a string clipped, a list counted, an object left out.
fn brief(value: &Value) -> String {
    match value {
        Value::Array(items) => format!("[{}]", items.len()),
        Value::Object(_) => "{\u{2026}}".into(),
        Value::String(text) => Value::from(clip(text, 32)).to_string(),
        other => other.to_string(),
    }
}

/// A payload in a few words: the first `pairs` of an object, a list counted.
fn digest(payload: Option<&Value>, pairs: usize) -> String {
    match payload {
        None => String::new(),
        Some(Value::Array(items)) => format!("[{} items]", items.len()),
        Some(Value::Object(entries)) => {
            let shown = entries.iter().take(pairs);
            let shown: Vec<String> = shown
                .map(|(key, value)| format!("{}: {}", clip(key, 32), brief(value)))
                .collect();
            let more = if entries.len() > pairs { ", \u{2026}" } else { "" };
            shown.join(", ") + more
        }
        Some(other) => brief(other),
    }
}

/// A call as it is written, `runs.get(job: "nightly-export")`, and where its name stands in it.
fn written(tool: &SharedString, args: Option<&Value>, pairs: usize) -> (SharedString, Range<usize>) {
    let name = one_line(&clip(tool, NAME).into_owned().into());
    let call = format!("{name}({})", digest(args, pairs));
    (one_line(&call.into()), 0..name.len())
}

/// The call in the code face, its name in the foreground.
pub(super) fn call_words(tool: &SharedString, args: Option<&Value>, pairs: usize, t: &Tokens) -> gpui::Div {
    let (words, name) = written(tool, args, pairs);
    let ink = HighlightStyle::color(t.color("foreground"));
    div()
        .min_w_0()
        .code_role(t, TextRole::Xs)
        .child(StyledText::new(words).with_highlights([(name, ink)]))
}

/// Takes what is written until there is enough of it.
struct Enough(Vec<u8>);

impl io::Write for Enough {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() > PAYLOAD {
            return Err(io::ErrorKind::WriteZero.into());
        }
        let room = PAYLOAD + 1 - self.0.len();
        let taken = &bytes[..bytes.len().min(room)];
        self.0.extend_from_slice(taken);
        Ok(taken.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The first of `text`, an ellipsis on a line of its own where more was left out.
fn first(text: &str) -> SharedString {
    let bytes = text.floor_char_boundary(PAYLOAD);
    let lines = text.match_indices('\n').nth(LINES - 1).map(|(at, _)| at);
    let end = lines.unwrap_or(text.len()).min(bytes);
    match end < text.len() {
        true => format!("{}\n\u{2026}", &text[..end]).into(),
        false => text.to_owned().into(),
    }
}

fn payload(value: &Value) -> SharedString {
    if let Value::String(text) = value {
        return first(text);
    }
    let mut out = Enough(Vec::new());
    // it fails where there is enough, and what was written until then is kept
    let _ = serde_json::to_writer_pretty(&mut out, value);
    first(&String::from_utf8_lossy(&out.0))
}

/// `value` as it is read where a call is opened, written out again only when it is another.
pub(super) fn payload_text(
    id: impl Into<ElementId>,
    value: &Rc<Value>,
    window: &mut Window,
    cx: &mut App,
) -> SharedString {
    let kept = window.use_keyed_state(id, cx, |_, _| (value.clone(), payload(value)));
    if !Rc::ptr_eq(&kept.read(cx).0, value) {
        kept.update(cx, |kept, _| *kept = (value.clone(), payload(value)));
    }
    kept.read(cx).1.clone()
}

fn line(call: &ToolCall, t: &Tokens) -> gpui::Div {
    let side = px(if call.label.is_some() { 16.0 } else { 14.0 });
    let mark = match call.status {
        ToolStatus::Running => spinner("busy", side).into_any_element(),
        ToolStatus::Failed => icons::CIRCLE_ALERT.size(side).into_any_element(),
        _ => icons::WRENCH.size(side).into_any_element(),
    };
    let words = match &call.label {
        Some(label) => div()
            .text_color(t.color("foreground"))
            .child(one_line(&clip(label, NAME).into_owned().into())),
        None => call_words(&call.name, call.args.as_deref(), 3, t),
    };
    let words = match call.status {
        ToolStatus::Running => breathing("breath", words).into_any_element(),
        _ => words.truncate().into_any_element(),
    };
    trace(Some(mark), words)
        .text_role(t, TextRole::Sm)
        .when(call.label.is_none(), |line| line.code_role(t, TextRole::Xs))
        .children(call.duration.clone().map(|took| {
            div()
                .flex_none()
                .text_color(t.color_at("muted-foreground", 0.7))
                .tabular()
                .child(took)
        }))
}

fn detail(call: &ToolCall, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
    let args = call.args.as_ref().map(|args| {
        let text = payload_text("args-text", args, window, cx);
        CodeBlock::new("args", text).title(word(cx, "toolCalls.args"))
    });
    let result = call.result.as_ref().map(|result| {
        let text = payload_text("result-text", result, window, cx);
        let block = CodeBlock::new("result", text).title(word(cx, "toolCalls.result"));
        match call.status {
            ToolStatus::Failed => block.critical(),
            _ => block,
        }
    });
    let blocks = args.into_iter().chain(result);
    col()
        .min_w_0()
        .gap(px(8.0))
        .when(call.label.is_some(), |el| {
            el.child(call_words(&call.name, call.args.as_deref(), 3, t).text_color(t.color("muted-foreground")))
        })
        .children(blocks.map(|block| block.language(CodeLanguage::Json).small()))
        .into_any_element()
}

/// What a screen reader is told of a call: its line's words, and how long it took.
fn name(call: &ToolCall) -> SharedString {
    let words = match &call.label {
        Some(label) => clip(label, NAME).into_owned().into(),
        None => written(&call.name, call.args.as_deref(), 3).0,
    };
    match &call.duration {
        Some(took) => format!("{words} {took}").into(),
        None => words,
    }
}

fn critical(failed: bool, t: &Tokens) -> Option<Hsla> {
    failed.then(|| t.color("destructive"))
}

fn draw(call: &ToolCall, opens: bool, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
    let (line, name) = (line(call, t), name(call));
    if call.going() {
        return line
            .id("call")
            .relative()
            .role(Role::Label)
            .aria_label(name.clone())
            .text_color(t.color("muted-foreground"))
            .when(call.status == ToolStatus::Pending, |line| line.opacity(0.6))
            .child(probe(name))
            .into_any_element();
    }
    let failed = call.status == ToolStatus::Failed;
    let own = window.use_keyed_state("open", cx, |_, _| opens && failed);
    let open = *own.read(cx);
    let content = open.then(|| detail(call, t, window, cx));
    Fold::new("call", name, line, content)
        .ink(critical(failed, t))
        .on_press(move |_, _, cx| {
            own.update(cx, |own, cx| {
                *own = !open;
                cx.notify();
            })
        })
        .into_any_element()
}

/// The calls, one below the other. With a `summary`, they fold behind that line. The line is open at the start only if
/// a call has failed, and it opens when a call fails.
#[derive(IntoElement)]
pub struct ToolCalls {
    id: ElementId,
    calls: Vec<ToolCall>,
    summary: Option<SharedString>,
    default_open: Option<bool>,
}

impl ToolCalls {
    pub fn new(id: impl Into<ElementId>, calls: impl IntoIterator<Item = ToolCall>) -> Self {
        Self {
            id: id.into(),
            calls: calls.into_iter().collect(),
            summary: None,
            default_open: None,
        }
    }

    /// One line that replaces all the calls and opens into them: "Done · 3 tools".
    pub fn summary(mut self, summary: impl Into<Option<SharedString>>) -> Self {
        self.summary = summary.into();
        self
    }

    /// Whether the calls behind a summary show at the start, for any result of the calls.
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = Some(open);
        self
    }
}

struct Folded {
    open: bool,
    failed: bool,
}

impl RenderOnce for ToolCalls {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl ToolCalls {
    fn drawn(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let (failed, going) = (any_failed(&self.calls), any_going(&self.calls));
        let Some(summary) = self.summary else {
            return list(&self.calls, false, &t, window, cx).id(self.id).into_any_element();
        };
        let at_first = self.default_open;
        let own = window.use_keyed_state("folded", cx, |_, _| Folded {
            open: at_first.unwrap_or(failed),
            failed,
        });
        if own.read(cx).failed != failed {
            own.update(cx, |own, _| {
                own.failed = failed;
                own.open |= failed && at_first.is_none();
            });
        }
        let open = own.read(cx).open;
        let mark = match (failed, going) {
            (true, _) => icons::CIRCLE_ALERT.size(px(16.0)).into_any_element(),
            (_, true) => spinner("busy", px(16.0)).into_any_element(),
            _ => icons::LIST_CHECKS.size(px(16.0)).into_any_element(),
        };
        let words = div().min_w_0().whitespace_normal().child(summary.clone());
        let words = match going && !failed {
            true => breathing("breath", words).into_any_element(),
            false => words.into_any_element(),
        };
        let calls = open.then(|| list(&self.calls, failed, &t, window, cx).into_any_element());
        let fold = Fold::new("summary", summary, trace(Some(mark), words), calls)
            .ink(critical(failed, &t))
            .on_press(move |_, _, cx| {
                own.update(cx, |own, cx| {
                    own.open = !open;
                    cx.notify();
                })
            });
        div().id(self.id).w_full().min_w_0().child(fold).into_any_element()
    }
}

fn list(calls: &[ToolCall], opens: bool, t: &Tokens, window: &mut Window, cx: &mut App) -> gpui::Div {
    let calls: Vec<AnyElement> = calls
        .iter()
        .map(|call| {
            let id = ElementId::from(call.id.clone());
            let drawn = window.with_id(id.clone(), |window| draw(call, opens, t, window, cx));
            div().id(id).min_w_0().child(drawn).into_any_element()
        })
        .collect();
    col().w_full().min_w_0().gap(px(8.0)).children(calls)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_digest_tells_the_first_pairs() {
        let args = json!({ "job": "nightly-export", "rows": [112, 340], "set": { "a": 1 }, "last": true });
        assert_eq!(
            digest(Some(&args), 3),
            "job: \"nightly-export\", rows: [2], set: {\u{2026}}, \u{2026}"
        );
        assert_eq!(digest(Some(&json!([1, 2])), 3), "[2 items]");
        assert_eq!(digest(Some(&json!(null)), 3), "null");
        assert_eq!(digest(None, 3), "");
        let long = json!({ "text": "a\u{e9}".repeat(40) });
        assert_eq!(digest(Some(&long), 3).chars().count(), "text: \"\"".len() + 32);
    }

    #[test]
    fn a_call_is_one_line() {
        let args = json!({ "text": "one\ntwo" });
        let (words, name) = written(&"jobs\n.run".into(), Some(&args), 3);
        assert_eq!(words, "jobs .run(text: \"one\\ntwo\")");
        assert_eq!(&words[name], "jobs .run");
    }

    #[test]
    fn a_payload_is_as_long_as_can_be_read() {
        assert_eq!(payload(&json!({ "rows": 2 })), "{\n  \"rows\": 2\n}");
        assert_eq!(payload(&json!("37 rows\nrejected")), "37 rows\nrejected");
        let long = payload(&json!("\u{e9}".repeat(PAYLOAD)));
        assert!(long.len() <= PAYLOAD + 4 && long.ends_with("\n\u{2026}"));
        let many = payload(&Value::from(vec![1; 1_000_000]));
        assert_eq!(many.lines().count(), LINES + 1);
        let mut deep = json!(1);
        for _ in 0..2_000 {
            deep = json!([deep]);
        }
        assert!(payload(&deep).len() <= PAYLOAD + 4);
    }
}
