//! Changes a text that is already a tree into the blocks that the view draws, as the web's `tree` does. The tree
//! follows sokkel-design's `schema/markdown-tree.schema.json`: mdast with the nodes that linked notes add. The code
//! keeps all that the tree gives, and the view applies the app's permissions when it draws.
//!
//! The code writes the nodes of a sentence for the view's own sentence reader, with an escape before every mark in the
//! text. Thus only the nodes of the tree make links, tags and marks. The code never reads the `data` of a node.

use std::cell::Cell;
use std::collections::HashMap;

use serde_json::Value;

use super::html::address;
use super::inline::Style;
use super::parse::{Block, Callout, CalloutHead, ColumnAlign, Lines, ListItem, NESTED, foreign, part_mark};

/// How the tree is held as it is drawn.
#[derive(Clone, Copy, Default)]
pub(super) struct TreeReading {
    /// `[[links]]` and embeds are links, else their words.
    pub notes: bool,
    /// The app gives parts: a part's node is kept.
    pub parts: bool,
    /// Raw HTML is read, else shown as typed.
    pub html: bool,
}

/// What a tree gives the view: its blocks, the lines each was written on where the tree keeps
/// them, and its frontmatter's YAML.
pub(super) struct Read {
    pub blocks: Vec<Block>,
    pub lines: Vec<Lines>,
    pub yaml: Option<String>,
}

fn kind(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

fn field<'v>(node: &'v Value, name: &str) -> Option<&'v str> {
    node.get(name).and_then(Value::as_str)
}

fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The lines a node was written on, from its `position`, else none known.
fn lines_of(node: &Value) -> Lines {
    let line = |end: &str| {
        node.pointer(&format!("/position/{end}/line"))
            .and_then(Value::as_u64)
            .map_or(0, |n| n as usize)
    };
    Lines {
        first: line("start"),
        last: line("end"),
        inner: Vec::new(),
    }
}

/// The tree's blocks, read as `reading` holds them.
pub(super) fn read(tree: &Value, reading: TreeReading) -> Read {
    let mut definitions = HashMap::new();
    collect_definitions(tree, &mut definitions);
    let writer = Writer {
        reading,
        definitions: &definitions,
        depth: Cell::new(0),
    };
    let mut yaml = None;
    let (blocks, lines) = writer.blocks(children(tree).iter(), &mut yaml);
    Read { blocks, lines, yaml }
}

fn collect_definitions(node: &Value, out: &mut HashMap<String, String>) {
    if kind(node) == "definition"
        && let (Some(id), Some(url)) = (field(node, "identifier"), field(node, "url"))
    {
        out.entry(id.to_lowercase()).or_insert_with(|| url.to_owned());
    }
    for child in children(node) {
        collect_definitions(child, out);
    }
}

struct Writer<'d> {
    reading: TreeReading,
    definitions: &'d HashMap<String, String>,
    /// How many quotes, lists and notes hold the blocks being read.
    depth: Cell<usize>,
}

/// Every mark the sentence reader reads, escaped so the words stand as written.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in foreign(text).chars() {
        match c {
            '\\' | '`' | '*' | '_' | '~' | '=' | '[' | ']' | '!' | '#' | '<' | '>' | '|' | '&' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// Code in a sentence, its fence longer than any run of ticks inside it.
fn code(value: &str) -> String {
    let value = &*foreign(value);
    let mut longest = 0;
    let mut run = 0;
    for c in value.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let ticks = "`".repeat(longest + 1);
    if longest > 0 || (value.starts_with(' ') && value.ends_with(' ')) {
        format!("{ticks} {value} {ticks}")
    } else {
        format!("{ticks}{value}{ticks}")
    }
}

fn styled(style: Style, words: String) -> String {
    format!("{}{words}{}", style.on(), style.off())
}

impl Writer<'_> {
    /// The blocks a container holds; what stands deeper than blocks are drawn is its words.
    fn held<'v>(&self, nodes: impl Iterator<Item = &'v Value>, yaml: &mut Option<String>) -> (Vec<Block>, Vec<Lines>) {
        let nodes: Vec<&Value> = nodes.collect();
        let depth = self.depth.get();
        if depth + 1 >= NESTED {
            let words = nodes.iter().map(|node| escape(&self.plain(children(node))));
            let blocks = words.map(Block::Paragraph).collect();
            return (blocks, nodes.iter().map(|node| lines_of(node)).collect());
        }
        self.depth.set(depth + 1);
        let read = self.blocks(nodes, yaml);
        self.depth.set(depth);
        read
    }

    fn blocks<'v>(
        &self,
        nodes: impl IntoIterator<Item = &'v Value>,
        yaml: &mut Option<String>,
    ) -> (Vec<Block>, Vec<Lines>) {
        let mut blocks = Vec::new();
        let mut lines = Vec::new();
        for node in nodes {
            let mut span = lines_of(node);
            let block = match kind(node) {
                "yaml" => {
                    *yaml = field(node, "value").map(str::to_owned);
                    None
                }
                "paragraph" => {
                    let inner = children(node);
                    match inner {
                        [only] if kind(only) == "embed" && field(only, "kind") == Some("note") => self.note_embed(only),
                        [only] if kind(only) == "part" => self.part(only),
                        _ => Some(Block::Paragraph(self.sentence(inner))),
                    }
                }
                "embed" if field(node, "kind") == Some("note") => self.note_embed(node),
                "embed" => Some(Block::Paragraph(self.inline(node))),
                "part" => self.part(node),
                "heading" => Some(Block::Heading(
                    node.get("depth").and_then(Value::as_u64).unwrap_or(1).clamp(1, 6) as u8,
                    self.sentence(children(node)),
                )),
                "thematicBreak" => Some(Block::Rule),
                "blockquote" => {
                    let (inner, held) = self.held(children(node).iter(), yaml);
                    span.inner = held;
                    Some(Block::Quote(None, inner))
                }
                "callout" => {
                    let title = children(node)
                        .iter()
                        .find(|child| kind(child) == "calloutTitle")
                        .map(|title| self.sentence(children(title)));
                    let rest = children(node).iter().filter(|child| kind(child) != "calloutTitle");
                    let (inner, held) = self.held(rest, yaml);
                    span.inner = held;
                    let kind = match field(node, "kind") {
                        Some("tip") => Callout::Tip,
                        Some("important") => Callout::Important,
                        Some("warning") => Callout::Warning,
                        Some("caution") => Callout::Caution,
                        _ => Callout::Note,
                    };
                    let fold = match field(node, "fold") {
                        Some("open") => Some(true),
                        Some("closed") => Some(false),
                        _ => None,
                    };
                    Some(Block::Quote(Some(CalloutHead { kind, title, fold }), inner))
                }
                "list" => {
                    let start = node
                        .get("ordered")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                        .then(|| node.get("start").and_then(Value::as_u64).unwrap_or(1) as u32);
                    let mut items = Vec::new();
                    for item in children(node) {
                        let mut item_span = lines_of(item);
                        let (inner, held) = self.held(children(item).iter(), yaml);
                        item_span.inner = held;
                        span.inner.push(item_span);
                        items.push(ListItem {
                            task: item.get("checked").and_then(Value::as_bool),
                            blocks: inner,
                        });
                    }
                    Some(Block::List(start, items))
                }
                "code" => Some(Block::Code(
                    field(node, "lang").unwrap_or("").to_owned(),
                    field(node, "value").unwrap_or("").to_owned(),
                )),
                "math" => {
                    let value = field(node, "value").unwrap_or("");
                    Some(Block::Math(value.to_owned(), format!("$$ {} $$", escape(value))))
                }
                "html" => {
                    let value = field(node, "value").unwrap_or("");
                    if self.reading.html {
                        for block in super::parse::html_blocks(value).blocks {
                            blocks.push(block);
                            lines.push(lines_of(node));
                        }
                        None
                    } else {
                        Some(Block::Paragraph(escape(value)))
                    }
                }
                "footnoteDefinition" => {
                    let label = field(node, "label")
                        .or_else(|| field(node, "identifier"))
                        .unwrap_or("")
                        .to_owned();
                    let (inner, held) = self.held(children(node).iter(), yaml);
                    span.inner = held;
                    Some(Block::Footnote(label, inner))
                }
                "table" => {
                    let aligns: Vec<ColumnAlign> = node
                        .get("align")
                        .and_then(Value::as_array)
                        .map(|list| {
                            list.iter()
                                .map(|a| match a.as_str() {
                                    Some("center") => ColumnAlign::Center,
                                    Some("right") => ColumnAlign::End,
                                    _ => ColumnAlign::Start,
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let mut rows: Vec<Vec<String>> = children(node)
                        .iter()
                        .map(|row| children(row).iter().map(|cell| self.sentence(children(cell))).collect())
                        .collect();
                    let width = aligns.len().max(rows.iter().map(Vec::len).max().unwrap_or(0));
                    let mut aligns = aligns;
                    aligns.resize(width, ColumnAlign::Start);
                    let head = if rows.is_empty() {
                        vec![String::new(); width]
                    } else {
                        rows.remove(0)
                    };
                    Some(Block::Table(aligns, head, rows))
                }
                // a definition is read where a reference names it
                _ => None,
            };
            if let Some(block) = block {
                blocks.push(block);
                lines.push(span);
            }
        }
        (blocks, lines)
    }

    fn note_embed(&self, node: &Value) -> Option<Block> {
        let target = field(node, "target")?.to_owned();
        if self.reading.notes {
            Some(Block::Embed(target, field(node, "heading").map(str::to_owned)))
        } else {
            Some(Block::Paragraph(self.sentence(children(node))))
        }
    }

    fn part(&self, node: &Value) -> Option<Block> {
        let id = field(node, "id")?;
        self.reading.parts.then(|| Block::Part(id.to_owned()))
    }

    /// A sentence's nodes written for the sentence reader.
    fn sentence(&self, nodes: &[Value]) -> String {
        nodes.iter().map(|node| self.inline(node)).collect()
    }

    fn inline(&self, node: &Value) -> String {
        let inner = || self.sentence(children(node));
        match kind(node) {
            "text" => escape(field(node, "value").unwrap_or("")),
            "emphasis" => styled(Style::Italic, inner()),
            "strong" => styled(Style::Bold, inner()),
            "delete" => styled(Style::Strike, inner()),
            "highlight" => styled(Style::Marked, inner()),
            "inlineCode" => code(field(node, "value").unwrap_or("")),
            "inlineMath" => format!("\\({}\\)", foreign(field(node, "value").unwrap_or(""))),
            "break" => super::parse::BREAK.into(),
            "link" => format!("[{}]({})", inner(), address(field(node, "url").unwrap_or(""))),
            "image" => format!(
                "![{}]({})",
                field(node, "alt").unwrap_or("").replace(['[', ']'], ""),
                address(field(node, "url").unwrap_or(""))
            ),
            "linkReference" | "imageReference" => {
                let url = field(node, "identifier").and_then(|id| self.definitions.get(&id.to_lowercase()));
                match (kind(node), url) {
                    ("linkReference", Some(url)) => format!("[{}]({})", inner(), address(url)),
                    ("imageReference", Some(url)) => format!(
                        "![{}]({})",
                        field(node, "alt").unwrap_or("").replace(['[', ']'], ""),
                        address(url)
                    ),
                    ("linkReference", None) => format!("\\[{}\\]", inner()),
                    _ => escape(&format!("![{}]", field(node, "alt").unwrap_or(""))),
                }
            }
            "footnoteReference" => {
                let label = field(node, "label").or_else(|| field(node, "identifier")).unwrap_or("");
                format!("[^{label}]")
            }
            "wikiLink" => {
                let target = field(node, "target").unwrap_or("");
                if self.reading.notes && !target.contains(['[', ']', '|']) {
                    let heading = field(node, "heading").map(|h| format!("#{h}")).unwrap_or_default();
                    let label = field(node, "label").map(|l| format!("|{l}")).unwrap_or_default();
                    format!("[[{target}{heading}{label}]]")
                } else {
                    inner()
                }
            }
            "embed" => match field(node, "kind") {
                Some("image") if self.reading.notes => {
                    let size = |name: &str| node.get(name).and_then(Value::as_u64);
                    let words = match (size("width"), size("height")) {
                        (Some(width), Some(height)) => format!("{width}x{height}"),
                        (Some(width), None) => width.to_string(),
                        _ => field(node, "alt").unwrap_or("").replace(['[', ']', '|'], ""),
                    };
                    let target = field(node, "target").unwrap_or("").replace(['[', ']', '|'], "");
                    format!("![[{target}|{words}]]")
                }
                Some("image") => format!(
                    "![{}]({})",
                    field(node, "alt").unwrap_or("").replace(['[', ']'], ""),
                    address(field(node, "target").unwrap_or(""))
                ),
                Some("file") => format!("[{}]({})", inner(), address(field(node, "target").unwrap_or(""))),
                _ => {
                    let target = field(node, "target").unwrap_or("");
                    if self.reading.notes && !target.contains(['[', ']', '|']) {
                        let (heading, named) = match field(node, "heading") {
                            Some(heading) => (format!("#{heading}"), format!("{target} \u{203a} {heading}")),
                            None => (String::new(), target.to_owned()),
                        };
                        let words = self.plain(children(node));
                        let label = if words == named { "" } else { &format!("|{words}") };
                        format!("[[{target}{heading}{label}]]")
                    } else {
                        inner()
                    }
                }
            },
            "tag" => format!("#{}", field(node, "tag").unwrap_or("")),
            "part" => {
                if self.reading.parts {
                    field(node, "id").map(part_mark).unwrap_or_default()
                } else {
                    String::new()
                }
            }
            "html" => {
                let value = field(node, "value").unwrap_or("");
                if self.reading.html {
                    super::parse::inline_html(&foreign(value).replace('\n', " "))
                } else {
                    escape(value)
                }
            }
            _ => inner(),
        }
    }

    /// The words of a sentence's nodes, without marks, for a link's label.
    fn plain(&self, nodes: &[Value]) -> String {
        nodes
            .iter()
            .map(|node| match field(node, "value") {
                Some(value) => value.replace(['[', ']', '|'], ""),
                None => self.plain(children(node)),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn blocks(tree: Value, notes: bool) -> Vec<Block> {
        read(
            &tree,
            TreeReading {
                notes,
                ..TreeReading::default()
            },
        )
        .blocks
    }

    #[test]
    fn a_tree_reads_into_the_blocks_its_text_does() {
        let tree = json!({"type": "root", "children": [
            {"type": "yaml", "value": "tags: [ops]"},
            {"type": "heading", "depth": 2, "children": [{"type": "text", "value": "Hand-over"}]},
            {"type": "paragraph", "children": [
                {"type": "text", "value": "Retry "},
                {"type": "strong", "children": [{"type": "text", "value": "nightly-export"}]},
                {"type": "text", "value": " at "},
                {"type": "inlineCode", "value": "09:00"},
                {"type": "text", "value": "."}
            ]},
            {"type": "list", "ordered": false, "children": [
                {"type": "listItem", "checked": true, "children": [{"type": "paragraph", "children": [{"type": "text", "value": "Rotate the keys"}]}]}
            ]},
            {"type": "code", "lang": "sh", "value": "tidevann runs retry"},
            {"type": "thematicBreak"}
        ]});
        let read = read(&tree, TreeReading::default());
        assert_eq!(read.yaml.as_deref(), Some("tags: [ops]"));
        let mut own = read.blocks;
        if let Block::Paragraph(text) = &mut own[1] {
            *text = text.replace([Style::Bold.on(), Style::Bold.off()], "**");
        }
        assert_eq!(
            own,
            super::super::parse::blocks(
                "## Hand-over\n\nRetry **nightly-export** at `09:00`.\n\n- [x] Rotate the keys\n\n```sh\ntidevann runs retry\n```\n\n---"
            )
        );
    }

    #[test]
    fn a_deep_tree_is_words_past_the_depth_blocks_are_drawn() {
        let mut node = json!({"type": "paragraph", "children": [{"type": "text", "value": "deep"}]});
        for _ in 0..100 {
            node = json!({"type": "blockquote", "children": [node]});
        }
        let read = blocks(json!({"type": "root", "children": [node]}), false);
        let written = format!("{read:?}");
        assert!(written.contains("deep"));
        assert!(written.matches("Quote").count() <= NESTED);
    }

    #[test]
    fn a_trees_marks_stand_beside_any_letter() {
        let words = |value: &str| json!({"type": "text", "value": value});
        let tree = json!({"type": "root", "children": [{"type": "paragraph", "children": [
            words("Costs $5 (or $6) &amp;"),
            {"type": "strong", "children": [words(" five:")]},
            words("a"),
            {"type": "link", "url": "https://example.org/A_(b)", "children": [words("the page")]}
        ]}]});
        let Block::Paragraph(text) = &blocks(tree, true)[0] else {
            panic!()
        };
        let reading = super::super::inline::Reading {
            math: true,
            ..Default::default()
        };
        let read: Vec<(String, bool, bool)> = super::super::inline::read(text, reading)
            .into_iter()
            .map(|run| (run.text, run.bold, run.link.is_some()))
            .collect();
        let expected = [
            ("Costs $5 (or $6) &amp;", false, false),
            (" five:", true, false),
            ("a", false, false),
            ("the page", false, true),
        ];
        assert_eq!(read, expected.map(|(text, bold, link)| (text.to_owned(), bold, link)));
    }

    #[test]
    fn words_stand_as_written_and_only_nodes_make_links() {
        let tree = json!({"type": "root", "children": [
            {"type": "paragraph", "children": [{"type": "text", "value": "Not *bold*, not #a-tag, not [[a link]]."}]}
        ]});
        let runs = super::super::inline::runs(match &blocks(tree, true)[0] {
            Block::Paragraph(text) => text,
            other => panic!("{other:?}"),
        });
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "Not *bold*, not #a-tag, not [[a link]].");
    }

    #[test]
    fn notes_callouts_and_embeds_are_read_as_the_app_allows() {
        let tree = json!({"type": "root", "children": [
            {"type": "callout", "kind": "important", "marker": "question", "fold": "closed", "children": [
                {"type": "calloutTitle", "children": [{"type": "text", "value": "Why?"}]},
                {"type": "paragraph", "children": [
                    {"type": "wikiLink", "target": "Retry a run", "heading": "Steps", "children": [{"type": "text", "value": "Retry a run \u{203a} Steps"}]}
                ]}
            ]},
            {"type": "embed", "kind": "note", "target": "nightly-export", "children": [{"type": "text", "value": "nightly-export"}]}
        ]});
        let with = blocks(tree.clone(), true);
        assert_eq!(
            with,
            vec![
                Block::Quote(
                    Some(CalloutHead {
                        kind: Callout::Important,
                        title: Some("Why?".into()),
                        fold: Some(false)
                    }),
                    vec![Block::Paragraph("[[Retry a run#Steps]]".into())]
                ),
                Block::Embed("nightly-export".into(), None),
            ]
        );
        let without = blocks(tree, false);
        assert_eq!(
            without[1],
            Block::Paragraph("nightly-export".into()),
            "an embed without links is its words"
        );
    }
}
