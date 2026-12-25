//! Importing data: a CSV, TSV or JSON file, or rows pasted. A file is anybody's, so it is read no
//! further than a size, away from the window, and its columns' names and guessed types show before
//! anything is kept, each one editable.

use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use gpui::{App, Context, Entity, SharedString, Task, Window, prelude::*, px};
use sokkel_gpui::files::BroughtFile;
use sokkel_gpui::{
    Cell, CellEditor, Column as TableColumn, ControlField, Dialog, DialogClose, DialogConfirm, DialogWidth,
    Fielded as _, FileField, FileLimits, HeldFile, InputEvent, InputState, SavedCell, Table, TextField, TextareaState,
    col, now,
};
use tidevann_shared::{Demo as _, Frame};

use crate::app::{Hand, Visualizer, say};
use crate::dialogs::Over;
use crate::model::{Choice, Column, ColumnType, Dataset, DatasetSource, choice, counted};
use crate::parse::{MOST_BYTES, ParsedTable, columns_of, parse_table, rows_of};
use crate::pick::segments;

const SAMPLE: &str =
    "Month,Harbor,Arrivals\n2025-01,Bergen,412\n2025-01,Cork,198\n2025-02,Bergen,437\n2025-02,Cork,224";

choice! {
    Source {
        File = "file", "File";
        Paste = "paste", "Paste";
    }
}

pub struct Import {
    source: Source,
    file: Option<BroughtFile>,
    text: Entity<TextareaState>,
    name: Entity<InputState>,
    table: Option<Arc<ParsedTable>>,
    columns: Vec<Column>,
    /// A few of each column's values.
    samples: Vec<String>,
    error: Option<SharedString>,
    /// What reads the file or the text; a newer one takes its place.
    reading: Option<Task<()>>,
    busy: bool,
}

/// A table read, with what is guessed of its columns.
struct Found {
    table: ParsedTable,
    columns: Vec<Column>,
    samples: Vec<String>,
}

const TOO_LARGE: &str = "There is more here than the 5 MB a table is read from.";

/// The text of a file, no further than what is read from one; odd bytes become the replacement
/// character, as a browser reads them.
fn text_of(path: &Path) -> Result<String, String> {
    let why = |error: std::io::Error| format!("The file could not be read: {error}");
    let file = std::fs::File::open(path).map_err(why)?;
    if !file.metadata().map_err(why)?.is_file() {
        return Err("This is not a file to read.".to_owned());
    }
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1).read_to_end(&mut bytes).map_err(why)?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(TOO_LARGE.to_owned());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The table in a text; none where there is nothing but space.
fn read(text: &str) -> Result<Option<Found>, String> {
    if text.len() as u64 > MOST_BYTES {
        return Err(TOO_LARGE.to_owned());
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Ok(None);
    }
    let (table, _) = parse_table(text)?;
    let columns = columns_of(&table);
    let sample = |at: usize| {
        let values = table.rows.iter().filter_map(|row| row.get(at));
        let some: Vec<&str> = values
            .map(String::as_str)
            .filter(|one| !one.is_empty())
            .take(3)
            .collect();
        some.join(", ")
    };
    let samples = (0..columns.len()).map(sample).collect();
    Ok(Some(Found {
        table,
        columns,
        samples,
    }))
}

/// A file's name as a dataset's: without its ending, with spaces for dashes.
fn title_of(name: &str) -> String {
    let stem = match name.rsplit_once('.') {
        Some((stem, ending)) if !ending.is_empty() => stem,
        _ => name,
    };
    let words = stem.split(['-', '_']);
    let mut title = String::new();
    for (at, word) in words.enumerate() {
        if at > 0 && !title.ends_with(' ') {
            title.push(' ');
        }
        title.push_str(word);
    }
    title
}

impl Import {
    fn why_not(&self, cx: &App) -> Option<SharedString> {
        if self.error.is_some() {
            return self.error.clone();
        }
        if self.table.is_none() {
            return Some(match self.source {
                Source::File => "Pick a file to read first.".into(),
                Source::Paste => "Paste rows to read first.".into(),
            });
        }
        if self.name.read(cx).value().trim().is_empty() {
            return Some("The dataset needs a name.".into());
        }
        let names: Vec<String> = self.columns.iter().map(|one| one.name.trim().to_lowercase()).collect();
        let mut seen = std::collections::HashSet::new();
        let clash = names.iter().any(|name| name.is_empty() || !seen.insert(name));
        clash.then(|| "Every column needs a name of its own.".into())
    }

    fn forget(&mut self) {
        (self.table, self.error, self.reading) = (None, None, None);
    }
}

impl Visualizer {
    pub fn ask_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.new(|cx| TextareaState::new(window, cx).placeholder(SAMPLE));
        cx.subscribe_in(&text, window, |app, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                app.read_pasted(window, cx);
            }
        })
        .detach();
        self.over = Some(Over::Import(Box::new(Import {
            source: Source::File,
            file: None,
            text,
            name: Frame::input(window, cx),
            table: None,
            columns: Vec::new(),
            samples: Vec::new(),
            error: None,
            reading: None,
            busy: false,
        })));
        cx.notify();
    }

    fn import(&mut self) -> Option<&mut Import> {
        match &mut self.over {
            Some(Over::Import(import)) => Some(import),
            _ => None,
        }
    }

    /// Reads the file brought, or lets go of the one held.
    pub fn bring(&mut self, file: Option<BroughtFile>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = self.import() else { return };
        import.file = file;
        self.read_file(window, cx);
    }

    fn read_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = self.import() else { return };
        let Some(file) = import.file.clone() else {
            import.forget();
            return cx.notify();
        };
        let title = title_of(&file.name);
        let read = cx.background_spawn(async move {
            let path = file.path.ok_or_else(|| "This is not a file to read.".to_owned())?;
            read(&text_of(&path)?)
        });
        self.follow_reading(read, title, window, cx);
    }

    fn read_pasted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = self.import() else { return };
        let text = import.text.read(cx).value();
        let read = cx.background_spawn(async move { read(&text) });
        self.follow_reading(read, "Pasted data".to_owned(), window, cx);
    }

    fn follow_reading(
        &mut self,
        read: Task<Result<Option<Found>, String>>,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let done = cx.spawn_in(window, async move |app, cx| {
            let read = read.await;
            app.update_in(cx, |app, window, cx| {
                let Some(import) = app.import() else { return };
                import.forget();
                cx.notify();
                match read {
                    Ok(None) => {}
                    Err(why) => import.error = Some(why.into()),
                    Ok(Some(read)) => {
                        (import.columns, import.samples) = (read.columns, read.samples);
                        import.table = Some(Arc::new(read.table));
                        let name = import.name.clone();
                        if name.read(cx).value().trim().is_empty() {
                            name.update(cx, |name, cx| name.set_value(title, window, cx));
                        }
                    }
                }
            })
            .ok();
        });
        if let Some(import) = self.import() {
            import.reading = Some(done);
        }
    }

    fn turn_source(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = self.import() else { return };
        import.source = source;
        import.forget();
        match source {
            Source::File => self.read_file(window, cx),
            Source::Paste => self.read_pasted(window, cx),
        }
    }

    fn change_column(&mut self, saved: &SavedCell) {
        let Some(import) = self.import() else { return };
        let Some(column) = import.columns.iter_mut().find(|one| *one.id == *saved.row) else {
            return;
        };
        match (&*saved.column, ColumnType::named(&saved.value)) {
            ("type", Some(kind)) => column.kind = kind,
            ("name", _) => column.name = saved.value.trim().to_owned(),
            _ => {}
        }
    }

    fn finish_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = self.import() else { return };
        let Some(table) = import.table.clone().filter(|_| !import.busy) else {
            return;
        };
        import.busy = true;
        cx.notify();
        let columns = import.columns.clone();
        let rows = cx.background_spawn(async move { rows_of(&table, &columns, "import") });
        cx.spawn_in(window, async move |app, cx| {
            let rows = rows.await;
            app.update_in(cx, |app, window, cx| {
                let at = now(cx);
                let Some(Over::Import(import)) = app.over.take() else {
                    return;
                };
                let from = import.file.as_ref().filter(|_| import.source == Source::File);
                let from = from.map(|file| format!("Imported from {}.", file.name));
                let made = app.datasets.create(|id| Dataset {
                    id,
                    name: import.name.read(cx).value().trim().to_owned(),
                    description: from.unwrap_or_else(|| "Pasted in.".to_owned()),
                    source: match import.source {
                        Source::File => DatasetSource::File,
                        Source::Paste => DatasetSource::Paste,
                    },
                    columns: import.columns,
                    rows: rows.into(),
                    updated_at: at,
                });
                if let Some(made) = app.frame.follow(made, cx) {
                    let rows = counted(made.rows.len(), "row");
                    say(format!("{} imported, {rows}", made.name), window, cx);
                    app.go(&format!("datasets/{}", made.id));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// One of the columns being read: its place, name and type, and a few of its values.
#[derive(Clone)]
struct Line {
    column: Column,
    sample: String,
}

fn columns(hand: &Hand) -> [TableColumn<Line>; 3] {
    let saves = || hand.hear(|app, saved: &SavedCell, _, _| app.change_column(saved));
    let types = ColumnType::ALL.iter().map(|one| (one.id().into(), one.label().into()));
    [
        TableColumn::new("name", "Column", |line: &Line| Cell::text(line.column.name.clone()))
            .share(px(144.0), 1.0)
            .edit(CellEditor::Text, |line| line.column.name.clone().into())
            .check(|_, name| name.trim().is_empty().then(|| "A column needs a name.".into()))
            .on_save(saves()),
        TableColumn::new("type", "Type", |line: &Line| Cell::text(line.column.kind.label()))
            .width(px(128.0))
            .edit(CellEditor::Choice(types.collect()), |line| line.column.kind.id().into())
            .on_save(saves()),
        TableColumn::new("sample", "Values", |line: &Line| {
            Cell::text(line.sample.clone()).muted()
        })
        .share(px(160.0), 1.4),
    ]
}

pub fn draw(import: &Import, hand: &Hand, cx: &App) -> Dialog {
    let source = segments("Source", import.source, hand, Visualizer::turn_source);
    let field = match import.source {
        Source::File => {
            let limits = FileLimits {
                accept: [".csv", ".tsv", ".json", ".txt"].map(SharedString::from).to_vec(),
                max_size: Some(MOST_BYTES),
                max_files: Some(1),
            };
            let held = import
                .file
                .iter()
                .map(|file| HeldFile::new("file", file.name.clone(), file.size));
            FileField::new("file", "File")
                .zone()
                .description(
                    "The first row names the columns. JSON is a list of objects, or of arrays under a header row.",
                )
                .kinds("CSV, TSV or JSON")
                .limits(limits)
                .files(held)
                .error(import.error.clone())
                .on_add(hand.hear(|app, files: &Vec<BroughtFile>, window, cx| {
                    app.bring(files.first().cloned(), window, cx);
                }))
                .on_remove(hand.hear(|app, _: &SharedString, window, cx| app.bring(None, window, cx)))
                .into_any_element()
        }
        Source::Paste => TextField::area(&import.text, "Rows")
            .description("Comma, semicolon or tab separated, the first row naming the columns; or JSON.")
            .rows(8)
            .mono()
            .error(import.error.clone())
            .into_any_element(),
    };
    let read = import.table.as_ref().map(|table| {
        let lines = import.columns.iter().zip(&import.samples).map(|(column, sample)| Line {
            column: column.clone(),
            sample: sample.clone(),
        });
        let lines: Vec<Line> = lines.collect();
        let table_of_columns = Table::new(
            "columns",
            "Columns",
            lines,
            |line: &Line| line.column.id.clone().into(),
            columns(hand),
        )
        .min_width(None)
        .stack_below(px(420.0))
        .fixed_columns()
        .list();
        let fields = [
            TextField::new(&import.name, "Name").required(true).into_any_element(),
            ControlField::new("columns", "Columns", table_of_columns)
                .description("Types are guessed from the values; press a name or a type to change it.")
                .into_any_element(),
        ];
        (counted(table.rows.len(), "row"), fields)
    });
    let (count, fields) = read.unzip();
    let confirm = DialogConfirm::new("Import", hand.press(Visualizer::finish_import))
        .reason(import.why_not(cx))
        .busy(import.busy)
        .busy_label("Importing");
    let dialog = Dialog::new("import", "Import data")
        .width(DialogWidth::Xl)
        .description("A CSV, TSV or JSON file, or rows pasted.")
        .confirm(confirm)
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.over = None))
        .child(
            col()
                .gap(px(16.0))
                .child(source)
                .child(field)
                .children(fields.into_iter().flatten()),
        );
    match count {
        Some(count) => dialog.note(format!("{count} read")),
        None => dialog,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_names_its_dataset() {
        assert_eq!(title_of("harbor-calls_2025.csv"), "harbor calls 2025");
        assert_eq!(title_of("a--b.tar.gz"), "a b.tar");
        assert_eq!(title_of("rows"), "rows");
    }
}
