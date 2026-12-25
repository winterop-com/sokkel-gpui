//! One indicator: its name, type and two expressions edited and checked as typed, and its value
//! worked out for a unit and a month, over the year and for the units under it.

use std::rc::Rc;

use gpui::{App, Context, Entity, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::periods::PeriodType;
use sokkel_gpui::{
    ApiLink, Cell, CodeEditorState, Column, Columns, Fielded, InputState, PageHeader, PageState, PeriodPicker, SaveBar,
    Section, SelectField, SelectOption, ShellPage, Stat, Table, TextField, TextareaState, Toast, col, tokens,
};
use sokkel_gpui_charts::data::{Cell as Value, Row};
use sokkel_gpui_charts::{ChartKind, ChartPanel, ChartSpec, PanelLegend};

use super::{Deletes, Held, delete_button, delete_question, edit, leave, today, unit_field, unit_name};
use crate::app::{Hand, Open, Workbench, area, code, line, refused, saved, told};
use crate::data::expression::Language;
use crate::data::metadata::{children_of, latest_period, level_name, org_unit, period_label, periods, root};
use crate::data::server::{INDICATOR_TYPES, Indicator, IndicatorType, IndicatorValue, indicator_value};
use crate::js::number_to_string;
use crate::ui::{Reading, Verdict, expression_field, figure, keyed, type_choice};

/// The chart's height, in its frame.
pub const CHART: f32 = 256.0;

pub struct IndicatorEditor {
    pub id: String,
    name: Entity<InputState>,
    description: Entity<TextareaState>,
    kind: IndicatorType,
    numerator: Entity<CodeEditorState>,
    denominator: Entity<CodeEditorState>,
    unit: String,
    period: String,
    busy: bool,
    asking: bool,
}

impl Held for IndicatorEditor {
    fn of(open: &mut Open) -> Option<&mut Self> {
        match open {
            Open::Indicator(page) => Some(page),
            _ => None,
        }
    }
}

impl Deletes for IndicatorEditor {
    fn ask(&mut self, asking: bool) {
        self.asking = asking;
    }
}

/// An indicator worked out: for the unit and the month chosen, for each month of the year, and for
/// each unit right under it.
pub struct Worked {
    pub now: IndicatorValue,
    year: Vec<Option<f64>>,
    below: Rc<Vec<Below>>,
}

#[derive(Clone)]
struct Below {
    id: SharedString,
    name: SharedString,
    value: IndicatorValue,
}

impl IndicatorEditor {
    pub fn new(indicator: &Indicator, window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        Self {
            id: indicator.id.clone(),
            name: line(&indicator.name, window, cx),
            description: area(&indicator.description, window, cx),
            kind: indicator.kind,
            numerator: code(&indicator.numerator, window, cx),
            denominator: code(&indicator.denominator, window, cx),
            unit: root().to_owned(),
            period: latest_period().to_owned(),
            busy: false,
            asking: false,
        }
    }

    /// The indicator as it stands on the page.
    fn draft(&self, saved: &Indicator, cx: &App) -> Indicator {
        Indicator {
            id: saved.id.clone(),
            code: saved.code.clone(),
            name: self.name.read(cx).value().to_string(),
            description: self.description.read(cx).value().to_string(),
            kind: self.kind,
            numerator: self.numerator.read(cx).text(cx).to_string(),
            denominator: self.denominator.read(cx).text(cx).to_string(),
        }
    }

    fn put_back(&mut self, saved: &Indicator, window: &mut Window, cx: &mut App) {
        self.kind = saved.kind;
        let name = saved.name.clone();
        self.name.update(cx, |input, cx| input.set_value(name, window, cx));
        let words = saved.description.clone();
        self.description
            .update(cx, |input, cx| input.set_value(words, window, cx));
        for (editor, text) in [
            (&self.numerator, &saved.numerator),
            (&self.denominator, &saved.denominator),
        ] {
            let text = text.clone();
            editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
        }
    }
}

/// How many of the fields differ.
fn changes(draft: &Indicator, saved: &Indicator) -> usize {
    [
        draft.name != saved.name,
        draft.description != saved.description,
        draft.kind != saved.kind,
        draft.numerator != saved.numerator,
        draft.denominator != saved.denominator,
    ]
    .into_iter()
    .filter(|differs| *differs)
    .count()
}

impl Workbench {
    /// An indicator worked out for a unit and a month; none while its expressions do not run.
    pub fn work_out(&self, one: &Indicator, unit: &str, period: &str) -> Option<Rc<Worked>> {
        let (numerator, denominator) = (self.read(&one.numerator), self.read(&one.denominator));
        if Verdict::of(&numerator.checked, &denominator.checked) == Verdict::Invalid {
            return None;
        }
        let (top, bottom) = (numerator.checked.tree.as_ref()?, denominator.checked.tree.as_ref()?);
        let kind = one.kind;
        let key = (
            one.numerator.clone(),
            one.denominator.clone(),
            kind.key(),
            unit.to_owned(),
            period.to_owned(),
        );
        let value = |unit: &str, period: &str| indicator_value(top, bottom, kind, unit, period);
        Some(self.worked.get(key, |_| {
            Worked {
                now: value(unit, period),
                year: periods().iter().map(|period| value(unit, period).value).collect(),
                below: Rc::new(
                    children_of(unit)
                        .into_iter()
                        .map(|child| Below {
                            id: child.id.clone().into(),
                            name: child.name.clone().into(),
                            value: value(&child.id, period),
                        })
                        .collect(),
                ),
            }
        }))
    }

    pub fn indicator_foot(&self, open: &IndicatorEditor, cx: &App) -> String {
        let Some(saved) = self.indicators.get(&open.id) else {
            return String::new();
        };
        match self.work_out(&open.draft(saved, cx), &open.unit, &open.period) {
            Some(worked) => format!(
                "{}, {}: {}",
                unit_name(&open.unit),
                period_label(&open.period),
                figure(worked.now.value, open.kind.unit())
            ),
            None => "The expressions do not run as written".to_owned(),
        }
    }

    fn save_indicator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Open::Indicator(open) = &mut self.open else {
            return;
        };
        let Some(draft) = self.indicators.get(&open.id).map(|saved| open.draft(saved, cx)) else {
            return;
        };
        open.busy = true;
        let answer = move |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if let Some(open) = IndicatorEditor::of(&mut app.open).filter(|open| open.id == draft.id) {
                open.busy = false;
            }
            match app.indicators.update(&draft.id, |row| row.clone_from(&draft)) {
                Ok(row) => saved(row.name, window, cx),
                Err(why) => refused("Not saved", why, window, cx),
            }
        };
        self.later(answer, window, cx);
    }

    fn discard_indicator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Open::Indicator(open) = &mut self.open
            && let Some(saved) = self.indicators.get(&open.id)
        {
            open.put_back(saved, window, cx);
        }
    }

    fn delete_indicator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Open::Indicator(open) = &self.open else {
            return;
        };
        let id = open.id.clone();
        let answer = move |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let name = app.indicators.get(&id).map(|one| one.name.clone()).unwrap_or_default();
            match app.indicators.remove(&id) {
                Ok(()) => {
                    // an expression may have named it
                    app.reader.clear();
                    told(Toast::new(format!("{name} deleted")), window, cx);
                    leave(app, "indicators");
                }
                Err(why) => refused("Not deleted", why, window, cx),
            }
        };
        self.later(answer, window, cx);
    }
}

fn definition(open: &IndicatorEditor, app: &Workbench, readings: [&Reading; 2], hand: &Hand) -> Section {
    let kinds = INDICATOR_TYPES.map(|kind| SelectOption::new(kind.key(), type_choice(kind)));
    let kind = SelectField::new("type", "Type", kinds)
        .value(SharedString::from(open.kind.key()))
        .on_change(edit(hand, |open: &mut IndicatorEditor, to: &SharedString| {
            open.kind = keyed(INDICATOR_TYPES, IndicatorType::key, to).unwrap_or(open.kind);
        }));
    let [numerator, denominator] = readings;
    let field = |label, editor, reading| expression_field(label, editor, Language::Expression, reading, app.version);
    Section::new("definition", "Definition")
        .description(
            "Typed in DHIS2's expression language. Type #{ and a name to put in a data element, a dot after it for \
             one of its category option combos.",
        )
        .child(
            col()
                .gap(px(16.0))
                .child(
                    Columns::fitting("named", 2, px(120.0))
                        .gap(px(12.0))
                        .child(TextField::new(&open.name, "Name").required(true))
                        .child(kind),
                )
                .child(TextField::area(&open.description, "Description").rows(2))
                .child(field("Numerator", &open.numerator, numerator))
                .child(field("Denominator", &open.denominator, denominator)),
        )
}

fn tried(open: &IndicatorEditor, name: &str, worked: Option<&Worked>, hand: &Hand) -> Section {
    let unit = open.kind.unit();
    let now = worked.map(|worked| worked.now);
    let period = PeriodPicker::new("period", "Period", PeriodType::Monthly)
        .value(SharedString::from(open.period.clone()))
        .today(today())
        .count(12)
        .on_change(edit(hand, |open: &mut IndicatorEditor, to: &Option<SharedString>| {
            if let Some(to) = to {
                open.period = to.to_string();
            }
        }));
    let chosen = Columns::fitting("chosen", 2, px(120.0))
        .gap(px(12.0))
        .child(unit_field(
            &open.unit,
            |open: &mut IndicatorEditor, to| open.unit = to.to_owned(),
            hand,
        ))
        .child(period);

    let note = match now {
        None => "Cannot run as written".to_owned(),
        Some(now) if now.value.is_none() => "Missing data or a zero denominator".to_owned(),
        Some(_) => format!("\u{d7} {}", number_to_string(open.kind.factor())),
    };
    let tile = |id: &'static str, label: &'static str, value: Option<f64>, unit: &str| {
        Stat::new(id, label, figure(value, unit)).tile()
    };
    let part = |of: fn(&IndicatorValue) -> Option<f64>| now.as_ref().and_then(of);
    let value = tile("value", open.kind.label(), part(|now| now.value), unit).note(note);
    let tiles = Columns::fitting("tiles", 3, px(120.0))
        .gap(px(12.0))
        .child(tile("numerator", "Numerator", part(|now| now.numerator), ""))
        .child(tile("denominator", "Denominator", part(|now| now.denominator), ""))
        .child(value);

    let values = worked.map(|worked| worked.year.as_slice()).unwrap_or_default();
    let months = periods().iter().zip(values);
    let rows: Vec<Row> = months
        .map(|(month, value)| {
            Row::of([
                ("month", Value::from(period_label(month))),
                ("value", Value::from(*value)),
            ])
        })
        .collect();
    let spec = ChartSpec::new(rows)
        .x("month")
        .y("value")
        .unit(unit)
        .field_name("value", name)
        .field_name("month", "Month");
    let year = ChartPanel::new("year", "Over the year", ChartKind::Line, spec)
        .subtitle(unit_name(&open.unit).to_owned())
        .height(px(CHART))
        .legend(PanelLegend::None)
        .empty(now.is_none());

    Section::new("try", "Try it")
        .description("The expressions as they stand, unsaved edits included, run on the server's data values.")
        .child(
            col()
                .gap(px(16.0))
                .child(chosen)
                .child(tiles)
                .child(year)
                .children(below(open, worked, hand)),
        )
}

/// The units right under the one chosen, each of which a press chooses.
fn below(open: &IndicatorEditor, worked: Option<&Worked>, hand: &Hand) -> Option<impl IntoElement + use<>> {
    let level = org_unit(&open.unit).map_or(4, |unit| unit.level);
    let rows = match worked {
        Some(worked) => worked.below.clone(),
        None => {
            let nothing = IndicatorValue {
                numerator: None,
                denominator: None,
                value: None,
            };
            let below = children_of(&open.unit).into_iter().map(|child| Below {
                id: child.id.clone().into(),
                name: child.name.clone().into(),
                value: nothing,
            });
            Rc::new(below.collect())
        }
    };
    if rows.is_empty() {
        return None;
    }
    let unit = open.kind.unit();
    let number = |id: &'static str, head: &'static str, unit: &'static str, of: fn(&IndicatorValue) -> Option<f64>| {
        Column::new(id, head, move |row: &Below| Cell::text(figure(of(&row.value), unit)))
            .width(px(112.0))
            .end()
            .sort(move |row: &Below| of(&row.value).unwrap_or(f64::NEG_INFINITY))
    };
    let columns = vec![
        Column::new("name", level_name(level + 1), |row: &Below| {
            Cell::text(row.name.clone())
        })
        .share(px(128.0), 1.0)
        .sort(|row: &Below| row.name.clone()),
        number("numerator", "Numerator", "", |value| value.numerator),
        number("denominator", "Denominator", "", |value| value.denominator),
        number("value", "Value", unit, |value| value.value).width(px(96.0)),
    ];
    Some(
        Table::new("below", "Units under it", rows, |row: &Below| row.id.clone(), columns)
            .named(|row: &Below| row.name.clone())
            .list()
            .chevron()
            .on_open(edit(hand, |open: &mut IndicatorEditor, row: &Below| {
                open.unit = row.id.to_string();
            })),
    )
}

pub fn draw(app: &Workbench, hand: &Hand, window: &mut Window, cx: &App) -> impl IntoElement + use<> {
    let Open::Indicator(open) = &app.open else {
        return gone();
    };
    let Some(saved) = app.indicators.get(&open.id) else {
        return gone();
    };
    let draft = open.draft(saved, cx);
    let (numerator, denominator) = (app.read(&draft.numerator), app.read(&draft.denominator));
    let worked = app.work_out(&draft, &open.unit, &open.period);
    let mut header = PageHeader::new("header", saved.name.clone())
        .code(saved.id.clone())
        .action(ApiLink::new("api", format!("/api/indicators/{}", saved.id)))
        .action(delete_button::<IndicatorEditor>(hand));
    if !saved.description.is_empty() {
        header = header.description(saved.description.clone());
    }
    let sections = Columns::fitting("sections", 2, px(288.0))
        .gap(tokens(window, cx).density("inspector-gap"))
        .align_start()
        .child(definition(open, app, [&numerator, &denominator], hand))
        .child(tried(open, &draft.name, worked.as_deref(), hand));
    let changed = changes(&draft, saved);
    let page = ShellPage::new().child(header).child(sections);
    if changed == 0 {
        return page;
    }
    page.child(
        SaveBar::new(changed)
            .busy(open.busy)
            .on_save(hand.press(Workbench::save_indicator))
            .on_discard(hand.press(Workbench::discard_indicator)),
    )
}

fn gone() -> ShellPage {
    ShellPage::new().child(PageState::empty(
        "gone",
        "No indicator has this uid. It may have been deleted.",
    ))
}

pub fn question(app: &Workbench, hand: &Hand) -> Option<impl IntoElement + use<>> {
    let Open::Indicator(open) = &app.open else {
        return None;
    };
    let saved = app.indicators.get(&open.id).filter(|_| open.asking)?;
    Some(delete_question::<IndicatorEditor>(
        &saved.name,
        "The indicator goes from the server. Nothing else reads it here.",
        Workbench::delete_indicator,
        hand,
    ))
}
