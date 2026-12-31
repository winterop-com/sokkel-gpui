//! Scorecard (sokkel-ui's `ScoreTable`): rows against periods or measures, with the color of each value from a scale.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Cell, CellFill, Column, Table, TextExt, TextRole, Tokens, icons, locale, probe, row, tokens, word};

use crate::data::format_value_in;
use crate::radial::step_at;
use crate::{ChartStep, Format, threshold_color, token_color};

/// How a [`ScoreTable`] shows the step of a value on its scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScoreFill {
    /// A tint of the color behind the value.
    #[default]
    Tint,
    /// The color itself behind the value.
    Solid,
    /// A dot beside the value.
    Dot,
}

/// A column of a [`ScoreTable`]: a period or a measure. What it does not set comes from the table.
#[derive(Clone)]
pub struct ScoreColumn {
    label: SharedString,
    steps: Option<Rc<[ChartStep]>>,
    unit: Option<SharedString>,
    decimals: Option<usize>,
    format: Option<Format>,
    lower_is_better: Option<bool>,
}

impl ScoreColumn {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            steps: None,
            unit: None,
            decimals: None,
            format: None,
            lower_is_better: None,
        }
    }

    /// The scale of this column.
    pub fn steps(mut self, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        self.steps = Some(steps.into_iter().collect());
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// Writes every value of this column, with its unit.
    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    /// Whether a lower value is an improvement, for the marks of [`ScoreTable::trend`].
    pub fn lower_is_better(mut self, lower: bool) -> Self {
        self.lower_is_better = Some(lower);
        self
    }
}

/// A row of a [`ScoreTable`].
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreRow {
    key: SharedString,
    label: SharedString,
    values: Vec<Option<f64>>,
    group: Option<SharedString>,
}

impl ScoreRow {
    /// The subject of the row and its values, in the order of the columns. `None` is a value that is missing. The label
    /// is also the key.
    pub fn new<V: Into<Option<f64>>>(label: impl Into<SharedString>, values: impl IntoIterator<Item = V>) -> Self {
        let label = label.into();
        Self {
            key: label.clone(),
            label,
            values: values.into_iter().map(Into::into).collect(),
            group: None,
        }
    }

    /// A unique name, for rows of which two can have the same label.
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = key.into();
        self
    }

    /// Puts the row below the heading of a group. The group folds.
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    fn value(&self, at: usize) -> Option<f64> {
        self.values.get(at).copied().flatten().filter(|value| value.is_finite())
    }
}

/// A table of values against a scale, such as the success rate of each site in each month. The color of a value is that
/// of its step. The names of the steps are only for a screen reader, so put a [`crate::ThresholdLegend`] with the same
/// steps near the table.
///
/// The first column stays in place while the others scroll in a narrow place.
#[derive(IntoElement)]
pub struct ScoreTable {
    id: ElementId,
    label: SharedString,
    columns: Vec<ScoreColumn>,
    rows: Rc<Vec<ScoreRow>>,
    steps: Rc<[ChartStep]>,
    unit: SharedString,
    decimals: Option<usize>,
    format: Option<Format>,
    fill: ScoreFill,
    trend: bool,
    lower_is_better: bool,
    name_header: Option<SharedString>,
    framed: bool,
}

impl ScoreTable {
    /// `label` is the name of the table for a screen reader. Give the same `Rc` while the rows are the same.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        columns: impl IntoIterator<Item = ScoreColumn>,
        rows: impl Into<Rc<Vec<ScoreRow>>>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            columns: columns.into_iter().collect(),
            rows: rows.into(),
            steps: Rc::new([]),
            unit: SharedString::default(),
            decimals: None,
            format: None,
            fill: ScoreFill::default(),
            trend: false,
            lower_is_better: false,
            name_header: None,
            framed: true,
        }
    }

    /// The scale of each column that has none of its own.
    pub fn steps(mut self, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        self.steps = steps.into_iter().collect();
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// Writes every value, with its unit.
    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    pub fn fill(mut self, fill: ScoreFill) -> Self {
        self.fill = fill;
        self
    }

    /// Marks each value as up or down from the column before it, in the color of an improvement or of the opposite. Use
    /// it for periods, and not for measures.
    pub fn trend(mut self) -> Self {
        self.trend = true;
        self
    }

    /// A lower value is an improvement, for the marks of [`ScoreTable::trend`].
    pub fn lower_is_better(mut self) -> Self {
        self.lower_is_better = true;
        self
    }

    /// The head of the first column.
    pub fn name_header(mut self, words: impl Into<SharedString>) -> Self {
        self.name_header = Some(words.into());
        self
    }

    /// Removes the frame of the table, for a place in a panel that has a frame.
    pub fn unframed(mut self) -> Self {
        self.framed = false;
        self
    }
}

/// A value against the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Up,
    Down,
    Same,
}

impl Turn {
    fn of(value: f64, before: f64) -> Self {
        match value.partial_cmp(&before) {
            Some(std::cmp::Ordering::Greater) => Self::Up,
            Some(std::cmp::Ordering::Less) => Self::Down,
            _ => Self::Same,
        }
    }

    fn ink(self, lower_is_better: bool) -> &'static str {
        match self {
            Self::Same => "muted-foreground",
            _ if (self == Self::Up) != lower_is_better => "good-ink",
            _ => "critical-ink",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Up => "score.up",
            Self::Down => "score.down",
            Self::Same => "score.same",
        }
    }
}

/// How the values of one column show.
struct Look {
    at: usize,
    steps: Rc<[ChartStep]>,
    write: Format,
    fill: ScoreFill,
    trend: bool,
    lower_is_better: bool,
}

impl Look {
    fn color(&self, row: &ScoreRow) -> Option<&str> {
        threshold_color(Some(row.value(self.at)?), &self.steps)
    }

    fn draw(&self, one: &ScoreRow, t: &Tokens, cx: &App) -> AnyElement {
        let id = SharedString::from(format!("{}-{}", one.key, self.at));
        let Some(value) = one.value(self.at) else {
            let words = word(cx, "score.noData");
            return div()
                .id(id)
                .relative()
                .role(Role::Label)
                .aria_label(words.clone())
                .child(probe(words))
                .text_color(t.color("muted-foreground"))
                .child("\u{2013}")
                .into_any_element();
        };
        let written = SharedString::from((self.write)(value));
        let before = self.at.checked_sub(1).and_then(|at| one.value(at));
        let turn = before.filter(|_| self.trend).map(|before| Turn::of(value, before));
        let color = self.color(one);
        let step = self.steps.get(step_at(Some(value), &self.steps));

        let mut said = vec![written.to_string()];
        said.extend(step.and_then(|step| step.label.clone()));
        said.extend(turn.map(|turn| word(cx, turn.word()).to_string()));
        let said = said.join(", ");
        let solid = self.fill == ScoreFill::Solid && color.is_some();
        let mark = turn.map(|turn| {
            let icon = match turn {
                Turn::Up => icons::ARROW_UP,
                Turn::Down => icons::ARROW_DOWN,
                Turn::Same => icons::MINUS,
            };
            let ink = match solid {
                true => t.color_at("on-fill", 0.85),
                false => t.color(turn.ink(self.lower_is_better)),
            };
            icon.size(px(12.0)).ink(ink)
        });
        row()
            .id(id)
            .role(Role::Label)
            .relative()
            .aria_label(said.clone())
            .child(probe(said))
            .justify_end()
            .gap(t.px(4.0))
            .code_role(t, TextRole::Xs)
            .children(color.filter(|_| self.fill == ScoreFill::Dot).map(|color| {
                div()
                    .flex_none()
                    .size(px(8.0))
                    .rounded(t.radius("mini"))
                    .bg(token_color(t, color))
            }))
            .child(written)
            // without a mark, the value still aligns with the others
            .when(self.trend, |el| {
                el.child(div().flex_none().size(px(12.0)).children(mark))
            })
            .into_any_element()
    }
}

impl RenderOnce for ScoreTable {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let locale = locale(cx).to_owned();
        let header = self.name_header.unwrap_or_else(|| word(cx, "score.name"));
        let grouped = self.rows.iter().any(|row| row.group.is_some());
        let name =
            Column::new("name", header, |row: &ScoreRow| Cell::text(row.label.clone()).strong()).share(px(144.0), 1.5);
        let mut columns = vec![name];
        for (at, column) in self.columns.into_iter().enumerate() {
            let decimals = column.decimals.or(self.decimals);
            let unit = column.unit.unwrap_or_else(|| self.unit.clone());
            let locale = locale.clone();
            let look = Rc::new(Look {
                at,
                steps: column.steps.unwrap_or_else(|| self.steps.clone()),
                write: column.format.or_else(|| self.format.clone()).unwrap_or_else(|| {
                    Rc::new(move |value| format!("{}{unit}", format_value_in(value, decimals, &locale)))
                }),
                fill: self.fill,
                trend: self.trend,
                lower_is_better: column.lower_is_better.unwrap_or(self.lower_is_better),
            });
            let (filled, t) = (look.clone(), t.clone());
            let column = Column::drawn(format!("score-{at}"), column.label, {
                move |row: &ScoreRow, window, cx| Cell::element(look.draw(row, &tokens(window, cx), cx))
            });
            columns.push(column.share(px(88.0), 1.0).end().fill(move |row| {
                let color = filled.color(row).filter(|_| filled.fill != ScoreFill::Dot)?;
                Some(CellFill {
                    color: token_color(&t, color),
                    solid: filled.fill == ScoreFill::Solid,
                })
            }));
        }
        let table = Table::new(self.id, self.label, self.rows, |row| row.key.clone(), columns)
            .bar(false)
            .no_hover()
            .fixed_columns()
            .stack_below(None)
            .min_width(None);
        let table = match grouped {
            true => table.group_by(|row| row.group.clone().unwrap_or_default()),
            false => table,
        };
        if self.framed { table } else { table.unframed() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_improvement_is_up_or_down_by_the_measure() {
        assert_eq!(Turn::of(98.9, 98.4), Turn::Up);
        assert_eq!(Turn::of(97.2, 98.9), Turn::Down);
        assert_eq!(Turn::of(97.2, 97.2), Turn::Same);
        assert_eq!(Turn::Up.ink(false), "good-ink");
        assert_eq!(Turn::Up.ink(true), "critical-ink");
        assert_eq!(Turn::Down.ink(true), "good-ink");
        assert_eq!(Turn::Same.ink(true), "muted-foreground");
    }

    #[test]
    fn a_value_that_is_missing_has_no_color() {
        let look = Look {
            at: 1,
            steps: Rc::new([
                ChartStep::new(None).color("critical"),
                ChartStep::new(Some(90.0)).color("good"),
            ]),
            write: Rc::new(|value| value.to_string()),
            fill: ScoreFill::Tint,
            trend: false,
            lower_is_better: false,
        };
        let color = |values: &[Option<f64>]| {
            let row = ScoreRow::new("Lima", values.iter().copied());
            look.color(&row).map(str::to_owned)
        };
        assert_eq!(color(&[None, Some(90.0)]).as_deref(), Some("good"));
        assert_eq!(color(&[None, Some(88.2)]).as_deref(), Some("critical"));
        assert_eq!(color(&[Some(91.0), None]), None);
        assert_eq!(color(&[Some(91.0), Some(f64::NAN)]), None);
        assert_eq!(
            color(&[Some(91.0)]),
            None,
            "the row has fewer values than the table has columns"
        );
    }
}
