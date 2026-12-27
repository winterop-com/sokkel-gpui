//! File preview (sokkel-ui `FilePreview`): shows the content of a file in the form for its kind.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Entity, ImageSource, SharedString, Window, checkerboard, div, prelude::*, px};
use serde_json::Value;

use super::{Column, JsonTree, Table};
use crate::widgets::chat::{CodeBlock, CodeLanguage};
use crate::widgets::media::ImageLightbox;
use crate::{
    Button, ControlSize, FileKind, PaintExt, TextExt, TextRole, Tokens, col, icons, phrase, row, scroll_area, tokens,
    word,
};

/// How tall a text, a tree or a picture grows before it scrolls or shrinks.
const TALLEST: f32 = 448.0;

/// The content of a file:
///
/// - A picture shows complete on a checkered background, and opens above the window.
/// - A CSV shows as a table of its first rows.
/// - JSON shows as a tree.
/// - Text and code show as a block.
///
/// For any other kind, or if the app does not give the content, a text tells that there is no preview. gpui has no
/// viewer for a PDF. With [`path`](Self::path) or [`on_open`](Self::on_open), a button opens the PDF in another program.
#[derive(IntoElement)]
pub struct FilePreview {
    id: ElementId,
    name: SharedString,
    kind: FileKind,
    picture: Option<ImageSource>,
    text: Option<SharedString>,
    language: Option<CodeLanguage>,
    rows: usize,
    length: usize,
    path: Option<PathBuf>,
    open: Option<Open>,
}

type Open = Rc<dyn Fn(&mut Window, &mut App)>;

impl FilePreview {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, kind: FileKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            picture: None,
            text: None,
            language: None,
            rows: 12,
            length: 1_000_000,
            path: None,
            open: None,
        }
    }

    pub fn picture(mut self, picture: impl Into<Option<ImageSource>>) -> Self {
        self.picture = picture.into();
        self
    }

    /// The content of a table, JSON, text or code.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// The language for the highlighting, in place of the one from the name of the file.
    pub fn language(mut self, language: CodeLanguage) -> Self {
        self.language = Some(language);
        self
    }

    /// The maximum number of CSV rows in the table. The rest of the file is not read.
    pub fn max_rows(mut self, rows: usize) -> Self {
        self.rows = rows;
        self
    }

    /// The maximum number of bytes of the text. If the text is longer, only its start shows, with a line that tells
    /// this.
    pub fn max_length(mut self, bytes: usize) -> Self {
        self.length = bytes;
        self
    }

    /// The place of the file on the computer. For a PDF, a button then opens it in the program that the system uses
    /// for a PDF.
    ///
    /// There is no button if the path does not end in `.pdf`, because the system could then start a program.
    pub fn path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Called for a press on the button of a PDF, in place of the system. An app uses it for a PDF that is not a file
    /// on the computer.
    pub fn on_open(mut self, open: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// What the button of a PDF does. It is `None` when there is no button.
    fn opener(&self) -> Option<Open> {
        if self.kind != FileKind::Pdf {
            return None;
        }
        self.open.clone().or_else(|| {
            let path = self.path.clone().filter(|path| is_pdf(path))?;
            Some(Rc::new(move |_, cx| cx.open_with_system(&path)))
        })
    }
}

/// Whether the name of a file ends as that of a PDF.
fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|end| end.eq_ignore_ascii_case("pdf"))
}

/// The cells of a CSV text, from its first `limit` rows. Commas separate the cells. Double quotes can contain commas,
/// line breaks and doubled quotes.
pub fn parse_csv(text: &str, limit: usize) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut letters = text.chars().peekable();
    while rows.len() < limit {
        let Some(letter) = letters.next() else {
            if !cell.is_empty() || !row.is_empty() {
                row.push(cell);
                rows.push(row);
            }
            break;
        };
        match letter {
            '"' if quoted => quoted = letters.next_if_eq(&'"').inspect(|quote| cell.push(*quote)).is_some(),
            _ if quoted => cell.push(letter),
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut cell)),
            '\n' | '\r' => {
                if letter == '\r' {
                    letters.next_if_eq(&'\n');
                }
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            _ => cell.push(letter),
        }
    }
    rows
}

/// A CSV line and its place among the lines.
type Line = (usize, Vec<SharedString>);

/// The first rows of a CSV.
#[derive(Default)]
struct Sheet {
    head: Vec<SharedString>,
    lines: Rc<Vec<Line>>,
    /// How many there are, unless there are more than were read.
    whole: Option<usize>,
}

impl Sheet {
    fn read(text: &str, cut: bool, most: usize) -> Self {
        // one row past the head and those shown says whether more follow
        let mut rows = parse_csv(text, most + 2);
        if cut && rows.len() < most + 2 {
            rows.pop();
        }
        let mut rows = rows
            .into_iter()
            .map(|row| row.into_iter().map(SharedString::from).collect::<Vec<_>>());
        let head = rows.next().unwrap_or_default();
        let mut lines: Vec<Line> = rows.enumerate().collect();
        let whole = (lines.len() <= most && !cut).then_some(lines.len());
        lines.truncate(most);
        Self {
            head,
            lines: Rc::new(lines),
            whole,
        }
    }

    /// Whether every filled cell of a column is a number.
    fn counts(&self, column: usize) -> bool {
        let figure = |cell: &str| {
            let figure = cell.strip_prefix('-').unwrap_or(cell);
            !figure.is_empty() && figure.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ','))
        };
        let mut filled = self
            .lines
            .iter()
            .filter_map(|(_, cells)| cells.get(column))
            .filter(|cell| !cell.is_empty())
            .peekable();
        filled.peek().is_some() && filled.all(|cell| figure(cell))
    }

    fn table(&self, cx: &App) -> Table<Line> {
        let columns = self.head.iter().enumerate().map(|(at, name)| {
            let cell = move |line: &Line| line.1.get(at).cloned().unwrap_or_default();
            let column = Column::new(at.to_string(), name.clone(), cell).share(px(112.0), 1.0);
            if self.counts(at) { column.end() } else { column }
        });
        let shown = self.lines.len();
        let foot = match self.whole {
            Some(total) => phrase(
                cx,
                "filePreview.rows",
                &[("all", "true".into()), ("total", total.into()), ("shown", shown.into())],
            ),
            None => phrase(cx, "filePreview.firstRows", &[("shown", shown.into())]),
        };
        Table::new(
            "table",
            foot.clone(),
            self.lines.clone(),
            |line| line.0.to_string().into(),
            columns,
        )
        .list()
        .stack_below(None)
        .foot(foot)
    }
}

/// What a text was read into.
enum Content {
    Sheet(Sheet),
    Tree(Rc<Value>),
    /// JSON that does not parse.
    Broken,
    Text,
}

/// The content of a text, read again only when it changes: it may be a megabyte.
struct Read {
    of: Option<(SharedString, FileKind, usize)>,
    content: Content,
}

impl FilePreview {
    fn read(&self, text: &SharedString, cut: bool, window: &mut Window, cx: &mut App) -> Entity<Read> {
        let read = window.use_keyed_state("content", cx, |_, _| Read {
            of: None,
            content: Content::Text,
        });
        let of = Some((text.clone(), self.kind, self.rows));
        if read.read(cx).of != of {
            let content = match self.kind {
                FileKind::Table => Content::Sheet(Sheet::read(text, cut, self.rows)),
                FileKind::Json if !cut => match serde_json::from_str(text) {
                    Ok(value) => Content::Tree(Rc::new(value)),
                    Err(_) => Content::Broken,
                },
                _ => Content::Text,
            };
            read.update(cx, |read, _| *read = Read { of, content });
        }
        read
    }

    fn written(self, text: SharedString, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let cut = text.len() > self.length;
        let text = match cut {
            true => text[..text.floor_char_boundary(self.length)].to_owned().into(),
            false => text,
        };
        let read = self.read(&text, cut, window, cx);
        let muted = t.color("muted-foreground");
        let note = |id: &str, cx: &App| {
            div()
                .text_role(t, TextRole::Xs)
                .text_color(muted)
                .child(word(cx, id))
                .into_any_element()
        };
        let code = CodeBlock::new("code", text).small().max_height(TALLEST);
        match &read.read(cx).content {
            Content::Sheet(sheet) => sheet.table(cx).into_any_element(),
            Content::Tree(value) => {
                let tree = JsonTree::new("tree", value.clone());
                scroll_area("json", window, cx, |area| area.p(px(12.0)).child(tree))
                    .max_h(px(TALLEST))
                    .corner(t, "surface")
                    .border_1()
                    .border_color(t.color("border-strong"))
                    .bg(t.color("card"))
                    .into_any_element()
            }
            content => {
                let block = match self.kind {
                    FileKind::Json if cut => code.language(CodeLanguage::Json),
                    FileKind::Json => code,
                    _ => {
                        let ending = self.name.rsplit_once('.').map_or("", |(_, end)| end);
                        let language = self.language.or_else(|| CodeLanguage::named(ending));
                        code.language(language.unwrap_or_default())
                            .title(self.name)
                            .line_numbers(1)
                    }
                };
                let said = match content {
                    Content::Broken => Some(note("filePreview.unreadable", cx)),
                    _ => cut.then(|| note("filePreview.cut", cx)),
                };
                col().gap(px(8.0)).children(said).child(block).into_any_element()
            }
        }
    }
}

impl RenderOnce for FilePreview {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id.clone();
        let opener = self.opener();
        let reads = matches!(
            self.kind,
            FileKind::Table | FileKind::Json | FileKind::Text | FileKind::Code
        );
        let body = match (self.text.take().filter(|_| reads), self.picture.take()) {
            (Some(text), _) => window.with_id(id.clone(), |window| self.written(text, &t, window, cx)),
            (None, Some(picture)) if self.kind == FileKind::Image => {
                let squares = checkerboard(t.color("muted"), 8.0 * window.scale_factor());
                row()
                    .relative()
                    .justify_center()
                    .corner(&t, "surface")
                    .border_1()
                    .border_color(t.color("border-strong"))
                    .child(div().absolute().inset_0().corner(&t, "surface").bg(squares))
                    .child(
                        ImageLightbox::new("picture", picture, self.name)
                            .checkered()
                            .flat()
                            .max_height(px(TALLEST)),
                    )
                    .into_any_element()
            }
            _ => col()
                .items_center()
                .gap(px(8.0))
                .px(px(16.0))
                .py(px(32.0))
                .corner(&t, "surface")
                .border_1()
                .border_dashed()
                .border_color(t.color("border-strong"))
                .text_center()
                .text_role(&t, TextRole::Sm)
                .text_color(t.color("muted-foreground"))
                .child(self.kind.icon().thin().size(px(32.0)).ink(self.kind.ink(&t)))
                .child(word(cx, "filePreview.none"))
                .children(opener.map(|open| {
                    Button::new("open", word(cx, "filePreview.open"))
                        .outline()
                        .size(ControlSize::Sm)
                        .icon(icons::EXTERNAL_LINK)
                        .on_click(move |_, window, cx| open(window, cx))
                }))
                .into_any_element(),
        };
        div().id(id).w_full().min_w_0().child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_is_read_with_its_quotes_and_no_further_than_asked() {
        assert_eq!(parse_csv("a\n1\n2\n3\n4\n", 3), [["a"], ["1"], ["2"]]);
        let text = "name,note\r\n\"Quay, west\",\"says \"\"wait\"\"\nthen goes\"\r\nlast,";
        assert_eq!(
            parse_csv(text, 9),
            [
                ["name", "note"],
                ["Quay, west", "says \"wait\"\nthen goes"],
                ["last", ""]
            ]
        );
        assert!(parse_csv("", 9).is_empty());
    }

    #[test]
    fn only_a_pdf_gets_a_button_and_only_for_a_path_of_a_pdf() {
        let preview = |kind, path: &str| FilePreview::new("file", "lease.pdf", kind).path(path);
        assert!(preview(FileKind::Pdf, "/files/lease.pdf").opener().is_some());
        assert!(preview(FileKind::Pdf, "/files/LEASE.PDF").opener().is_some());
        for path in [
            "/files/lease.app",
            "/files/lease.pdf.exe",
            "/files/lease",
            "/files/.pdf",
            "",
        ] {
            assert!(preview(FileKind::Pdf, path).opener().is_none(), "{path}");
        }
        assert!(preview(FileKind::Archive, "/files/lease.pdf").opener().is_none());
        assert!(FilePreview::new("file", "lease.pdf", FileKind::Pdf).opener().is_none());
        let own = FilePreview::new("file", "lease.pdf", FileKind::Pdf).on_open(|_, _| {});
        assert!(own.opener().is_some());
    }

    #[test]
    fn a_table_says_whether_it_goes_on() {
        let sheet = Sheet::read("job,runs\nfetch,12\nupload,\n", false, 6);
        assert_eq!((sheet.head.len(), sheet.lines.len(), sheet.whole), (2, 2, Some(2)));
        assert_eq!([0, 1, 2].map(|column| sheet.counts(column)), [false, true, false]);
        let long = Sheet::read("a\n1\n2\n3\n", false, 2);
        assert_eq!((long.lines.len(), long.whole), (2, None));
        let cut = Sheet::read("a\n1\n2", true, 6);
        assert_eq!(
            (cut.lines.len(), cut.whole),
            (1, None),
            "the last row of a cut text may be half"
        );
    }
}
