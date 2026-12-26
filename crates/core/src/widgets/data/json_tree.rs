//! JSON tree (sokkel-design `parts/json-tree`): a JSON value as a tree that folds, in the code
//! face.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, HighlightStyle, Hsla, Role, SharedString, StyledText, Window, div, prelude::*,
    px,
};
use serde_json::Value;

use super::press;
use crate::{Outline, Paint, TextExt, TextRole, Tokens, col, focus, icons, phrase, ring, row, tokens};

const LINE: f32 = 20.0;

#[derive(IntoElement)]
pub struct JsonTree {
    id: ElementId,
    value: Rc<Value>,
    open: usize,
    limit: usize,
}

impl JsonTree {
    pub fn new(id: impl Into<ElementId>, value: impl Into<Rc<Value>>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            open: 2,
            limit: 100,
        }
    }

    /// The number of levels that are open at the start.
    pub fn open(mut self, levels: usize) -> Self {
        self.open = levels;
        self
    }

    /// The number of entries of a list or an object that show at first. A button then shows the same number of entries
    /// more.
    pub fn limit(mut self, entries: usize) -> Self {
        self.limit = entries.max(1);
        self
    }
}

/// What a person has changed, each node by its path.
#[derive(Default)]
struct Folds {
    flipped: HashSet<String>,
    shown: HashMap<String, usize>,
}

struct Tree {
    id: ElementId,
    open: usize,
    limit: usize,
    folds: Entity<Folds>,
    t: Rc<Tokens>,
}

fn count_of(value: &Value) -> usize {
    match value {
        Value::Array(items) => items.len(),
        Value::Object(entries) => entries.len(),
        _ => 0,
    }
}

/// The first `most` entries, a list's without a name.
fn entries_of(value: &Value, most: usize) -> Vec<(Option<&str>, &Value)> {
    match value {
        Value::Array(items) => items.iter().take(most).map(|item| (None, item)).collect(),
        Value::Object(entries) => entries
            .iter()
            .take(most)
            .map(|(name, value)| (Some(name.as_str()), value))
            .collect(),
        _ => Vec::new(),
    }
}

/// The path of an entry, as a JSON pointer writes it: an object's keeps its fold by its name,
/// whatever comes before it.
fn step_into(path: &str, name: Option<&str>, nth: usize) -> String {
    match name {
        Some(name) => format!("{path}/{}", name.replace('~', "~0").replace('/', "~1")),
        None => format!("{path}/{nth}"),
    }
}

/// A scalar as JSON writes it, and the piece whose ink it takes. A string is shown as it reads,
/// without its escapes.
fn scalar(value: &Value) -> (String, &'static str) {
    match value {
        Value::String(words) => (format!("\"{words}\""), "string"),
        Value::Number(number) => (number.to_string(), "number"),
        Value::Bool(yes) => (yes.to_string(), "boolean"),
        _ => ("null".to_owned(), "null"),
    }
}

impl Tree {
    fn paint(&self, state: &str, piece: &str) -> Paint {
        self.t.paint(&format!("json-tree.base.{state}.{piece}"))
    }

    fn ink(&self, piece: &str) -> Hsla {
        let ink = self.paint("rest", piece).ink;
        ink.unwrap_or_else(|| self.t.color("foreground"))
    }

    /// Words one after the other in their own inks, wrapped as one.
    fn line(&self, pieces: &[(&str, &str)]) -> StyledText {
        let mut text = String::new();
        let mut inks = Vec::new();
        for (words, piece) in pieces {
            let from = text.len();
            text.push_str(words);
            let ink = HighlightStyle {
                color: Some(self.ink(piece)),
                ..Default::default()
            };
            inks.push((from..text.len(), ink));
        }
        StyledText::new(text).with_highlights(inks)
    }

    fn node(
        &self,
        path: String,
        name: Option<&str>,
        value: &Value,
        depth: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let key = name.map(|name| format!("{name}: ")).unwrap_or_default();
        let (start, end, unit) = match value {
            Value::Array(_) => ("[", "]", "jsonTree.items"),
            Value::Object(_) => ("{", "}", "jsonTree.keys"),
            _ => {
                let (words, piece) = scalar(value);
                return div()
                    .min_w_0()
                    .pl(px(16.0))
                    .child(self.line(&[(&key, "key"), (&words, piece)]))
                    .into_any_element();
            }
        };
        let count = count_of(value);
        let folds = self.folds.read(cx);
        let open = (depth < self.open) != folds.flipped.contains(&path);
        let shown = folds.shown.get(&path).copied().unwrap_or(self.limit);

        let counted = phrase(cx, unit, &[("count", count.into())]);
        let said = format!("{key}{start} {counted} {end}");
        let chevron = if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        let words = row()
            .min_w_0()
            .rounded(self.t.radius("sm"))
            .child(
                div()
                    .flex_none()
                    .w(px(16.0))
                    .child(chevron.size(px(14.0)).ink(self.ink("disclosure"))),
            )
            .child(div().min_w_0().child(self.line(&[(&key, "key"), (start, "bracket")])))
            .when(!open, |el| {
                el.child(
                    div()
                        .flex_none()
                        .px(px(4.0))
                        .text_color(self.ink("count"))
                        .child(counted),
                )
                .child(div().flex_none().text_color(self.ink("bracket")).child(end))
            });
        let wash = self.paint("hover", "node").ground;
        let flips = path.clone();
        let line = self
            .pressed(words, "node", &path, said, window, cx, move |folds, _| {
                if !folds.flipped.remove(&flips) {
                    folds.flipped.insert(flips.clone());
                }
            })
            .aria_expanded(open)
            .when_some(wash, |el, wash| el.hover(|el| el.bg(wash)));
        let head = row().min_w_0().child(line);
        if !open {
            return head.into_any_element();
        }
        let children: Vec<_> = entries_of(value, shown)
            .into_iter()
            .enumerate()
            .map(|(nth, (name, value))| {
                let path = step_into(&path, name, nth);
                self.node(path, name, value, depth + 1, window, cx)
            })
            .collect();
        let step = self.limit.min(count.saturating_sub(shown));
        let step = (step > 0).then(|| {
            let words = phrase(cx, "jsonTree.more", &[("count", step.into())]);
            let more = div()
                .rounded(self.t.radius("sm"))
                .text_color(self.ink("step"))
                .hover(|el| el.underline())
                .child(words.clone());
            let grows = path.clone();
            let more = self.pressed(
                more,
                "step",
                &path,
                words.to_string(),
                window,
                cx,
                move |folds, limit| {
                    *folds.shown.entry(grows.clone()).or_insert(limit) += limit;
                },
            );
            row().pl(px(16.0)).child(more)
        });
        let guide = self.paint("rest", "guide").rule.unwrap_or_default();
        col()
            .min_w_0()
            .child(head)
            .child(
                col()
                    .min_w_0()
                    .ml(px(7.0))
                    .pl(px(4.0))
                    .border_l_1()
                    .border_color(guide)
                    .children(children)
                    .children(step),
            )
            .child(div().pl(px(16.0)).text_color(self.ink("close")).child(end))
            .into_any_element()
    }

    /// A button in the tree, ringed on its own edge while it has the keyboard's focus.
    fn pressed(
        &self,
        el: gpui::Div,
        piece: &'static str,
        path: &str,
        name: String,
        window: &mut Window,
        cx: &mut App,
        change: impl Fn(&mut Folds, usize) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        let id = ElementId::from((ElementId::from((self.id.clone(), piece)), path.to_owned()));
        let own = focus(id.clone(), window, cx);
        let (folds, limit) = (self.folds.clone(), self.limit);
        let click = Rc::new(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            folds.update(cx, |folds, cx| {
                change(folds, limit);
                cx.notify();
            });
        });
        let outline = self.paint("focus", piece).ring.filter(|_| own.visible);
        press(el.relative(), id, Role::Button, SharedString::from(name), &own, click).when_some(
            outline,
            |el, (color, width)| {
                let edge = Outline {
                    color,
                    width,
                    offset: px(0.0),
                };
                el.child(ring(edge, self.t.radius("sm"), px(0.0)))
            },
        )
    }
}

impl RenderOnce for JsonTree {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let folds = window.use_keyed_state((self.id.clone(), "folds"), cx, |_, _| Folds::default());
        let tree = Tree {
            id: self.id.clone(),
            open: self.open,
            limit: self.limit,
            folds,
            t: t.clone(),
        };
        let top = tree.node(String::new(), None, &self.value, 0, window, cx);
        div()
            .id(self.id)
            .min_w_0()
            .code_role(&t, TextRole::Xs)
            .line_height(px(LINE))
            .child(top)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn values_read_as_json_writes_them() {
        assert_eq!(
            scalar(&json!("nightly-export")),
            ("\"nightly-export\"".to_owned(), "string")
        );
        assert_eq!(scalar(&json!(4.5)), ("4.5".to_owned(), "number"));
        assert_eq!(scalar(&json!(true)), ("true".to_owned(), "boolean"));
        assert_eq!(scalar(&Value::Null), ("null".to_owned(), "null"));
    }

    #[test]
    fn a_path_goes_by_names_and_places() {
        assert_eq!(step_into("/runs", Some("logs/all"), 3), "/runs/logs~1all");
        assert_eq!(step_into("/runs", None, 3), "/runs/3");
    }

    #[test]
    fn entries_keep_their_order_and_their_limit() {
        let value = json!({ "zone": "utc", "attempts": 2, "logs": [] });
        let names: Vec<_> = entries_of(&value, 2).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, [Some("zone"), Some("attempts")]);
        assert_eq!(count_of(&value), 3);
        assert_eq!(entries_of(&json!([1, 2, 3]), 2).len(), 2);
    }
}
