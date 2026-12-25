//! A dataset on its own page: its rows searched, filtered and edited in place, its columns renamed
//! and retyped, and the charts drawn from it.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, Button, ButtonVariant, Cell, CellEditor, Column as TableColumn, ControlSize, Filter, FilterBar, IconButton,
    InlineEdit, InputState, Menu, MenuItem, PageHeader, RowAction, SavedCell, SearchField, Table, Tabs, TextExt as _,
    TextRole, Tooltip, WeekStart, col, icons, now, row, tokens,
};
use sokkel_gpui_charts::data::Cell as Value;
use tidevann_shared::{Demo as _, Frame};

use crate::app::{Hand, Visualizer, say};
use crate::chart_view::sorted;
use crate::dialogs::Over;
use crate::files::save_dataset;
use crate::model::{Choice, Column, ColumnType, DataRow, Dataset, Preferences, SavedChart, counted, fresh_id};
use crate::parse::normalize;
use crate::seed::REGION_NAMES;
use crate::shape::{Readings, formatter};

/// What the page holds: its tab, what is looked for among the rows, and the rows chosen.
pub struct Desk {
    tab: SharedString,
    query: Entity<InputState>,
    filters: Vec<Filter>,
    chosen: Vec<SharedString>,
    /// The rows found, until the data or what is looked for changes.
    found: RefCell<Option<Found>>,
    facts: RefCell<Option<Facts>>,
}

struct Found {
    read: Rc<Readings>,
    query: String,
    filters: Vec<Filter>,
    /// Where each stands among the dataset's rows.
    rows: Rc<Vec<usize>>,
}

struct Facts {
    read: Rc<Readings>,
    prefs: Preferences,
    lines: Rc<Vec<Line>>,
}

/// A column with what its values are.
struct Line {
    column: Column,
    range: String,
    empty: usize,
    unread: usize,
}

impl Desk {
    pub fn new(window: &mut Window, cx: &mut Context<Visualizer>) -> Self {
        Self {
            tab: "rows".into(),
            query: Frame::input(window, cx),
            filters: Vec::new(),
            chosen: Vec::new(),
            found: RefCell::default(),
            facts: RefCell::default(),
        }
    }

    fn rows(&self, read: &Rc<Readings>, cx: &App) -> Rc<Vec<usize>> {
        let query = self.query.read(cx).value().trim().to_lowercase();
        let mut kept = self.found.borrow_mut();
        let same = |was: &&Found| Rc::ptr_eq(&was.read, read) && was.query == query && was.filters == self.filters;
        if let Some(was) = kept.as_ref().filter(same) {
            return was.rows.clone();
        }
        let holds = |at: &usize| {
            let cells = &read.dataset.rows[*at].cells;
            query.is_empty() || cells.iter().any(|text| text.to_lowercase().contains(&query))
        };
        let rows: Vec<usize> = read.passing(&self.filters).into_iter().filter(holds).collect();
        let rows = Rc::new(rows);
        *kept = Some(Found {
            read: read.clone(),
            query,
            filters: self.filters.clone(),
            rows: rows.clone(),
        });
        rows
    }

    fn lines(&self, read: &Rc<Readings>, prefs: &Preferences) -> Rc<Vec<Line>> {
        let mut kept = self.facts.borrow_mut();
        if let Some(was) = kept
            .as_ref()
            .filter(|was| Rc::ptr_eq(&was.read, read) && was.prefs == *prefs)
        {
            return was.lines.clone();
        }
        let columns = read.dataset.columns.iter().enumerate();
        let lines = columns.map(|(at, column)| line_of(read, at, column, prefs)).collect();
        let lines = Rc::new(lines);
        *kept = Some(Facts {
            read: read.clone(),
            prefs: prefs.clone(),
            lines: Rc::clone(&lines),
        });
        lines
    }
}

/// The text of a cell as it is kept.
fn text_of(dataset: &Dataset, row: usize, at: usize) -> &str {
    dataset.rows[row].cells.get(at).map_or("", String::as_str)
}

fn line_of(read: &Readings, at: usize, column: &Column, prefs: &Preferences) -> Line {
    let (mut empty, mut unread) = (0, 0);
    let mut numbers: Option<(f64, f64)> = None;
    let mut names: HashSet<&str> = HashSet::new();
    for (row, values) in read.rows.iter().enumerate() {
        match &values[at] {
            Value::Number(value) => {
                let (least, most) = numbers.unwrap_or((*value, *value));
                numbers = Some((least.min(*value), most.max(*value)));
            }
            Value::Text(text) => {
                names.insert(text);
            }
            Value::Null if text_of(&read.dataset, row, at).is_empty() => empty += 1,
            Value::Null => unread += 1,
        }
    }
    let write = formatter(prefs);
    let days = || Some((names.iter().min()?, names.iter().max()?));
    let range = match (numbers, column.kind) {
        (Some((least, most)), _) => format!("{} to {}", write(least), write(most)),
        (None, ColumnType::Date) if !names.is_empty() => {
            days().map_or_else(String::new, |(first, last)| format!("{first} to {last}"))
        }
        _ => counted(names.len(), "value"),
    };
    Line {
        column: column.clone(),
        range,
        empty,
        unread,
    }
}

impl Visualizer {
    fn desk(&mut self) -> Option<&mut Desk> {
        match &mut self.page {
            crate::pages::Page::Dataset(desk) => Some(desk),
            _ => None,
        }
    }

    /// Changes the dataset shown, as of now.
    fn write(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Dataset)) -> bool {
        let Some(id) = self.dataset().map(|one| one.id.clone()) else {
            return false;
        };
        let at = now(cx);
        let saved = self.datasets.update(&id, |dataset| {
            change(dataset);
            dataset.updated_at = at;
        });
        self.frame.follow(saved, cx).is_some()
    }

    fn save_cell(&mut self, saved: &SavedCell, cx: &mut Context<Self>) {
        self.write(cx, |dataset| {
            let Some(at) = dataset.at(Some(&saved.column)) else {
                return;
            };
            let text = normalize(&saved.value, dataset.columns[at].kind);
            let mut rows = Rc::make_mut(&mut dataset.rows).iter_mut();
            if let Some(row) = rows.find(|row| *row.id == *saved.row) {
                set_cell(row, at, text);
            }
        });
    }

    fn add_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = self.write(cx, |dataset| {
            let row = DataRow {
                id: fresh_row(dataset),
                cells: vec![String::new(); dataset.columns.len()],
            };
            Rc::make_mut(&mut dataset.rows).insert(0, row);
        });
        if made {
            say("A blank row added at the top", window, cx);
        }
    }

    fn duplicate_row(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let made = self.write(cx, |dataset| {
            let Some(at) = dataset.rows.iter().position(|row| row.id == id) else {
                return;
            };
            let row = DataRow {
                id: fresh_row(dataset),
                cells: dataset.rows[at].cells.clone(),
            };
            Rc::make_mut(&mut dataset.rows).insert(at + 1, row);
        });
        if made {
            say("Row duplicated", window, cx);
        }
    }

    fn delete_rows(&mut self, ids: &[SharedString], window: &mut Window, cx: &mut Context<Self>) {
        let ids: HashSet<&str> = ids.iter().map(|id| &**id).collect();
        let gone = |id: &str| ids.contains(id);
        if self.write(cx, |dataset| {
            Rc::make_mut(&mut dataset.rows).retain(|row| !gone(&row.id))
        }) {
            if let Some(desk) = self.desk() {
                desk.chosen.retain(|id| !gone(id));
            }
            say(format!("{} deleted", counted(ids.len(), "row")), window, cx);
        }
    }

    fn save_column(&mut self, saved: &SavedCell, cx: &mut Context<Self>) {
        let kind = ColumnType::named(&saved.value);
        self.write(cx, |dataset| {
            let Some(at) = dataset.at(Some(&saved.row)) else { return };
            match (&*saved.column, kind) {
                ("type", Some(kind)) => {
                    dataset.columns[at].kind = kind;
                    for row in Rc::make_mut(&mut dataset.rows) {
                        let text = normalize(row.cells.get(at).map_or("", String::as_str), kind);
                        set_cell(row, at, text);
                    }
                }
                ("name", _) => dataset.columns[at].name = saved.value.trim().to_owned(),
                _ => {}
            }
        });
    }

    fn add_column(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dataset) = self.dataset() else { return };
        let columns = &dataset.columns;
        let mut ids = (columns.len() + 1..).map(|at| format!("c{at}"));
        let id = ids.find(|id| columns.iter().all(|one| one.id != *id));
        let mut names = std::iter::once("New column".to_owned()).chain((2..).map(|at| format!("New column {at}")));
        let free = |name: &String| columns.iter().all(|one| one.name.to_lowercase() != name.to_lowercase());
        let name = names.find(free);
        let (Some(id), Some(name)) = (id, name) else { return };
        let column = Column::new(id, name.clone(), ColumnType::Text);
        let made = self.write(cx, |dataset| {
            let width = dataset.columns.len();
            for row in Rc::make_mut(&mut dataset.rows) {
                set_cell(row, width, String::new());
            }
            dataset.columns.push(column);
        });
        if made {
            say(format!("{name} added; press its name to rename it"), window, cx);
        }
    }

    pub fn delete_column(&mut self, dataset: &str, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((at, name)) = self.dataset().filter(|one| one.id == dataset).and_then(|one| {
            let at = one.at(Some(id))?;
            Some((at, one.columns[at].name.clone()))
        }) else {
            return;
        };
        let gone = self.write(cx, |dataset| {
            for row in Rc::make_mut(&mut dataset.rows) {
                if at < row.cells.len() {
                    row.cells.remove(at);
                }
            }
            dataset.columns.remove(at);
        });
        if gone {
            // a filter on it would go on hiding rows with nothing to show for it
            if let Some(desk) = self.desk() {
                desk.filters.retain(|filter| *filter.field != *id);
            }
            say(format!("{name} deleted"), window, cx);
        }
    }

    fn duplicate_dataset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dataset) = self.dataset().cloned() else { return };
        let updated_at = now(cx);
        let made = self.datasets.create(|id| Dataset {
            id,
            name: format!("{} copy", dataset.name),
            updated_at,
            ..dataset
        });
        if let Some(made) = self.frame.follow(made, cx) {
            say(format!("{} made", made.name), window, cx);
            self.go(&format!("datasets/{}", made.id));
        }
    }
}

fn set_cell(row: &mut DataRow, at: usize, text: String) {
    if row.cells.len() <= at {
        row.cells.resize(at + 1, String::new());
    }
    row.cells[at] = text;
}

fn fresh_row(dataset: &Dataset) -> String {
    let taken = |id: &str| dataset.rows.iter().any(|row| row.id == id);
    fresh_id("row", dataset.rows.len() + 1, taken)
}

/// The editor a column's cells open, by its type.
fn editor(kind: ColumnType) -> CellEditor {
    match kind {
        ColumnType::Text => CellEditor::Text,
        ColumnType::Number => CellEditor::Number,
        ColumnType::Date => CellEditor::Date(WeekStart::default()),
        ColumnType::Region => {
            let names = REGION_NAMES.iter().map(|name| ((*name).into(), (*name).into()));
            CellEditor::Choice(names.collect())
        }
    }
}

fn row_column(read: &Rc<Readings>, at: usize, prefs: &Preferences, hand: &Hand) -> TableColumn<usize> {
    let column = &read.dataset.columns[at];
    let kind = column.kind;
    let write = formatter(prefs);
    let (drawn, sorts, edits) = (read.clone(), read.clone(), read.clone());
    let cell = move |line: &usize, window: &mut Window, cx: &mut App| {
        let text = text_of(&drawn.dataset, *line, at);
        match &drawn.rows[*line][at] {
            _ if text.is_empty() => Cell::text("-").muted(),
            Value::Null => {
                // it stays as it was typed, and says why it is in the critical ink
                let ink = tokens(window, cx).color("critical-ink");
                let words = div().truncate().text_color(ink).child(text.to_owned());
                let why = Tooltip::new(format!("Not a {}: kept as typed", kind.id()));
                Cell::element(why.on(("unread", *line), false, words, window, cx))
            }
            Value::Number(value) => Cell::text(write(*value)),
            Value::Text(text) => Cell::text(text.clone()),
        }
    };
    let head = format!("{} \u{b7} {}", column.name, kind.id());
    let value = move |line: &usize| {
        let unread = matches!(edits.rows[*line][at], Value::Null);
        match kind {
            // an editor of numbers or days holds nothing that is not one
            ColumnType::Number | ColumnType::Date if unread => SharedString::default(),
            _ => text_of(&edits.dataset, *line, at).to_owned().into(),
        }
    };
    let drawn = TableColumn::drawn(column.id.clone(), head, cell)
        .sort(move |line: &usize| sorted(&sorts.rows[*line][at]))
        .edit(editor(kind), value)
        .on_save(hand.hear(|app, saved: &SavedCell, _, cx| app.save_cell(saved, cx)));
    match kind {
        ColumnType::Number => drawn.width(px(144.0)).end(),
        ColumnType::Date => drawn.width(px(144.0)),
        ColumnType::Text | ColumnType::Region => drawn.share(px(144.0), 1.0),
    }
}

fn rows_table(app: &Visualizer, dataset: &Dataset, desk: &Desk, hand: &Hand, cx: &App) -> Table<usize> {
    let read = app.readings(dataset);
    let shown = desk.rows(&read, cx);
    let columns = (0..dataset.columns.len()).map(|at| row_column(&read, at, &app.prefs, hand));
    let filters = FilterBar::new("filters", read.fields.clone())
        .filters(desk.filters.iter().cloned())
        .on_change(hand.hear(|app, filters: &[Filter], _, _| {
            if let Some(desk) = app.desk() {
                desk.filters = filters.to_vec();
            }
        }));
    let add = Button::new("add-row", "Row")
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::PLUS)
        .on_click(hand.press(Visualizer::add_row));
    let looking = !desk.filters.is_empty() || !desk.query.read(cx).value().trim().is_empty();
    let (keys, bulk, acts) = (read.clone(), hand.clone(), hand.clone());
    let acting = read.clone();
    let columns: Vec<_> = columns.collect();
    Table::new(
        "rows",
        "Rows",
        shown,
        move |line: &usize| keys.dataset.rows[*line].id.clone().into(),
        columns,
    )
    .fill()
    .search(SearchField::new(&desk.query).placeholder("Search"))
    .toolbar(row().flex_wrap().gap(px(8.0)).child(filters).child(add))
    .total(dataset.rows.len())
    .selectable()
    .selected(desk.chosen.iter().cloned())
    .on_select(hand.hear(|app, chosen: &[SharedString], _, _| {
        if let Some(desk) = app.desk() {
            desk.chosen = chosen.to_vec();
        }
    }))
    .bulk(move |chosen, _, _| {
        let ids = chosen.to_vec();
        Button::new("delete-rows", format!("Delete {}", ids.len()))
            .outline()
            .size(ControlSize::Sm)
            .icon(icons::TRASH_2)
            .on_click(bulk.press(move |app, window, cx| app.delete_rows(&ids, window, cx)))
    })
    .actions(move |line| {
        let id = SharedString::from(acting.dataset.rows[*line].id.clone());
        let copied = id.clone();
        let duplicate = acts.act(move |app, window, cx| app.duplicate_row(&copied, window, cx));
        let delete = acts.act(move |app, window, cx| app.delete_rows(std::slice::from_ref(&id), window, cx));
        vec![
            RowAction::new("Duplicate row", duplicate).icon(icons::COPY),
            RowAction::new("Delete row", delete).icon(icons::TRASH_2).destructive(),
        ]
    })
    .actions_on_hover()
    .row_words(|count| counted(count, "row"))
    .min_width(px(640.0))
    .empty(if looking {
        "No rows match the search and filters."
    } else {
        "No rows yet. Add one, or import data."
    })
}

fn columns_table(app: &Visualizer, dataset: &Dataset, desk: &Desk, hand: &Hand) -> Table<Line> {
    let lines = desk.lines(&app.readings(dataset), &app.prefs);
    let types = ColumnType::ALL.iter().map(|one| (one.id().into(), one.label().into()));
    let saves = || hand.hear(|app, saved: &SavedCell, _, cx| app.save_column(saved, cx));
    let names: Vec<(String, String)> = dataset
        .columns
        .iter()
        .map(|column| (column.id.clone(), column.name.to_lowercase()))
        .collect();
    let named = move |line: &Line, name: &str| {
        let name = name.trim().to_lowercase();
        if name.is_empty() {
            return Some("A column needs a name.".into());
        }
        let another = names.iter().any(|(id, one)| *id != line.column.id && *one == name);
        another.then(|| "Another column has this name.".into())
    };
    let columns = [
        TableColumn::new("name", "Column", |line: &Line| Cell::text(line.column.name.clone()))
            .share(px(160.0), 1.0)
            .edit(CellEditor::Text, |line| line.column.name.clone().into())
            .check(named)
            .on_save(saves()),
        TableColumn::new("type", "Type", |line: &Line| Cell::text(line.column.kind.label()))
            .width(px(128.0))
            .edit(CellEditor::Choice(types.collect()), |line| line.column.kind.id().into())
            .on_save(saves()),
        TableColumn::new("range", "Values", |line: &Line| Cell::text(line.range.clone())).share(px(160.0), 1.2),
        TableColumn::new("empty", "Empty", |line: &Line| Cell::text(line.empty.to_string()))
            .width(px(80.0))
            .end(),
        TableColumn::new("unread", "Unread", |line: &Line| {
            let count = Cell::text(line.unread.to_string());
            if line.unread > 0 {
                count.ink("critical-ink")
            } else {
                count
            }
        })
        .width(px(88.0))
        .end(),
    ];
    let add = Button::new("add-column", "Column")
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::PLUS)
        .on_click(hand.press(Visualizer::add_column));
    let (acts, id) = (hand.clone(), dataset.id.clone());
    Table::new(
        "columns",
        "Columns",
        lines,
        |line: &Line| line.column.id.clone().into(),
        columns,
    )
    .toolbar(add)
    .actions(move |line| {
        let (dataset, column) = (id.clone(), line.column.id.clone());
        let ask = acts.act(move |app, _, _| {
            app.over = Some(Over::DeleteColumn {
                dataset: dataset.clone(),
                column: column.clone(),
            });
        });
        vec![RowAction::new("Delete column", ask).icon(icons::TRASH_2).destructive()]
    })
    .row_words(|count| counted(count, "column"))
    .min_width(px(576.0))
    .foot(
        "A name or a type changes in place; a type change rewrites the values it can read, and keeps the rest as \
         typed.",
    )
}

fn charts_table(
    dataset: &Dataset,
    drawn: Vec<SavedChart>,
    hand: &Hand,
    window: &Window,
    cx: &App,
) -> Table<SavedChart> {
    let t = tokens(window, cx);
    let columns = [
        TableColumn::new("name", "Chart", |chart: &SavedChart| Cell::text(chart.name.clone())).share(px(192.0), 1.0),
        TableColumn::new("view", "View", |chart: &SavedChart| Cell::text(chart.spec.view.label())).width(px(128.0)),
    ];
    let build = hand.go(format!("build/{}", dataset.id));
    let nothing = row()
        .flex_wrap()
        .gap(px(8.0))
        .p(px(16.0))
        .child(
            div()
                .text_role(&t, TextRole::Sm)
                .text_color(t.color("muted-foreground"))
                .child("No chart is drawn from this dataset yet."),
        )
        .child(
            Button::new("first-chart", "New chart")
                .outline()
                .size(ControlSize::Sm)
                .on_click(move |_, window, cx| build(window, cx)),
        );
    let opens = hand.clone();
    Table::new(
        "charts",
        "Charts",
        drawn,
        |chart: &SavedChart| chart.id.clone().into(),
        columns,
    )
    .on_open(move |chart, window, cx| opens.go(format!("charts/{}", chart.id))(window, cx))
    .chevron()
    .list()
    .min_width(None)
    .empty_element(nothing)
}

fn more(dataset: &Dataset, hand: &Hand) -> Menu {
    let (saved, id) = (dataset.clone(), dataset.id.clone());
    let items = [
        MenuItem::action("Download CSV", move |_, window, cx| save_dataset(&saved, window, cx))
            .icon(icons::DOWNLOAD)
            .into(),
        MenuItem::action("Duplicate", hand.press(Visualizer::duplicate_dataset))
            .icon(icons::COPY)
            .into(),
        MenuItem::Separator,
        MenuItem::action(
            "Delete",
            hand.press(move |app, _, _| app.over = Some(Over::DeleteDataset(id.clone()))),
        )
        .icon(icons::TRASH_2)
        .destructive()
        .into(),
    ];
    Menu::new("more", items)
        .align(Align::End)
        .min_width(px(208.0))
        .trigger(|menu, _, cx| {
            IconButton::new("more", icons::ELLIPSIS, "More")
                .variant(ButtonVariant::Outline)
                .size(ControlSize::Sm)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

pub fn draw(
    app: &Visualizer,
    dataset: &Dataset,
    desk: &Desk,
    hand: &Hand,
    window: &mut Window,
    cx: &mut App,
) -> [AnyElement; 2] {
    let named = |id: &str| SharedString::from(format!("{id}-{}", dataset.id));
    let title = InlineEdit::text(named("name"), "Name", dataset.name.clone())
        .title()
        .check(|name: &SharedString| name.trim().is_empty().then_some("A dataset needs a name."))
        .on_save(hand.hear(|app, name: &SharedString, _, cx| {
            app.write(cx, |dataset| dataset.name = name.trim().to_owned());
        }));
    let description = InlineEdit::lines(named("description"), "Description", dataset.description.clone())
        .placeholder("Add a description")
        .on_save(hand.hear(|app, words: &SharedString, _, cx| {
            app.write(cx, |dataset| dataset.description = words.trim().to_owned());
        }));
    let build = hand.go(format!("build/{}", dataset.id));
    let build = Button::new("new-chart", "New chart")
        .size(ControlSize::Sm)
        .icon(icons::CHART_COLUMN)
        .on_click(move |_, window, cx| build(window, cx));
    let size = format!(
        "{}, {}",
        counted(dataset.rows.len(), "row"),
        counted(dataset.columns.len(), "column")
    );
    let header = PageHeader::new("header", dataset.name.clone())
        .title_element(title)
        .count(size)
        .description_element(description)
        .action(more(dataset, hand))
        .action(build);

    let charts = app.charts.rows().iter();
    let drawn: Vec<SavedChart> = charts.filter(|chart| chart.dataset_id == dataset.id).cloned().collect();
    let charts = match drawn.len() {
        0 => "Charts".to_owned(),
        count => format!("Charts ({count})"),
    };
    let tabs = [
        ("rows", "Rows".to_owned()),
        ("columns", "Columns".to_owned()),
        ("charts", charts),
    ];
    let tabs = Tabs::new("tabs", "What the dataset holds", tabs, desk.tab.clone()).on_change(hand.hear(
        |app, tab: &SharedString, _, _| {
            if let Some(desk) = app.desk() {
                desk.tab = tab.clone();
            }
        },
    ));
    let table = match &*desk.tab {
        "columns" => columns_table(app, dataset, desk, hand).into_any_element(),
        "charts" => charts_table(dataset, drawn, hand, window, cx).into_any_element(),
        _ => rows_table(app, dataset, desk, hand, cx).into_any_element(),
    };
    let body = col().flex_1().min_h_0().gap(px(8.0)).child(tabs).child(table);
    [header.into_any_element(), body.into_any_element()]
}
