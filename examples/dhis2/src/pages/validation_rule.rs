//! One validation rule: its sides and operator edited and checked as typed, and run over the sites
//! under a unit for a span of months, its violations listed.

use std::rc::Rc;

use gpui::{App, Context, Entity, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Button, Cell, CodeEditorState, Column, ColumnAlign, Columns, ControlSize, Fielded, InputState, PageHeader,
    PageState, SaveBar, Section, SelectField, SelectOption, ShellPage, Stat, Table, TextField, TextareaState, Toast,
    col, icons, tokens,
};

use super::{Deletes, Held, delete_button, delete_question, edit, leave, unit_field, unit_name};
use crate::app::{Hand, Open, Workbench, area, code, line, refused, saved, told};
use crate::data::expression::Language;
use crate::data::metadata::{latest_period, path_of, period_label, periods, root, sites_under};
use crate::data::server::{
    Importance, MissingValueStrategy, OPERATORS, Operator, STRATEGIES, ValidationRule, run_rule,
};
use crate::ui::{Reading, Verdict, count, expression_field, figure, keyed, operator_choices, two_lines};

const IMPORTANCES: [(Importance, &str); 3] = [
    (Importance::High, "High"),
    (Importance::Medium, "Medium"),
    (Importance::Low, "Low"),
];

pub struct RuleEditor {
    pub id: String,
    name: Entity<InputState>,
    instruction: Entity<TextareaState>,
    importance: Importance,
    left: Entity<CodeEditorState>,
    operator: Operator,
    right: Entity<CodeEditorState>,
    strategies: [MissingValueStrategy; 2],
    unit: String,
    from: String,
    to: String,
    run: Option<Run>,
    busy: bool,
    asking: bool,
}

/// What a run came to, kept while the rule goes on being edited.
struct Run {
    violations: Rc<Vec<Found>>,
    tried: usize,
    skipped: usize,
    /// The unit and the months it was run for.
    over: String,
    /// The operator it compared with.
    operator: Operator,
}

/// A site and a month the rule does not hold for.
struct Found {
    key: SharedString,
    site: SharedString,
    /// The region and the district the site is in.
    within: String,
    period: String,
    left: Option<f64>,
    right: Option<f64>,
}

impl Held for RuleEditor {
    fn of(open: &mut Open) -> Option<&mut Self> {
        match open {
            Open::Rule(page) => Some(page),
            _ => None,
        }
    }
}

impl Deletes for RuleEditor {
    fn ask(&mut self, asking: bool) {
        self.asking = asking;
    }
}

impl RuleEditor {
    pub fn new(rule: &ValidationRule, window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        Self {
            id: rule.id.clone(),
            name: line(&rule.name, window, cx),
            instruction: area(&rule.instruction, window, cx),
            importance: rule.importance,
            left: code(&rule.left, window, cx),
            operator: rule.operator,
            right: code(&rule.right, window, cx),
            strategies: [rule.left_strategy, rule.right_strategy],
            unit: root().to_owned(),
            from: periods()[0].clone(),
            to: latest_period().to_owned(),
            run: None,
            busy: false,
            asking: false,
        }
    }

    /// The rule as it stands on the page.
    fn draft(&self, saved: &ValidationRule, cx: &App) -> ValidationRule {
        ValidationRule {
            id: saved.id.clone(),
            code: saved.code.clone(),
            name: self.name.read(cx).value().to_string(),
            instruction: self.instruction.read(cx).value().to_string(),
            importance: self.importance,
            left: self.left.read(cx).text(cx).to_string(),
            operator: self.operator,
            right: self.right.read(cx).text(cx).to_string(),
            left_strategy: self.strategies[0],
            right_strategy: self.strategies[1],
        }
    }

    fn put_back(&mut self, saved: &ValidationRule, window: &mut Window, cx: &mut App) {
        self.importance = saved.importance;
        self.operator = saved.operator;
        self.strategies = [saved.left_strategy, saved.right_strategy];
        let name = saved.name.clone();
        self.name.update(cx, |input, cx| input.set_value(name, window, cx));
        let words = saved.instruction.clone();
        self.instruction
            .update(cx, |input, cx| input.set_value(words, window, cx));
        for (editor, text) in [(&self.left, &saved.left), (&self.right, &saved.right)] {
            let text = text.clone();
            editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
        }
    }

    /// The months between the two chosen, whichever is the earlier.
    fn months(&self) -> &'static [String] {
        let at = |month: &str| periods().iter().position(|one| one == month).unwrap_or(0);
        let (from, to) = (at(&self.from), at(&self.to));
        &periods()[from.min(to)..=from.max(to)]
    }

    pub fn foot(&self) -> String {
        match &self.run {
            None => "Not run yet".to_owned(),
            Some(run) => format!(
                "{} of {} tried",
                count(run.violations.len(), "violation"),
                count(run.tried, "pair")
            ),
        }
    }
}

/// How many of the fields differ.
fn changes(draft: &ValidationRule, saved: &ValidationRule) -> usize {
    [
        draft.name != saved.name,
        draft.instruction != saved.instruction,
        draft.importance != saved.importance,
        draft.left != saved.left,
        draft.operator != saved.operator,
        draft.right != saved.right,
        draft.left_strategy != saved.left_strategy,
        draft.right_strategy != saved.right_strategy,
    ]
    .into_iter()
    .filter(|differs| *differs)
    .count()
}

/// Whether both sides can be run as they stand.
fn runs(left: &Reading, right: &Reading) -> bool {
    left.checked.tree.is_some()
        && right.checked.tree.is_some()
        && Verdict::of(&left.checked, &right.checked) != Verdict::Invalid
}

impl Workbench {
    fn drafted_rule(&self, cx: &App) -> Option<(&RuleEditor, ValidationRule)> {
        let Open::Rule(open) = &self.open else {
            return None;
        };
        let saved = self.validation_rules.get(&open.id)?;
        Some((open, open.draft(saved, cx)))
    }

    fn run_validation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((open, draft)) = self.drafted_rule(cx) else {
            return;
        };
        let (left, right) = (self.read(&draft.left), self.read(&draft.right));
        let trees = left.checked.tree.as_ref().zip(right.checked.tree.as_ref());
        let Some((left, right)) = trees.filter(|_| runs(&left, &right)) else {
            return;
        };
        let sites: Vec<&str> = sites_under(&open.unit).iter().map(|site| site.id.as_str()).collect();
        let months = open.months();
        let outcome = run_rule(&draft, left, right, &sites, months);
        let violations = outcome.violations.iter().map(|one| {
            let path = path_of(&one.unit);
            let above = path.get(1..path.len() - 1).unwrap_or_default();
            let within: Vec<&str> = above.iter().map(|step| step.name.as_str()).collect();
            Found {
                key: format!("{}.{}", one.unit, one.period).into(),
                site: unit_name(&one.unit).to_owned().into(),
                within: within.join(" / "),
                period: one.period.clone(),
                left: one.left,
                right: one.right,
            }
        });
        let run = Run {
            violations: Rc::new(violations.collect()),
            tried: outcome.tried,
            skipped: outcome.skipped,
            over: format!(
                "{}, {} to {}",
                unit_name(&open.unit),
                period_label(&months[0]),
                period_label(&months[months.len() - 1])
            ),
            operator: draft.operator,
        };
        let said = match run.violations.len() {
            0 => "The rule holds everywhere it was tried".to_owned(),
            found => format!("{} found", count(found, "violation")),
        };
        if let Some(open) = RuleEditor::of(&mut self.open) {
            open.run = Some(run);
        }
        told(Toast::new(said), window, cx);
    }

    fn save_validation_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, draft)) = self.drafted_rule(cx) else {
            return;
        };
        if let Some(open) = RuleEditor::of(&mut self.open) {
            open.busy = true;
        }
        let answer = move |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if let Some(open) = RuleEditor::of(&mut app.open).filter(|open| open.id == draft.id) {
                open.busy = false;
            }
            match app.validation_rules.update(&draft.id, |row| row.clone_from(&draft)) {
                Ok(row) => saved(row.name, window, cx),
                Err(why) => refused("Not saved", why, window, cx),
            }
        };
        self.later(answer, window, cx);
    }

    fn discard_validation_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Open::Rule(open) = &mut self.open
            && let Some(saved) = self.validation_rules.get(&open.id)
        {
            open.put_back(saved, window, cx);
        }
    }

    fn delete_validation_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Open::Rule(open) = &self.open else {
            return;
        };
        let id = open.id.clone();
        let answer = move |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let name = app
                .validation_rules
                .get(&id)
                .map(|one| one.name.clone())
                .unwrap_or_default();
            match app.validation_rules.remove(&id) {
                Ok(()) => {
                    told(Toast::new(format!("{name} deleted")), window, cx);
                    leave(app, "validation-rules");
                }
                Err(why) => refused("Not deleted", why, window, cx),
            }
        };
        self.later(answer, window, cx);
    }
}

/// What a side's missing values do.
fn strategy_field(side: usize, label: &'static str, open: &RuleEditor, hand: &Hand) -> SelectField {
    let options = STRATEGIES.map(|one| SelectOption::new(one.key(), one.label()));
    SelectField::new(("strategy", side), label, options)
        .value(SharedString::from(open.strategies[side].key()))
        .help(open.strategies[side].description())
        .on_change(edit(hand, move |open: &mut RuleEditor, to: &SharedString| {
            if let Some(to) = keyed(STRATEGIES, MissingValueStrategy::key, to) {
                open.strategies[side] = to;
            }
        }))
}

fn definition(open: &RuleEditor, app: &Workbench, [left, right]: [&Reading; 2], hand: &Hand) -> Section {
    let importances = IMPORTANCES.map(|(one, label)| SelectOption::new(one.key(), label));
    let importance = SelectField::new("importance", "Importance", importances)
        .value(SharedString::from(open.importance.key()))
        .on_change(edit(hand, |open: &mut RuleEditor, to: &SharedString| {
            if let Some((to, _)) = IMPORTANCES.into_iter().find(|(one, _)| to == one.key()) {
                open.importance = to;
            }
        }));
    let operators = operator_choices().map(|(key, label)| SelectOption::new(key, label));
    let operator = SelectField::new("operator", "Operator", operators)
        .value(SharedString::from(open.operator.key()))
        .on_change(edit(hand, |open: &mut RuleEditor, to: &SharedString| {
            open.operator = keyed(OPERATORS, Operator::key, to).unwrap_or(open.operator);
        }));
    let field = |label, editor, reading| expression_field(label, editor, Language::Expression, reading, app.version);
    Section::new("definition", "Definition")
        .description(
            "Each side is an expression over the data; the rule holds where the left side stands to the right as the \
             operator says.",
        )
        .child(
            col()
                .gap(px(16.0))
                .child(
                    Columns::fitting("named", 2, px(120.0))
                        .gap(px(12.0))
                        .child(TextField::new(&open.name, "Name").required(true))
                        .child(importance),
                )
                .child(TextField::area(&open.instruction, "Instruction").rows(2))
                .child(field("Left side", &open.left, left))
                .child(strategy_field(0, "When the left side has missing values", open, hand))
                .child(operator)
                .child(field("Right side", &open.right, right))
                .child(strategy_field(1, "When the right side has missing values", open, hand)),
        )
}

/// One end of the span of months a rule is run for.
fn month_field(
    id: &'static str,
    label: &'static str,
    chosen: &str,
    put: fn(&mut RuleEditor) -> &mut String,
    hand: &Hand,
) -> SelectField {
    let months = periods()
        .iter()
        .map(|one| SelectOption::new(one.clone(), period_label(one)));
    SelectField::new(id, label, months)
        .value(SharedString::from(chosen.to_owned()))
        .on_change(edit(hand, move |open: &mut RuleEditor, to: &SharedString| {
            *put(open) = to.to_string();
        }))
}

fn run_section(open: &RuleEditor, runnable: bool, window: &Window, cx: &App, hand: &Hand) -> Section {
    let run = Button::new("run", "Run")
        .icon(icons::PLAY)
        .size(ControlSize::Sm)
        .disabled(!runnable)
        .on_click(hand.press(Workbench::run_validation));
    let months = Columns::fitting("months", 2, px(120.0))
        .gap(px(12.0))
        .child(month_field("from", "From", &open.from, |open| &mut open.from, hand))
        .child(month_field("to", "To", &open.to, |open| &mut open.to, hand));
    let body = col()
        .gap(px(16.0))
        .child(unit_field(
            &open.unit,
            |open: &mut RuleEditor, to| open.unit = to.to_owned(),
            hand,
        ))
        .child(months);
    let body = match &open.run {
        Some(run) => body.child(tiles(run)).child(violations(run, window, cx)),
        None => body,
    };
    Section::new("run-section", "Run")
        .description("The rule as it stands, unsaved edits included, tried for each site under the unit in each month.")
        .action(run)
        .child(body)
}

fn tiles(run: &Run) -> Columns {
    let found = Stat::new("violations", "Violations", run.violations.len().to_string())
        .tile()
        .note(run.over.clone());
    Columns::fitting("tiles", 3, px(120.0))
        .gap(px(12.0))
        .child(found)
        .child(
            Stat::new("tried", "Tried", run.tried.to_string())
                .tile()
                .note("site and month pairs"),
        )
        .child(
            Stat::new("skipped", "Skipped", run.skipped.to_string())
                .tile()
                .note("for missing values"),
        )
}

fn violations(run: &Run, window: &Window, cx: &App) -> Table<Found> {
    let t = tokens(window, cx);
    let sign = run.operator.sign();
    let side = |id: &'static str, head: &'static str, of: fn(&Found) -> Option<f64>| {
        Column::new(id, head, move |one: &Found| Cell::text(figure(of(one), "")))
            .content()
            .end()
            .sort(move |one: &Found| of(one).unwrap_or(f64::NEG_INFINITY))
    };
    let columns = vec![
        Column::new("site", "Site", move |one: &Found| {
            two_lines(&one.site, &one.within, false, &t)
        })
        .share(px(160.0), 1.0)
        .sort(|one: &Found| one.site.clone())
        .free_title(),
        Column::new("month", "Month", |one: &Found| Cell::text(period_label(&one.period)))
            .content()
            .sort(|one: &Found| one.period.clone()),
        side("left", "Left side", |one| one.left),
        Column::new("operator", "Must be", move |_: &Found| Cell::code(sign))
            .content()
            .align(ColumnAlign::Center),
        side("right", "Right side", |one| one.right),
    ];
    let rows = run.violations.clone();
    Table::new(
        "violations-found",
        "Violations",
        rows,
        |one: &Found| one.key.clone(),
        columns,
    )
    .named(|one: &Found| one.site.clone())
    .list()
    .auto_rows()
    .empty("The rule holds for every site and month it was tried on.")
}

pub fn draw(app: &Workbench, hand: &Hand, window: &mut Window, cx: &App) -> impl IntoElement + use<> {
    let Some((open, draft)) = app.drafted_rule(cx) else {
        return ShellPage::new().child(PageState::empty(
            "gone",
            "No validation rule has this uid. It may have been deleted.",
        ));
    };
    let saved = app.validation_rules.get(&open.id).unwrap_or(&draft);
    let (left, right) = (app.read(&draft.left), app.read(&draft.right));
    let mut header = PageHeader::new("header", saved.name.clone())
        .code(saved.id.clone())
        .action(ApiLink::new("api", format!("/api/validationRules/{}", saved.id)))
        .action(delete_button::<RuleEditor>(hand));
    if !saved.instruction.is_empty() {
        header = header.description(saved.instruction.clone());
    }
    let sections = Columns::fitting("sections", 2, px(288.0))
        .gap(tokens(window, cx).density("inspector-gap"))
        .align_start()
        .child(definition(open, app, [&left, &right], hand))
        .child(run_section(open, runs(&left, &right), window, cx, hand));
    let changed = changes(&draft, saved);
    let page = ShellPage::new().child(header).child(sections);
    if changed == 0 {
        return page;
    }
    page.child(
        SaveBar::new(changed)
            .busy(open.busy)
            .on_save(hand.press(Workbench::save_validation_rule))
            .on_discard(hand.press(Workbench::discard_validation_rule)),
    )
}

pub fn question(app: &Workbench, hand: &Hand) -> Option<impl IntoElement + use<>> {
    let Open::Rule(open) = &app.open else {
        return None;
    };
    let saved = app.validation_rules.get(&open.id).filter(|_| open.asking)?;
    Some(delete_question::<RuleEditor>(
        &saved.name,
        "The rule goes from the server, and with it the violations it finds.",
        Workbench::delete_validation_rule,
        hand,
    ))
}
