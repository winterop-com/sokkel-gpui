//! The program's rules in the order they run, dragged into another order to number their
//! priorities again, the chosen one's condition and actions edited, and the program's form beside
//! them, reacting to every rule as it is filled.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, Context, Entity, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, CodeEditorEvent, CodeEditorState, Column, Columns, ComputedField, ControlSize, DateField, Day,
    Fielded, InputEvent, InputState, Issue, Moved, NumberField, PageHeader, PageState, RepeatedGroup, SaveBar, Section,
    SectionTone, SelectField, SelectOption, ShellPage, SplitPane, StackLabel, SubNav, Table, TextExt, TextField,
    TextRole, Toast, Tree, TreeMove, TreeNode, Typed, YesNoField, col, icons, now, row, tokens,
};
use tidevann_shared::Demo as _;

use super::{Deletes, Held, delete_button, delete_question, edit};
use crate::app::{Hand, Open, Place, Workbench, line, refused, saved, told};
use crate::data::evaluate::Value;
use crate::data::expression::Language;
use crate::data::metadata::uid;
use crate::data::program::{
    ACTION_TYPES, ActionType, Effect, FieldType, FormValues, ProgramField, ProgramRule, RuleAction, RuleRun,
    field_named, fields, new_action, ordered, program, run_rules,
};
use crate::data::versions::Version;
use crate::js::{base36, number_to_string, trim};
use crate::ui::{Reading, Words, count, expression_field, keyed, read_rule};

/// The inspection's date the form starts with.
const EVENT_DATE: &str = "2026-11-02";

pub struct ProgramPage {
    /// The rule being edited, with its edits; none while the rule shown stands as it was saved.
    draft: Option<ProgramRule>,
    /// What the texts of the rule shown are typed in.
    typed: Option<Inputs>,
    /// How many actions were added here, which keeps their keys apart.
    added: usize,
    /// The form's answers by rule variable.
    values: FormValues,
    event_date: String,
    texts: Vec<(&'static str, Entity<InputState>)>,
    ran: RefCell<Option<Ran>>,
    busy: bool,
    asking: bool,
}

/// The texts of one rule.
struct Inputs {
    id: String,
    name: Entity<InputState>,
    description: Entity<InputState>,
    condition: Entity<CodeEditorState>,
    actions: Vec<ActionInputs>,
}

#[derive(Clone)]
struct ActionInputs {
    key: String,
    content: Entity<InputState>,
    data: Entity<CodeEditorState>,
}

/// The rules' last run on the form, with all it was run with.
struct Ran {
    rules: Vec<ProgramRule>,
    values: FormValues,
    event_date: String,
    version: Version,
    run: Rc<RuleRun>,
}

impl Held for ProgramPage {
    fn of(open: &mut Open) -> Option<&mut Self> {
        match open {
            Open::Program(page) => Some(page),
            _ => None,
        }
    }
}

impl Deletes for ProgramPage {
    fn ask(&mut self, asking: bool) {
        self.asking = asking;
    }
}

/// The answers the form starts with.
fn start() -> FormValues {
    let answers = [
        ("water source", Value::Text("river".into())),
        ("treated", Value::Bool(false)),
        ("samples taken", Value::Number(3.0)),
        ("samples failed", Value::Number(1.0)),
    ];
    FormValues(answers.map(|(name, value)| (name.to_owned(), value)).into())
}

impl ProgramPage {
    pub fn new(window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        let texts = fields().iter().filter(|field| field.kind == FieldType::Text);
        let texts = texts.map(|field| {
            let input = line("", window, cx);
            cx.subscribe(&input, |app, input, event: &InputEvent, cx| {
                if let (InputEvent::Change, Open::Program(page)) = (event, &mut app.open) {
                    page.answer(&input, cx);
                }
            })
            .detach();
            (field.variable, input)
        });
        Self {
            draft: None,
            typed: None,
            added: 0,
            values: start(),
            event_date: EVENT_DATE.to_owned(),
            texts: texts.collect(),
            ran: RefCell::default(),
            busy: false,
            asking: false,
        }
    }

    fn answer(&mut self, input: &Entity<InputState>, cx: &App) {
        if let Some((variable, _)) = self.texts.iter().find(|(_, one)| one == input) {
            let text = input.read(cx).value();
            let value = if text.is_empty() {
                Value::Null
            } else {
                Value::Text(text.to_string())
            };
            self.values.set(variable, value);
        }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut App) {
        self.values = FormValues::default();
        for (_, input) in &self.texts {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    /// What the rules do on the form as it is filled, worked out again only as one of them changes.
    fn run(&self, rules: Vec<ProgramRule>, version: Version) -> Rc<RuleRun> {
        let same = |ran: &&Ran| {
            ran.version == version
                && ran.event_date == self.event_date
                && ran.values == self.values
                && ran.rules == rules
        };
        if let Some(ran) = self.ran.borrow().as_ref().filter(same) {
            return ran.run.clone();
        }
        let run = Rc::new(run_rules(&rules, &self.values, &self.event_date, version));
        *self.ran.borrow_mut() = Some(Ran {
            rules,
            values: self.values.clone(),
            event_date: self.event_date.clone(),
            version,
            run: run.clone(),
        });
        run
    }
}

/// A line of the rule shown, whose words `put` writes into its draft.
fn rule_line(
    rule: &str,
    text: &str,
    put: impl Fn(&mut ProgramRule, String) + 'static,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Entity<InputState> {
    let (rule, text) = (rule.to_owned(), SharedString::from(text.to_owned()));
    let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
    cx.subscribe(&input, move |app, input, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = input.read(cx).value().to_string();
            app.write_rule(&rule, |rule| put(rule, text));
            cx.notify();
        }
    })
    .detach();
    input
}

/// An expression of the rule shown, which `put` writes into its draft.
fn rule_code(
    rule: &str,
    text: &str,
    put: impl Fn(&mut ProgramRule, String) + 'static,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Entity<CodeEditorState> {
    let (rule, text) = (rule.to_owned(), text.to_owned());
    let editor = cx.new(|cx| CodeEditorState::new(text, window, cx));
    cx.subscribe(&editor, move |app, editor, event: &CodeEditorEvent, cx| {
        if matches!(event, CodeEditorEvent::Change) {
            let text = editor.read(cx).text(cx).to_string();
            app.write_rule(&rule, |rule| put(rule, text));
            cx.notify();
        }
    })
    .detach();
    editor
}

/// Writes into an action by its key.
fn put_action(key: &str, put: fn(&mut RuleAction, String)) -> impl Fn(&mut ProgramRule, String) + 'static {
    let key = key.to_owned();
    move |rule, text| {
        if let Some(action) = rule.actions.iter_mut().find(|one| one.key == key) {
            put(action, text);
        }
    }
}

impl ActionInputs {
    fn new(rule: &str, action: &RuleAction, window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        let content = put_action(&action.key, |action, text| action.content = text);
        let data = put_action(&action.key, |action, text| action.data = text);
        Self {
            key: action.key.clone(),
            content: rule_line(rule, &action.content, content, window, cx),
            data: rule_code(rule, &action.data, data, window, cx),
        }
    }
}

impl Inputs {
    fn new(rule: &ProgramRule, window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        let id = &rule.id;
        let actions = rule.actions.iter();
        Self {
            id: id.clone(),
            name: rule_line(id, &rule.name, |rule, text| rule.name = text, window, cx),
            description: rule_line(id, &rule.description, |rule, text| rule.description = text, window, cx),
            condition: rule_code(id, &rule.condition, |rule, text| rule.condition = text, window, cx),
            actions: actions.map(|one| ActionInputs::new(id, one, window, cx)).collect(),
        }
    }
}

/// How many of a rule's fields differ.
fn changes(draft: &ProgramRule, saved: &ProgramRule) -> usize {
    [
        draft.name != saved.name,
        draft.description != saved.description,
        draft.priority != saved.priority,
        draft.condition != saved.condition,
        draft.actions != saved.actions,
    ]
    .into_iter()
    .filter(|differs| *differs)
    .count()
}

impl Workbench {
    /// The rule the address names, or the first that runs.
    fn program_rule(&self) -> Option<ProgramRule> {
        let Place::ProgramRules(named) = self.place() else {
            return None;
        };
        let rules = self.program_rules.rows();
        let named = named.and_then(|id| rules.iter().find(|one| one.id == id).cloned());
        named.or_else(|| ordered(rules).into_iter().next())
    }

    /// Has the texts of the rule shown to type in.
    pub fn show_program_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.program_rule();
        let Open::Program(page) = &mut self.open else {
            return;
        };
        let Some(saved) = saved else {
            page.typed = None;
            return;
        };
        if page.typed.as_ref().is_some_and(|typed| typed.id == saved.id) {
            return;
        }
        let editing = page.draft.as_ref().filter(|draft| draft.id == saved.id);
        page.typed = Some(Inputs::new(editing.unwrap_or(&saved), window, cx));
    }

    /// Changes the rule shown, which is not saved by it.
    fn write_rule(&mut self, id: &str, change: impl FnOnce(&mut ProgramRule)) {
        let saved = self.program_rule().filter(|saved| saved.id == id);
        if let (Some(saved), Open::Program(page)) = (saved, &mut self.open) {
            let mut draft = page.draft.take().filter(|draft| draft.id == id).unwrap_or(saved);
            change(&mut draft);
            page.draft = Some(draft);
        }
    }

    /// The rules as the form follows them: the one shown with its edits.
    fn followed(&self, page: &ProgramPage) -> Vec<ProgramRule> {
        let shown = self.program_rule().map(|rule| rule.id);
        let edited = page.draft.as_ref().filter(|draft| Some(&draft.id) == shown.as_ref());
        let rules = self.program_rules.rows().iter();
        rules
            .map(|one| edited.filter(|draft| draft.id == one.id).unwrap_or(one).clone())
            .collect()
    }

    pub fn program_foot(&self, page: &ProgramPage) -> Option<String> {
        page.typed.as_ref()?;
        let run = page.run(self.followed(page), self.version);
        let mut acting: Vec<&str> = run.effects.iter().map(|effect| effect.rule.as_str()).collect();
        acting.sort_unstable();
        acting.dedup();
        let broken = match run.broken.len() {
            0 => String::new(),
            broken => format!(", {} that cannot run", count(broken, "rule")),
        };
        Some(format!("{} acting on the form{broken}", count(acting.len(), "rule")))
    }

    /// Moves a rule to another place in the order they run, numbering every priority from 1 in it.
    fn move_rule(&mut self, moved: &TreeMove, cx: &mut Context<Self>) {
        let mut rules = ordered(self.program_rules.rows());
        let Some(from) = rules.iter().position(|one| one.id == moved.id) else {
            return;
        };
        let rule = rules.remove(from);
        rules.insert(moved.to.index.min(rules.len()), rule);
        for (at, rule) in rules.iter().enumerate() {
            let priority = (at + 1) as f64;
            if let Open::Program(page) = &mut self.open
                && let Some(draft) = page.draft.as_mut().filter(|draft| draft.id == rule.id)
            {
                draft.priority = priority;
            }
            if rule.priority != priority {
                let answer = self.program_rules.update(&rule.id, |one| one.priority = priority);
                self.frame.follow(answer, cx);
            }
        }
    }

    fn make_program_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = |app: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            let rules = ordered(app.program_rules.rows());
            let number = rules.len() + 1;
            let at = base36(now(cx));
            let id = uid(&format!("prr:new:{number}:{at}"));
            let row = ProgramRule {
                id: id.clone(),
                name: format!("New rule {number}"),
                description: String::new(),
                priority: rules.last().map_or(0.0, |last| last.priority) + 1.0,
                condition: "d2:hasValue(#{water source})".to_owned(),
                actions: vec![new_action(
                    ActionType::ShowWarning,
                    uid(&format!("act:new:{number}:{at}")),
                )],
            };
            if app.program_rules.insert([row]).is_ok() {
                app.go(&format!("program-rules/{id}"));
            }
        };
        self.make(made, window, cx);
    }

    fn add_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.program_rule().map(|rule| rule.id) else {
            return;
        };
        let Open::Program(page) = &mut self.open else {
            return;
        };
        page.added += 1;
        let key = uid(&format!("act:{id}:{}:{}", page.added, base36(now(cx))));
        let action = new_action(ActionType::ShowWarning, key);
        if let Some(typed) = &mut page.typed {
            typed.actions.push(ActionInputs::new(&id, &action, window, cx));
        }
        self.write_rule(&id, |rule| rule.actions.push(action));
    }

    /// Changes the rule shown, whichever it is.
    fn write_shown(&mut self, change: impl FnOnce(&mut ProgramRule)) {
        if let Some(rule) = self.program_rule() {
            self.write_rule(&rule.id, change);
        }
    }

    fn save_program_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Open::Program(page) = &mut self.open else {
            return;
        };
        let Some(draft) = page.draft.clone() else {
            return;
        };
        page.busy = true;
        let answer = move |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let answer = app.program_rules.update(&draft.id, |row| row.clone_from(&draft));
            if let Open::Program(page) = &mut app.open {
                page.busy = false;
                // what was typed since goes on being edited
                if answer.is_ok() && page.draft.as_ref() == Some(&draft) {
                    page.draft = None;
                }
            }
            match answer {
                Ok(row) => saved(row.name, window, cx),
                Err(why) => refused("Not saved", why, window, cx),
            }
        };
        self.later(answer, window, cx);
    }

    fn discard_program_rule(&mut self, _: &mut Window, _: &mut Context<Self>) {
        if let Open::Program(page) = &mut self.open {
            // the texts are made again from the rule as it was saved
            (page.draft, page.typed) = (None, None);
        }
    }

    fn delete_program_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rule) = self.program_rule() else {
            return;
        };
        let answer =
            move |app: &mut Self, window: &mut Window, cx: &mut Context<Self>| match app.program_rules.remove(&rule.id)
            {
                Ok(()) => {
                    told(Toast::new(format!("{} deleted", rule.name)), window, cx);
                    app.go("program-rules");
                }
                Err(why) => refused("Not deleted", why, window, cx),
            };
        self.later(answer, window, cx);
    }
}

fn navigation(app: &Workbench, shown: Option<&str>, hand: &Hand) -> SubNav {
    let rules = ordered(app.program_rules.rows()).into_iter();
    let nodes = rules.map(|one| TreeNode::new(one.id, one.name).meta(number_to_string(one.priority)));
    let tree = Tree::new("rules", "Program rules", Rc::new(nodes.collect::<Vec<_>>()))
        .selected(shown.map(str::to_owned))
        .on_select(hand.hear(|app, ids: &[SharedString], _, _| {
            if let Some(id) = ids.first() {
                app.go(&format!("program-rules/{id}"));
            }
        }))
        .on_move(hand.hear(|app, moved: &TreeMove, _, cx| app.move_rule(moved, cx)));
    SubNav::new("program-rules")
        .label("Program rules")
        .title(program().name)
        .action(
            Button::new("new", "New")
                .icon(icons::PLUS)
                .ghost()
                .size(ControlSize::Sm)
                .on_click(hand.press(Workbench::make_program_rule)),
        )
        .default_size(px(264.0))
        .child(tree)
}

/// Changes one action of the rule shown.
fn act_on(
    key: &str,
    put: fn(&mut RuleAction, &str),
    hand: &Hand,
) -> impl Fn(&SharedString, &mut Window, &mut App) + 'static {
    let key = key.to_owned();
    hand.hear(move |app, to: &SharedString, _, _| {
        app.write_shown(|rule| {
            if let Some(action) = rule.actions.iter_mut().find(|one| one.key == key) {
                put(action, to);
            }
        });
    })
}

fn action_fields(action: &RuleAction, typed: &ActionInputs, app: &Workbench, hand: &Hand) -> impl IntoElement + use<> {
    let shape = action.kind.shape();
    let kinds = ACTION_TYPES.map(|one| SelectOption::new(one.key(), one.shape().label));
    let kind = SelectField::new("type", "Action", kinds)
        .value(SharedString::from(action.kind.key()))
        .on_change(act_on(
            &action.key,
            |action, to| action.kind = keyed(ACTION_TYPES, ActionType::key, to).unwrap_or(action.kind),
            hand,
        ));
    let field = shape.field.then(|| {
        let options = fields().iter().map(|one| SelectOption::new(one.variable, one.label));
        SelectField::new("field", "Field", options)
            .value(SharedString::from(action.field.clone()))
            .on_change(act_on(&action.key, |action, to| to.clone_into(&mut action.field), hand))
    });
    let assigns = action.kind == ActionType::Assign;
    let data = shape.data.then(|| {
        let label = if assigns { "Value" } else { "Written after the message" };
        let blank = trim(&action.data).is_empty() && !assigns;
        let reading = if blank {
            Rc::new(Reading::nothing())
        } else {
            read_rule(&app.reader, &action.data, app.version)
        };
        expression_field(label, &typed.data, Language::Rule, &reading, app.version)
    });
    col()
        .gap(px(12.0))
        .child(
            Columns::fitting("kind", 2, px(120.0))
                .gap(px(12.0))
                .child(kind)
                .children(field),
        )
        .children(shape.content.then(|| TextField::new(&typed.content, "Message")))
        .children(data)
}

fn actions(rule: &ProgramRule, typed: &Inputs, app: &Workbench, hand: &Hand) -> RepeatedGroup {
    let group = RepeatedGroup::new("actions", "Actions")
        .description("What happens on the form while the condition holds.")
        .min(1)
        .drags()
        .on_add(hand.press(Workbench::add_action))
        .on_remove(hand.hear(|app, at: &usize, _, _| {
            app.write_shown(|rule| {
                if *at < rule.actions.len() {
                    rule.actions.remove(*at);
                }
            });
        }))
        .on_move(hand.hear(|app, moved: &Moved, _, _| {
            app.write_shown(|rule| {
                if moved.from < rule.actions.len() && moved.to < rule.actions.len() {
                    let action = rule.actions.remove(moved.from);
                    rule.actions.insert(moved.to, action);
                }
            });
        }));
    rule.actions.iter().fold(group, |group, action| {
        match typed.actions.iter().find(|one| one.key == action.key) {
            Some(inputs) => group.row(
                SharedString::from(action.key.clone()),
                action_fields(action, inputs, app, hand),
            ),
            None => group,
        }
    })
}

fn editor(
    app: &Workbench,
    page: &ProgramPage,
    typed: &Inputs,
    saved: &ProgramRule,
    hand: &Hand,
) -> impl IntoElement + use<> {
    let draft = page
        .draft
        .as_ref()
        .filter(|draft| draft.id == saved.id)
        .unwrap_or(saved);
    let mut header = PageHeader::new("header", saved.name.clone())
        .code(saved.id.clone())
        .action(delete_button::<ProgramPage>(hand));
    if !saved.description.is_empty() {
        header = header.description(saved.description.clone());
    }
    let priority = NumberField::new("priority", "Priority")
        .integer()
        .value(draft.priority)
        .help("Rules run from the lowest priority up; a later rule reads what an earlier one assigned.")
        .on_change(hand.hear(|app, to: &Option<f64>, _, _| {
            app.write_shown(|rule| rule.priority = to.unwrap_or(0.0));
        }));
    let named = Section::new("rule", "Rule").child(
        col()
            .gap(px(16.0))
            .child(
                Columns::fitting("named", 2, px(120.0))
                    .gap(px(12.0))
                    .child(TextField::new(&typed.name, "Name").required(true))
                    .child(priority),
            )
            .child(TextField::new(&typed.description, "Description")),
    );
    let condition = read_rule(&app.reader, &draft.condition, app.version);
    let does = Section::new("does", "Condition and actions")
        .description(
            "The condition is written in the program rule language: #{} names the form's fields by their rule \
             variables, V{} the program's variables and d2: its functions.",
        )
        .child(
            col()
                .gap(px(16.0))
                .child(expression_field(
                    "Condition",
                    &typed.condition,
                    Language::Rule,
                    &condition,
                    app.version,
                ))
                .child(actions(draft, typed, app, hand)),
        );
    let changed = changes(draft, saved);
    let bar = SaveBar::new(changed)
        .in_panel()
        .busy(page.busy)
        .on_save(hand.press(Workbench::save_program_rule))
        .on_discard(hand.press(Workbench::discard_program_rule));
    col()
        .size_full()
        .child(
            div()
                .id(SharedString::from(format!("rule-{}", saved.id)))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(ShellPage::new().child(header).child(named).child(does)),
        )
        .children((changed > 0).then_some(bar))
}

/// What the rules say about a field.
fn issues(run: &RuleRun, variable: &str) -> Vec<Issue> {
    let about = run
        .effects
        .iter()
        .filter(|effect| effect.field.as_deref() == Some(variable));
    about
        .filter_map(|effect| match effect.kind {
            ActionType::ShowError => Some(Issue::critical(effect.text.clone())),
            ActionType::ShowWarning => Some(Issue::warning(effect.text.clone())),
            _ => None,
        })
        .collect()
}

/// Takes an answer of the form.
fn answers<V: ToOwned + 'static>(
    variable: &'static str,
    read: fn(&V) -> Value,
    hand: &Hand,
) -> impl Fn(&V, &mut Window, &mut App) + 'static
where
    V::Owned: std::borrow::Borrow<V> + 'static,
{
    edit(hand, move |page: &mut ProgramPage, to: &V| {
        page.values.set(variable, read(to))
    })
}

fn answer_field(field: &'static ProgramField, page: &ProgramPage, run: &RuleRun, hand: &Hand) -> gpui::AnyElement {
    let (id, label) = (field.variable, field.label);
    let value = page.values.get(field.variable);
    let issues = issues(run, field.variable);
    if field.assigned {
        let assigned = run.assigned.get(field.variable);
        let shown = (!matches!(assigned, Value::Null)).then(|| SharedString::from(assigned.text()));
        return ComputedField::new(id, label, "Assigned by a program rule from the other answers.")
            .value(shown)
            .numeric()
            .into_any_element();
    }
    match field.kind {
        FieldType::Option => {
            let options = field.options.iter().flatten();
            let chosen = match value {
                Value::Text(text) => Some(SharedString::from(text.clone())),
                _ => None,
            };
            SelectField::new(id, label, options.map(|one| SelectOption::new(one.value, one.label)))
                .value(chosen)
                .placeholder("Choose")
                .issues(issues)
                .on_change(answers(id, |to: &SharedString| Value::Text(to.to_string()), hand))
                .into_any_element()
        }
        FieldType::Boolean => YesNoField::new(id, label)
            .value(match value {
                Value::Bool(on) => Some(*on),
                _ => None,
            })
            .issues(issues)
            .on_change(answers(
                id,
                |to: &Option<bool>| to.map_or(Value::Null, Value::Bool),
                hand,
            ))
            .into_any_element(),
        FieldType::Number => NumberField::new(id, label)
            .integer()
            .value(match value {
                Value::Number(number) => Some(*number),
                _ => None,
            })
            .issues(issues)
            .on_change(answers(id, |to: &Option<f64>| Value::from(*to), hand))
            .into_any_element(),
        FieldType::Date => DateField::new(id, label)
            .value(match value {
                Value::Text(day) => Day::parse(day),
                _ => None,
            })
            .issues(issues)
            .on_change(answers(
                id,
                |to: &Option<Day>| to.map_or(Value::Null, |day| Value::Text(day.to_string())),
                hand,
            ))
            .into_any_element(),
        FieldType::Text => {
            let input = page.texts.iter().find(|(variable, _)| *variable == id);
            div()
                .children(input.map(|(_, input)| TextField::new(input, label).issues(issues)))
                .into_any_element()
        }
    }
}

/// What a rule did, or why it cannot run, as its row shows it.
#[derive(Clone)]
struct Did {
    key: SharedString,
    rule: SharedString,
    what: What,
}

#[derive(Clone)]
enum What {
    Effect(Effect),
    Broken(SharedString),
}

fn did(id: &'static str, label: &'static str, rows: Vec<Did>, window: &Window, cx: &App) -> Table<Did> {
    let t = tokens(window, cx);
    let columns = vec![
        Column::new("rule", "Rule", |one: &Did| Cell::text(one.rule.clone())).share(px(128.0), 1.0),
        Column::new("what", label, move |one: &Did| match &one.what {
            What::Broken(why) => Cell::text(why.clone()),
            What::Effect(effect) => {
                let words = Words::default().medium(effect.kind.shape().label);
                let on = effect.field.as_deref().and_then(field_named);
                let words = match on {
                    Some(field) => words.text(format!(" on {}", field.label), "muted-foreground"),
                    None => words,
                };
                let text = (effect.kind != ActionType::HideField).then(|| {
                    div()
                        .text_role(&t, TextRole::Xs)
                        .text_color(t.color("muted-foreground"))
                        .child(effect.text.clone())
                });
                Cell::element(col().min_w_0().child(words).children(text))
            }
        })
        .share(px(160.0), 1.4)
        .stack_label(StackLabel::Unnamed),
    ];
    Table::new(id, label, rows, |one: &Did| one.key.clone(), columns)
        .named(|one: &Did| one.rule.clone())
        .list()
        .unframed()
        .bar(false)
        .no_heads()
        .auto_rows()
}

fn form(app: &Workbench, page: &ProgramPage, window: &Window, cx: &App, hand: &Hand) -> impl IntoElement + use<> {
    let rules = app.followed(page);
    let name = |id: &str| {
        let rule = rules.iter().find(|one| one.id == id);
        SharedString::from(rule.map_or(id, |one| &one.name).to_owned())
    };
    let run = page.run(rules.clone(), app.version);
    let row_of = |at: usize, rule: &str, what: What| Did {
        key: format!("{rule}-{at}").into(),
        rule: name(rule),
        what,
    };
    let effects = run.effects.iter().enumerate();
    let effects = effects.map(|(at, effect)| row_of(at, &effect.rule, What::Effect(effect.clone())));
    let broken = run.broken.iter().enumerate();
    let broken = broken.map(|(at, one)| row_of(at, &one.rule, What::Broken(one.message.clone().into())));
    let (effects, broken): (Vec<Did>, Vec<Did>) = (effects.collect(), broken.collect());

    let date = DateField::new("event-date", "Inspection date")
        .value(Day::parse(&page.event_date))
        .on_change(edit(hand, |page: &mut ProgramPage, to: &Option<Day>| {
            page.event_date = to.map_or(EVENT_DATE.to_owned(), |day| day.to_string());
        }));
    let asked = fields()
        .iter()
        .filter(|field| !run.hidden.iter().any(|one| one == field.variable));
    let clear = Button::new("clear", "Clear")
        .icon(icons::ROTATE_CCW)
        .ghost()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, window, cx| {
            if let Open::Program(page) = &mut app.open {
                page.clear(window, cx);
            }
        }));
    let program = program();
    let tried = Section::new("form", "Try the form")
        .meta(program.stage)
        .description(format!("{}, every rule run on it as it is filled.", program.name))
        .action(clear)
        .child(
            col()
                .gap(px(12.0))
                .child(date)
                .children(asked.map(|field| answer_field(field, page, &run, hand))),
        );
    let done = Section::new("done", "What the rules did")
        .meta(effects.len().to_string())
        .flush()
        .child(did("effects", "Effect", effects, window, cx).empty("No rule acts on the form as it is filled."));
    let page = ShellPage::new().child(tried).child(done);
    let page = if broken.is_empty() {
        page
    } else {
        page.child(
            Section::new("broken", "Cannot run")
                .meta(broken.len().to_string())
                .tone(SectionTone::Critical)
                .flush()
                .child(did("not-run", "Why", broken, window, cx)),
        )
    };
    div().id("form-pane").size_full().overflow_y_scroll().child(page)
}

pub fn draw(app: &Workbench, hand: &Hand, window: &mut Window, cx: &App) -> impl IntoElement + use<> {
    let saved = app.program_rule();
    let page =
        row()
            .size_full()
            .items_stretch()
            .child(navigation(app, saved.as_ref().map(|rule| rule.id.as_str()), hand));
    let shown = match (&app.open, &saved) {
        (Open::Program(open), Some(saved)) => open.typed.as_ref().map(|typed| (open, typed, saved)),
        _ => None,
    };
    let body = div().flex_1().min_w_0().h_full();
    page.child(match shown {
        Some((open, typed, saved)) => body.child(
            SplitPane::new(
                "program-rules-split",
                editor(app, open, typed, saved, hand),
                form(app, open, window, cx, hand),
            )
            .default_share(0.58)
            .limits(0.4, 0.75),
        ),
        None => {
            body.child(ShellPage::new().child(PageState::empty("none", "The program has no rules. Add one with New.")))
        }
    })
}

pub fn question(app: &Workbench, hand: &Hand) -> Option<impl IntoElement + use<>> {
    let Open::Program(page) = &app.open else {
        return None;
    };
    let rule = app.program_rule().filter(|_| page.asking)?;
    Some(delete_question::<ProgramPage>(
        &rule.name,
        "The rule goes from the program, and the form stops following it.",
        Workbench::delete_program_rule,
        hand,
    ))
}
