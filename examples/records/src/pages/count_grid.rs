//! A periodic report's counts, each kept as it is entered. The person sets the questions in rows (a
//! column per cell of the cut, banded by its smaller category, and a total) or in columns (a row
//! per cell under its band, a column per question under its part).

use gpui::{Context, Entity, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Button, Cell, CellEditor, Column, ControlSize, InputState, SavedCell, SearchField, Section, Segment, Segmented,
    Table, row,
};
use tidevann_shared::Frame;

use super::fill::Fill;
use crate::app::{Hand, Records};
use crate::data::forms::{AnswerValue, Answers, CountGrid, cell_key, grid_cells};

/// A run of counts this long or longer is searched, and can show only what is still unfilled.
const LONG_RUN: usize = 8;

/// What the grid narrows to.
pub struct GridView {
    query: Entity<InputState>,
    unfilled: bool,
}

impl GridView {
    pub fn new(window: &mut Window, cx: &mut Context<Records>) -> Self {
        Self {
            query: Frame::input(window, cx),
            unfilled: false,
        }
    }
}

/// One line of the grid: a question across every cell of the cut, or a cell across every question.
#[derive(Clone)]
struct Line {
    id: SharedString,
    label: SharedString,
    /// The question's part, or the cell's band.
    group: Option<SharedString>,
    /// Its counts, one for each column.
    counts: Vec<Option<f64>>,
}

impl Line {
    fn total(&self) -> f64 {
        self.counts.iter().flatten().sum()
    }
}

/// Why a count is refused before it is kept.
fn refused(typed: &str) -> Option<SharedString> {
    let count: f64 = typed.trim().parse().ok()?;
    if count.fract() != 0.0 || count < 0.0 {
        Some("Counts are whole numbers, 0 or more.".into())
    } else if count > 999.0 {
        Some("A month holds at most 999. Check the count with the station.".into())
    } else {
        None
    }
}

/// The answer's key at a line and a column.
fn key(across: bool, line: &str, column: &str) -> String {
    if across {
        cell_key(column, line)
    } else {
        cell_key(line, column)
    }
}

/// The lines and the columns: each its id, its name and the group or the band it stands in.
type Sides = [Vec<(SharedString, SharedString, Option<SharedString>)>; 2];

fn sides(grid: &CountGrid, across: bool) -> Sides {
    let questions = grid.rows.iter();
    let questions = questions.map(|row| (row.id.into(), row.label.into(), Some(row.part.into())));
    let cells = grid_cells(grid).into_iter();
    let cells = cells.map(|cell| (cell.value.into(), cell.label.into(), cell.band.map(Into::into)));
    if across {
        [cells.collect(), questions.collect()]
    } else {
        [questions.collect(), cells.collect()]
    }
}

fn lines(grid: &CountGrid, across: bool, answers: &Answers) -> Vec<Line> {
    let [lines, columns] = sides(grid, across);
    let lines = lines.into_iter().map(|(id, label, group)| Line {
        counts: columns
            .iter()
            .map(|(column, ..)| answers.number(&key(across, &id, column)))
            .collect(),
        id,
        label,
        group,
    });
    lines.collect()
}

/// What the cut is by, and what names one of its cells: in bands the larger category, as the band
/// names the smaller.
fn cut(grid: &CountGrid) -> (String, String) {
    let Some((by, within)) = grid.within else {
        return (grid.by.into(), grid.by.into());
    };
    let whole = format!("{} and {by}", grid.by);
    let banded = grid_cells(grid).iter().any(|cell| cell.band.is_some());
    let named = match banded {
        false => whole.clone(),
        true if grid.categories.len() > within.len() => grid.by.into(),
        true => by.into(),
    };
    (whole, named)
}

fn capitalized(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters.clone()).collect()
}

fn columns(grid: &CountGrid, across: bool, hand: &Hand) -> Vec<Column<Line>> {
    let [_, over] = sides(grid, across);
    let label = Column::new(
        "label",
        if across {
            capitalized(&cut(grid).1)
        } else {
            "Question".into()
        },
        |line: &Line| line.label.clone(),
    );
    let label = if across {
        label.width(px(144.0))
    } else {
        label.share(px(224.0), 1.0)
    };
    let counts = over.into_iter().enumerate().map(|(at, (id, name, band))| {
        let column = Column::new(id, name, move |line: &Line| {
            line.counts[at].map(locale_number).unwrap_or_default()
        })
        .end()
        .aggregate(move |lines| locale_number(lines.iter().filter_map(|line| line.counts[at]).sum()))
        .edit(CellEditor::Number, move |line| {
            line.counts[at]
                .map(|count| count.to_string())
                .unwrap_or_default()
                .into()
        })
        .check(|_, typed| refused(typed))
        .on_save(hand.hear(move |app, saved: &SavedCell, _, _| {
            let count = saved.value.trim().parse().ok();
            if let Some(fill) = app.holds::<Fill>() {
                fill.set(&key(across, &saved.row, &saved.column), count.map(AnswerValue::Number));
            }
        }));
        let column = if across {
            column.share(px(112.0), 1.0)
        } else {
            column.width(px(104.0))
        };
        match band {
            Some(band) => column.band(band),
            None => column,
        }
    });
    let total = (!across).then(|| {
        Column::new("total", "Total", |line: &Line| {
            Cell::text(locale_number(line.total())).strong()
        })
        .width(px(104.0))
        .end()
        .aggregate(|lines| locale_number(lines.iter().map(|line| line.total()).sum()))
    });
    [label].into_iter().chain(counts).chain(total).collect()
}

pub fn draw(fill: &Fill, grid: &CountGrid, across: bool, hand: &Hand, cx: &gpui::App) -> impl IntoElement + use<> {
    let all = lines(grid, across, &fill.answers);
    let long = all.len() >= LONG_RUN;
    let asked = fill.grid.query.read(cx).value().trim().to_lowercase();
    let unfilled = fill.grid.unfilled && long;
    let mut shown = all;
    shown.retain(|line| {
        let group = line.group.as_deref().unwrap_or_default();
        let found = !long || format!("{group} {}", line.label).to_lowercase().contains(&asked);
        found && (!unfilled || line.counts.iter().any(Option::is_none))
    });
    let only = long.then(|| {
        Button::new("unfilled", "Unfilled only")
            .size(ControlSize::Sm)
            .outline()
            .pressed(unfilled)
            .on_click(hand.press(|app, _, _| {
                if let Some(fill) = app.holds::<Fill>() {
                    fill.grid.unfilled = !fill.grid.unfilled;
                }
            }))
    });
    let sides = Segmented::new(
        "sides",
        "Where the questions go",
        [
            Segment::new("rows", "Questions in rows"),
            Segment::new("columns", "Questions in columns"),
        ],
    )
    .value(SharedString::from(if across { "columns" } else { "rows" }))
    .on_change(hand.hear(|app, to: &SharedString, _, _| app.prefs.questions_across = to == "columns"));
    let grouped = shown.iter().any(|line| line.group.is_some());
    // a grid of its own each way round: what is folded or open in one is nothing in the other
    let id = if across { "counts-across" } else { "counts" };
    let table = Table::new(
        id,
        "Counts",
        shown,
        |line: &Line| line.id.clone(),
        columns(grid, across, hand),
    )
    .named(|line| line.label.clone())
    .list()
    .unframed()
    .no_hover()
    .stack_below(px(720.0))
    .toolbar(row().flex_wrap().gap(px(8.0)).children(only).child(sides))
    .empty(if unfilled && asked.is_empty() {
        "Every count is filled."
    } else {
        "Nothing matches."
    });
    let table = if grouped {
        table.group_by(|line| line.group.clone().unwrap_or_default())
    } else {
        table
    };
    let table = if long {
        table.search(SearchField::new(&fill.grid.query).placeholder("Search"))
    } else {
        table
    };
    Section::new("counts", "Counts")
        .description(format!(
            "By {}. Each count is kept as it is entered; Tab moves to the next, Enter down.",
            cut(grid).0
        ))
        .meta(fill.form.kind.label())
        .flush()
        .child(table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::forms::form_of;

    #[test]
    fn a_grid_turns_with_its_counts() {
        let form = form_of("FRM-MONTH").expect("a form");
        let grid = form.grid.as_ref().expect("a grid");
        let mut answers = Answers::default();
        answers.set("missed.river-am", Some(AnswerValue::Number(4.0)));
        let down = lines(grid, false, &answers);
        assert_eq!((down.len(), down[1].counts[0], down[1].total()), (10, Some(4.0), 4.0));
        let across = lines(grid, true, &answers);
        assert_eq!((across.len(), across[0].counts[1]), (8, Some(4.0)));
        assert_eq!(
            cut(grid),
            ("kind of site and time of day".into(), "kind of site".into())
        );
    }

    #[test]
    fn a_count_is_whole_and_fits_a_month() {
        assert_eq!(refused("12"), None);
        assert!(refused("1.5").is_some());
        assert!(refused("-1").is_some());
        assert!(refused("1000").is_some());
    }
}
