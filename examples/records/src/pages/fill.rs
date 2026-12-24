//! A form opened to fill in: where and when it is for, its sections of questions or its grid of
//! counts, and Submit at the foot.

use std::collections::HashMap;

use gpui::{
    App, Context, Entity, FocusHandle, Focusable as _, SharedString, Subscription, Window, div, prelude::*, px,
};
use sokkel_gpui::{
    ApiLink, Button, Columns, ComputedField, ControlSize, DateField, Day, Fielded, FormBar, InputEvent, InputState,
    IssueCount, IssueEntry, NumberField, PageHeader, PeriodPicker, RepeatedGroup, Section, SelectField, SelectOption,
    ShellPage, TextExt, TextField, TextLinkVariant, TextRole, TextareaState, TimeField, Toast, Tokens, TreeNode,
    TreeSelect, Typed, YesNoField, col, icons, now, row, today, tokens,
};

use super::{count_grid, hear, lost};
use crate::app::{Hand, Records};
use crate::data::backend::{Failure, Household, HouseholdStatus, Submission, arranged};
use crate::data::forms::{
    AnswerValue, Answers, FillContext, Form, FormKind, FormSection, Question, QuestionType, answer_issue, form_of,
    is_answered, js_number, last_whole_period, question_count, questions_of, range_hint, test_answers, test_place,
};
use crate::data::geo::{COUNTRY, Level, children_of, path_of, place_name, place_of};
use crate::parts::{count, count_as, failed, kind_badge, section_trail, told};

/// One answer of a question answered more than once: a key that stays its own, and its text.
type Line = (usize, Entity<InputState>);

/// A form being filled in.
pub struct Fill {
    /// The form, its questions in the order its layout keeps.
    pub form: Form,
    pub answers: Answers,
    pub grid: count_grid::GridView,
    place: Option<String>,
    period: Option<SharedString>,
    period_issue: Option<SharedString>,
    visit: Option<Day>,
    household: Option<String>,
    /// What a field finds wrong itself, and what the server refused, by question.
    field_issues: HashMap<&'static str, SharedString>,
    server_issues: HashMap<String, SharedString>,
    /// A submit was tried, so what is missing is said.
    tried: bool,
    busy: bool,
    seed_text: Entity<InputState>,
    seed: Option<u32>,
    open_issue: Option<SharedString>,
    texts: HashMap<&'static str, Entity<InputState>>,
    areas: HashMap<&'static str, Entity<TextareaState>>,
    lines: HashMap<&'static str, Vec<Line>>,
    made: usize,
    focuses: HashMap<&'static str, FocusHandle>,
    _heard: Vec<Subscription>,
}

/// What stops a submit: the field, what it is called, and what is wrong.
struct Stop {
    id: SharedString,
    label: SharedString,
    text: SharedString,
}

/// Where a kind of form is filed from, said under the place's label.
fn place_meaning(kind: FormKind) -> &'static str {
    match kind {
        FormKind::Periodic => "The place the counts are for. The report is filed under it and its period.",
        FormKind::Event => "The site the visit was made at. The record is filed under it.",
        FormKind::Registration => "Where the household lives. Its visits are filed under the same place.",
        FormKind::Followup => "The site the visit was made from, usually where the household was registered.",
    }
}

/// Why a form is not filed from a place, where it is not.
fn outside(form: &Form, place: &str) -> Option<SharedString> {
    let level = place_of(place)?.level;
    if form.levels.is_empty() || form.levels.contains(&level) {
        return None;
    }
    let levels: Vec<String> = form.levels.iter().map(|level| level.label().to_lowercase()).collect();
    Some(format!("Filed per {}", levels.join(" or ")).into())
}

/// The hierarchy as a tree's nodes, each with its level beside its name.
pub fn place_tree() -> Vec<TreeNode> {
    fn node(id: &str) -> TreeNode {
        let below = children_of(id).into_iter().map(|place| node(&place.id));
        let level = place_of(id).map_or(Level::Site, |place| place.level);
        let node = TreeNode::new(id.to_owned(), place_name(id)).meta(level.label());
        if level == Level::Site {
            node
        } else {
            node.children(below)
        }
    }
    vec![node(COUNTRY)]
}

impl Fill {
    pub fn new(
        app: &Records,
        id: &str,
        household: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Records>,
    ) -> Option<Self> {
        let served = form_of(id)?;
        let form = arranged(served, app.backend.layout_kept(id));
        let today = today(cx);
        let home = household.and_then(|id| app.backend.households.get(id));
        let last = app.prefs.last_place.as_ref().filter(|place| {
            app.prefs.keep_place && household.is_none() && place_of(place).is_some() && outside(&form, place).is_none()
        });
        let seed_text = cx.new(|cx| InputState::new(window, cx).placeholder("Seed"));
        let digits = cx.subscribe_in(&seed_text, window, |_, input, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                let typed = input.read(cx).value();
                let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
                if digits != typed.as_ref() {
                    input.update(cx, |input, cx| input.set_value(digits, window, cx));
                }
                cx.notify();
            }
        });
        let mut fill = Self {
            answers: Answers::default(),
            grid: count_grid::GridView::new(window, cx),
            place: home.map(|home| home.site.clone()).or_else(|| last.cloned()),
            period: form.period.map(|kind| last_whole_period(kind, today).into()),
            period_issue: None,
            visit: (form.kind != FormKind::Periodic).then_some(today),
            household: household.map(str::to_owned),
            field_issues: HashMap::new(),
            server_issues: HashMap::new(),
            tried: false,
            busy: false,
            seed_text,
            seed: None,
            open_issue: None,
            texts: HashMap::new(),
            areas: HashMap::new(),
            lines: HashMap::new(),
            made: 0,
            focuses: ["place", "period", "visit-date", "household"]
                .map(|id| (id, cx.focus_handle()))
                .into(),
            _heard: vec![digits],
            form,
        };
        fill.dress(window, cx);
        Some(fill)
    }

    /// Makes the inputs of the questions answered in words anew, holding the answers given.
    fn dress(&mut self, window: &mut Window, cx: &mut Context<Records>) {
        let asked: Vec<Question> = questions_of(&self.form).cloned().collect();
        for question in asked {
            let mut focus = cx.focus_handle();
            let answer = self.answers.get(question.id);
            let words = answer.and_then(AnswerValue::text).unwrap_or_default().to_owned();
            match question.kind {
                _ if question.repeats => {
                    let held = match answer {
                        Some(AnswerValue::List(texts)) if !texts.is_empty() => texts.clone(),
                        _ => vec![String::new()],
                    };
                    let lines: Vec<Line> = held.into_iter().map(|text| self.line(text, window, cx)).collect();
                    focus = lines[0].1.focus_handle(cx);
                    self.lines.insert(question.id, lines);
                }
                QuestionType::Text => {
                    let input = Self::input(words, window, cx);
                    focus = input.focus_handle(cx);
                    self.texts.insert(question.id, input);
                }
                QuestionType::Multiline => {
                    let area = cx.new(|cx| TextareaState::new(window, cx).default_value(words));
                    cx.subscribe(&area, |app, _, event: &InputEvent, cx| app.typed(event, cx))
                        .detach();
                    focus = area.focus_handle(cx);
                    self.areas.insert(question.id, area);
                }
                _ => {}
            }
            self.focuses.insert(question.id, focus);
        }
    }

    /// What puts the focus in a field.
    fn focus(&self, id: &str) -> FocusHandle {
        self.focuses[id].clone()
    }

    fn input(text: String, window: &mut Window, cx: &mut Context<Records>) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        cx.subscribe(&input, |app, _, event: &InputEvent, cx| app.typed(event, cx))
            .detach();
        input
    }

    fn line(&mut self, text: String, window: &mut Window, cx: &mut Context<Records>) -> Line {
        self.made += 1;
        (self.made, Self::input(text, window, cx))
    }

    /// Reads the answers given in words off their inputs.
    fn read(&mut self, cx: &App) {
        let texts = self.texts.iter().map(|(id, input)| (*id, input.read(cx).value()));
        let areas = self.areas.iter().map(|(id, area)| (*id, area.read(cx).value()));
        let words = texts.chain(areas).map(|(id, text)| {
            let answer = (!text.is_empty()).then(|| AnswerValue::Text(text.to_string()));
            (id, answer)
        });
        let lists = self.lines.iter().map(|(id, lines)| {
            let texts: Vec<String> = lines
                .iter()
                .map(|(_, input)| input.read(cx).value().to_string())
                .collect();
            let some = texts.iter().any(|text| !text.trim().is_empty());
            (*id, some.then_some(AnswerValue::List(texts)))
        });
        let read: Vec<(&'static str, Option<AnswerValue>)> = words.chain(lists).collect();
        for (id, answer) in read {
            if self.answers.get(id) != answer.as_ref() {
                self.set(id, answer);
            }
        }
    }

    /// Gives a question its answer; what the server refused of the last one is past.
    pub fn set(&mut self, id: &str, answer: Option<AnswerValue>) {
        self.answers.set(id, answer);
        self.server_issues.remove(id);
    }

    fn context(&self, household: Option<&Household>) -> FillContext {
        FillContext {
            place: self.place.clone(),
            period: self.period.as_ref().map(ToString::to_string),
            visit_date: self.visit.map(|day| day.to_string()),
            household_size: household.map(|home| home.size as f64),
        }
    }

    /// How many of the questions are answered, and how many there are.
    fn answered(&self) -> (usize, usize) {
        let asked = questions_of(&self.form).filter(|question| question.kind != QuestionType::Computed);
        if self.form.grid.is_some() {
            return (self.answers.0.len(), question_count(&self.form));
        }
        let asked: Vec<&Question> = asked.collect();
        let given = asked
            .iter()
            .filter(|question| is_answered(self.answers.get(question.id)));
        (given.count(), asked.len())
    }

    /// What stops a submit now; with `tried`, what is missing too.
    fn stops(&self, tried: bool) -> Vec<Stop> {
        let stop = |id: &'static str, label: &'static str, text: &str| Stop {
            id: id.into(),
            label: label.into(),
            text: text.to_owned().into(),
        };
        let mut stops = Vec::new();
        if self.place.is_none() && tried {
            stops.push(stop("place", place_label(&self.form), "Say where the record is from."));
        }
        if self.form.period.is_some() && (self.period.is_none() || self.period_issue.is_some()) {
            let text = self
                .period_issue
                .as_ref()
                .map_or("Say which period the report is for.", |text| text);
            stops.push(stop("period", "Reporting period", text));
        }
        if self.form.kind != FormKind::Periodic
            && let Some(text) = match (self.visit, self.field_issues.get("visit-date")) {
                (_, Some(text)) => Some(text.as_ref()),
                (None, None) if tried => Some("Say when the visit was."),
                _ => None,
            }
        {
            stops.push(stop("visit-date", "Visit date", text));
        }
        if self.form.kind == FormKind::Followup && self.household.is_none() && tried {
            stops.push(stop(
                "household",
                "Answering for",
                "Say which household the visit was to.",
            ));
        }
        for question in questions_of(&self.form).filter(|question| question.kind != QuestionType::Computed) {
            let value = self.answers.get(question.id);
            let own = self.field_issues.get(question.id).cloned();
            let own = own
                .or_else(|| answer_issue(question, value).map(Into::into))
                .or_else(|| self.server_issues.get(question.id).cloned());
            let text = match own {
                Some(text) => text,
                None if tried && question.required && !is_answered(value) => "Answer this question.".into(),
                None => continue,
            };
            stops.push(Stop {
                id: question.id.into(),
                label: question.label.into(),
                text,
            });
        }
        stops
    }
}

fn place_label(form: &Form) -> &'static str {
    if form.kind == FormKind::Registration {
        "Registered at"
    } else {
        "Reporting from"
    }
}

impl Records {
    fn typed(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change)
            && let Some(fill) = self.holds::<Fill>()
        {
            fill.read(cx);
            cx.notify();
        }
    }

    fn household_of(&self, fill: &Fill) -> Option<&Household> {
        fill.household.as_ref().and_then(|id| self.backend.households.get(id))
    }

    fn fill_with_test_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = now(cx);
        let Some(fill) = self.holds::<Fill>() else { return };
        let typed = fill.seed_text.read(cx).value().parse::<u32>().ok();
        // a new one each time, by the clock
        let seed = typed.unwrap_or(1000 + (now.unsigned_abs() % 9000) as u32);
        fill.answers = test_answers(&fill.form, seed);
        fill.seed = Some(seed);
        fill.seed_text
            .update(cx, |input, cx| input.set_value(seed.to_string(), window, cx));
        if fill.place.is_none() {
            let site = test_place(seed);
            let region = path_of(&site).get(1).map(|region| region.id.clone());
            let per_region = outside(&fill.form, &site).is_some();
            fill.place = region.filter(|_| per_region).or(Some(site));
        }
        fill.field_issues.clear();
        fill.server_issues.clear();
        fill.dress(window, cx);
        told(
            "Filled with test data",
            format!("Seed {seed}. Change anything you like before submitting."),
        )
        .show(window, cx);
    }

    fn clear_answers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fill) = self.holds::<Fill>() else { return };
        fill.answers = Answers::default();
        fill.field_issues.clear();
        fill.server_issues.clear();
        (fill.tried, fill.seed) = (false, None);
        fill.dress(window, cx);
        Toast::new("Cleared")
            .description("The answers are empty again. Where and when the record is for stay as they were.")
            .show(window, cx);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fill) = self.holds::<Fill>() else { return };
        fill.tried = true;
        if !fill.stops(true).is_empty() {
            failed(
                "Not filed yet",
                "Some answers need attention; the count beside Submit lists them.",
            )
            .show(window, cx);
            return;
        }
        fill.busy = true;
        let Some(fill) = self.held_by::<Fill>() else { return };
        let context = fill.context(self.household_of(fill));
        let mut answers = fill.answers.clone();
        for question in questions_of(&fill.form) {
            if let Some(formula) = &question.formula {
                let worked = (formula.compute)(&fill.answers, &context);
                answers.set(question.id, worked.map(AnswerValue::Number));
            }
        }
        let submission = Submission {
            form_id: fill.form.id.to_owned(),
            place: context.place,
            period: context.period,
            visit_date: context.visit_date,
            household_id: fill.household.clone(),
            answers,
            seed: fill.seed,
        };
        let (place, from) = (fill.place.clone(), self.frame.path.clone());
        self.ask(
            |backend, now| backend.submit(submission, now),
            move |app, answer, window, cx| {
                let here = app.frame.path == from;
                if let Some(fill) = app.holds::<Fill>().filter(|_| here) {
                    fill.busy = false;
                    if let Err(Failure::Refused(issues)) = &answer {
                        let issues = issues.iter();
                        fill.server_issues = issues
                            .map(|issue| (issue.question.clone(), issue.text.clone().into()))
                            .collect();
                    }
                }
                match answer {
                    Ok(receipt) => {
                        if app.prefs.keep_place {
                            app.prefs.last_place = place;
                        }
                        let words = format!("Stored as receipt {}, not yet sent on to the register.", &receipt[..12]);
                        if here {
                            app.go_to(&format!("responses/{receipt}"));
                        }
                        told("Filed", words)
                    }
                    Err(Failure::Refused(issues)) => failed(
                        "The server refused the response",
                        format!("{}; nothing was stored.", count(issues.len(), "issue")),
                    ),
                    Err(Failure::Unreachable) => failed(
                        "Not filed",
                        "The server is not answering, so nothing was stored. Try again once it answers.",
                    ),
                    Err(other) => failed("Not filed", other.to_string()),
                }
                .show(window, cx);
            },
            window,
            cx,
        );
    }
}

pub fn foot(app: &Records) -> Option<String> {
    let (given, of) = app.held_by::<Fill>()?.answered();
    Some(format!("{given} of {of} questions answered"))
}

/// The dress every field of the form shares: what is wrong with it, and whether that stands open.
fn held<F: Fielded>(field: F, id: SharedString, stops: &[Stop], fill: &Fill, hand: &Hand) -> F {
    let wrong = stops.iter().find(|stop| stop.id == id).map(|stop| stop.text.clone());
    let open = fill.open_issue.as_ref() == Some(&id);
    field
        .error(wrong)
        .issue_open(open)
        .on_issue_open_change(hear(hand, move |fill: &mut Fill, open: &bool| {
            fill.open_issue = open.then(|| id.clone());
        }))
}

pub fn draw(app: &Records, id: &str, hand: &Hand, window: &mut Window, cx: &mut Context<Records>) -> ShellPage {
    let Some(fill) = app.held_by::<Fill>() else {
        return lost(
            "No such form",
            section_trail("Forms", "forms", hand),
            format!("The server serves no form called {id}. The form list names every one it serves."),
        );
    };
    let form = &fill.form;
    let stops = fill.stops(fill.tried);
    let (given, total) = fill.answered();
    let layout = hand.go(format!("forms/{}/layout", form.id));
    let header = PageHeader::new("header", form.title)
        .code(form.id)
        .trail(section_trail("Forms", "forms", hand))
        .description(form.description)
        .meta(kind_badge("kind", form))
        .meta(count(total, "question"));
    let header = if form.repeats {
        header.meta("Each visit is its own record")
    } else {
        header
    };
    let ordered = Button::new("layout", "Layout")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::LIST_ORDERED)
        .reason(
            form.sections
                .is_empty()
                .then(|| "A grid of counts has no sections to order.".into()),
        )
        .on_click(move |_, window, cx| layout(window, cx));
    let grid = (form.grid.as_ref()).map(|grid| count_grid::draw(fill, grid, app.prefs.questions_across, hand, cx));
    let context = fill.context(app.household_of(fill));
    let sections = form.sections.iter().filter(|section| !section.questions.is_empty());
    let sections: Vec<_> = sections
        .map(|section| questions(section, fill, &context, &stops, hand))
        .collect();
    ShellPage::new()
        .child(
            header
                .action(ApiLink::new("api", format!("/forms/{}", form.id)))
                .action(ordered),
        )
        .child(filed_for(app, fill, &stops, hand, window, cx))
        .children(grid)
        .children(sections)
        .child(bar(fill, given, total, &stops, hand))
}

/// Where and when the record is for.
fn filed_for(
    app: &Records,
    fill: &Fill,
    stops: &[Stop],
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Records>,
) -> impl IntoElement + use<> {
    let form = &fill.form;
    let today = today(cx);
    let place = TreeSelect::new("place", place_label(form), place_tree())
        .required(true)
        .description(place_meaning(form.kind))
        .value(fill.place.clone())
        .default_expanded(match &fill.place {
            Some(place) => path_of(place).iter().map(|place| place.id.clone()).collect(),
            None => vec![COUNTRY.to_owned()],
        })
        .unavailable({
            let form = form.clone();
            move |node| outside(&form, node.id.as_ref())
        })
        .focus(fill.focus("place"))
        .on_change(hear(hand, |fill: &mut Fill, ids: &[SharedString]| {
            fill.place = ids.first().map(ToString::to_string);
        }));
    let place = if app.prefs.keep_place {
        place.help("The place chosen is kept for the next form.")
    } else {
        place
    };
    let period = form.period.map(|kind| {
        let picker = PeriodPicker::new("period", "Reporting period", kind)
            .required(true)
            .hint(kind.key())
            .description("The period the counts are for. A report for another period is a record of its own.")
            .value(fill.period.clone())
            .today(today)
            .focus(fill.focus("period"))
            .on_change(hear(hand, |fill: &mut Fill, period: &Option<SharedString>| {
                fill.period.clone_from(period);
            }))
            .on_issue(hear(hand, |fill: &mut Fill, issue: &Option<sokkel_gpui::Issue>| {
                fill.period_issue = issue.as_ref().map(|issue| issue.text.clone());
            }));
        // what is wrong with a typed period stands under its own field
        if fill.period_issue.is_some() {
            picker
        } else {
            held(picker, "period".into(), stops, fill, hand)
        }
    });
    let visit = (form.kind != FormKind::Periodic).then(|| {
        let field = DateField::new("visit-date", "Visit date")
            .required(true)
            .description("The day the visit was made. The record is filed under it.")
            .value(fill.visit)
            .max(today)
            .today(today)
            .focus(fill.focus("visit-date"))
            .on_change(hear(hand, |fill: &mut Fill, day: &Option<Day>| fill.visit = *day))
            .on_issue(told_by("visit-date", hand));
        held(field, "visit-date".into(), stops, fill, hand)
    });
    let answering = (form.kind == FormKind::Followup).then(|| household(app, fill, stops, hand, &tokens(window, cx)));
    let identifier = (form.kind == FormKind::Registration).then(|| {
        ComputedField::new(
            "identifier",
            "Household identifier",
            "The server gives the household its identifier when the record is filed, and every visit names it.",
        )
        .words("Given when the record is filed", "from the server")
    });
    Section::new("filed-for", "Filed for")
        .description(
            "Where and when the record is for. It is context, not an answer: the server files the whole record under \
             it.",
        )
        .child(
            Columns::fitting("context", 2, px(224.0))
                .gap(px(16.0))
                .fields()
                .child(held(place, "place".into(), stops, fill, hand))
                .children(period)
                .children(visit)
                .children(answering)
                .children(identifier),
        )
}

/// The registered household a visit was to.
fn household(app: &Records, fill: &Fill, stops: &[Stop], hand: &Hand, t: &Tokens) -> impl IntoElement + use<> {
    let homes = app.backend.households.rows().iter();
    let offered =
        homes.filter(|home| home.status == HouseholdStatus::Active || fill.household.as_ref() == Some(&home.id));
    let options: Vec<SelectOption> = [SelectOption::new("", "Not chosen")]
        .into_iter()
        .chain(offered.map(|home| {
            SelectOption::new(
                home.id.clone(),
                format!("{}, {}", home.identifier, place_name(&home.site)),
            )
        }))
        .collect();
    let help = if options.len() == 1 {
        let enroll = hand.press(|app, _, _| app.go_to("forms/FRM-ENROLL"));
        Some(
            sokkel_gpui::LinkedText::new("register")
                .text("No household is registered yet. ")
                .link_as(TextLinkVariant::Default, "Register one first.", enroll),
        )
    } else {
        app.household_of(fill).map(|home| {
            let path = format!("people/{}", home.id);
            sokkel_gpui::LinkedText::new("household-said")
                .text(format!(
                    "{}, registered at {}. ",
                    count_as(home.size as usize, "person", "people"),
                    place_name(&home.site)
                ))
                .link_as(
                    TextLinkVariant::Default,
                    "Open the household",
                    hand.press(move |app, _, _| app.go_to(&path)),
                )
        })
    };
    let field = SelectField::new("household", "Answering for", options)
        .required(true)
        .description("The registered household the visit was to.")
        .value(SharedString::from(fill.household.clone().unwrap_or_default()))
        .focus(fill.focus("household"))
        .on_change(hand.hear(|app, id: &SharedString, _, _| {
            let site = app.backend.households.get(id).map(|home| home.site.clone());
            if let Some(fill) = app.holds::<Fill>() {
                fill.household = (!id.is_empty()).then(|| id.to_string());
                fill.place = fill.place.take().or(site);
            }
        }));
    col()
        .gap(px(6.0))
        .child(held(field, "household".into(), stops, fill, hand))
        .children(help.map(|help| {
            div()
                .text_role(t, TextRole::Help)
                .text_color(t.color("muted-foreground"))
                .child(help)
        }))
}

fn questions(
    section: &FormSection,
    fill: &Fill,
    context: &FillContext,
    stops: &[Stop],
    hand: &Hand,
) -> impl IntoElement + use<> {
    let long = section
        .questions
        .iter()
        .any(|question| question.kind == QuestionType::Multiline);
    let asked = section.questions.iter();
    let fields: Vec<_> = asked
        .map(|question| field(question, fill, context, stops, hand))
        .collect();
    let drawn = Section::new(section.id, section.title)
        .meta(count(section.questions.len(), "question"))
        .child(
            Columns::fitting("questions", if long { 2 } else { 3 }, px(160.0))
                .gap(px(16.0))
                .fields()
                .children(fields),
        );
    match section.description {
        Some(words) => drawn.description(words),
        None => drawn,
    }
}

/// Hears what a field finds wrong itself.
fn told_by(id: &'static str, hand: &Hand) -> impl Fn(&Option<sokkel_gpui::Issue>, &mut Window, &mut App) + 'static {
    hear(hand, move |fill: &mut Fill, issue: &Option<sokkel_gpui::Issue>| {
        match issue {
            Some(issue) => fill.field_issues.insert(id, issue.text.clone()),
            None => fill.field_issues.remove(id),
        };
    })
}

fn field(question: &Question, fill: &Fill, context: &FillContext, stops: &[Stop], hand: &Hand) -> gpui::AnyElement {
    let (id, label) = (question.id, question.label);
    let answer = fill.answers.get(id);
    let focus = fill.focus(id);
    // what every field of a question says
    fn asked<F: Fielded>(field: F, question: &Question, help: Option<String>) -> F {
        let field = field.required(question.required);
        let field = match question.description {
            Some(words) => field.description(words),
            None => field,
        };
        match question.help.map(str::to_owned).or(help) {
            Some(words) => field.help(words),
            None => field,
        }
    }
    let dress = |id: &'static str| (SharedString::from(id), stops, fill, hand);
    if question.repeats {
        return repeated(question, fill, stops, hand).into_any_element();
    }
    match question.kind {
        QuestionType::Computed => {
            let Some(formula) = &question.formula else {
                return div().into_any_element();
            };
            let worked = (formula.compute)(&fill.answers, context);
            let field = ComputedField::new(id, label, formula.why)
                .value(worked.map(|value| SharedString::from(js_number(value))))
                .formula(formula.expression)
                .numeric();
            match question.unit {
                Some(unit) => field.unit(unit),
                None => field,
            }
            .into_any_element()
        }
        QuestionType::Integer | QuestionType::Decimal => {
            let field = NumberField::new(id, label)
                .value(answer.and_then(AnswerValue::number))
                .min(question.min)
                .max(question.max)
                .focus(focus)
                .on_change(hear(hand, move |fill: &mut Fill, value: &Option<f64>| {
                    fill.set(id, value.map(AnswerValue::Number));
                }))
                .on_issue(told_by(id, hand));
            let field = if question.kind == QuestionType::Integer {
                field.integer()
            } else {
                field
            };
            let field = match question.unit {
                Some(unit) => field.hint(unit),
                None => field,
            };
            let (id, stops, fill, hand) = dress(id);
            held(asked(field, question, range_hint(question)), id, stops, fill, hand).into_any_element()
        }
        QuestionType::YesNo => {
            let on = match answer {
                Some(AnswerValue::Bool(on)) => Some(*on),
                _ => None,
            };
            let field = YesNoField::new(id, label).value(on).on_change(hear(
                hand,
                move |fill: &mut Fill, on: &Option<bool>| {
                    fill.set(id, on.map(AnswerValue::Bool));
                },
            ));
            let field = if question.yes_only { field.yes_only() } else { field };
            let (id, stops, fill, hand) = dress(id);
            held(asked(field, question, None), id, stops, fill, hand).into_any_element()
        }
        QuestionType::Choice => {
            let options = question.options.iter();
            let options = options.map(|option| SelectOption::new(option.value, option.label));
            let options = [SelectOption::new("", "Not answered")].into_iter().chain(options);
            let chosen = answer.and_then(AnswerValue::text).unwrap_or_default().to_owned();
            let field = SelectField::new(id, label, options)
                .value(SharedString::from(chosen))
                .focus(focus)
                .on_change(hear(hand, move |fill: &mut Fill, value: &SharedString| {
                    fill.set(id, (!value.is_empty()).then(|| AnswerValue::Text(value.to_string())));
                }));
            let (id, stops, fill, hand) = dress(id);
            held(asked(field, question, None), id, stops, fill, hand).into_any_element()
        }
        QuestionType::Time => {
            let field = TimeField::new(id, label)
                .value(answer.and_then(AnswerValue::text).map(|time| time.to_owned().into()))
                .focus(focus)
                .on_change(hear(hand, move |fill: &mut Fill, time: &Option<SharedString>| {
                    fill.set(id, time.as_ref().map(|time| AnswerValue::Text(time.to_string())));
                }))
                .on_issue(told_by(id, hand));
            let (id, stops, fill, hand) = dress(id);
            held(asked(field, question, None), id, stops, fill, hand).into_any_element()
        }
        QuestionType::Date => {
            let day = answer.and_then(AnswerValue::text).and_then(Day::parse);
            let field = DateField::new(id, label)
                .value(day)
                .focus(focus)
                .on_change(hear(hand, move |fill: &mut Fill, day: &Option<Day>| {
                    fill.set(id, day.map(|day| AnswerValue::Text(day.to_string())));
                }))
                .on_issue(told_by(id, hand));
            let (id, stops, fill, hand) = dress(id);
            held(asked(field, question, None), id, stops, fill, hand).into_any_element()
        }
        QuestionType::Text | QuestionType::Multiline => {
            let field = match (fill.areas.get(id), fill.texts.get(id)) {
                (Some(area), _) => TextField::area(area, label).rows(4),
                (_, Some(input)) => TextField::new(input, label),
                _ => return div().into_any_element(),
            };
            let (id, stops, fill, hand) = dress(id);
            held(asked(field, question, None), id, stops, fill, hand).into_any_element()
        }
    }
}

/// A question answered more than once: a row of its text field for each answer, each with Remove,
/// and Add for another.
fn repeated(question: &Question, fill: &Fill, stops: &[Stop], hand: &Hand) -> impl IntoElement + use<> {
    let id = question.id;
    let lines = fill.lines.get(id).cloned().unwrap_or_default();
    let group = RepeatedGroup::new(id, question.label)
        .required(question.required)
        .min(1)
        .on_add(hand.press(move |app, window, cx| {
            if let Some(fill) = app.holds::<Fill>() {
                let line = fill.line(String::new(), window, cx);
                let field = line.1.clone();
                fill.lines.entry(id).or_default().push(line);
                window.focus(&field.focus_handle(cx), cx);
            }
        }))
        .on_remove(hand.hear(move |app, at: &usize, _, cx| {
            if let Some(fill) = app.holds::<Fill>() {
                if let Some(lines) = fill.lines.get_mut(id).filter(|lines| *at < lines.len()) {
                    lines.remove(*at);
                }
                fill.read(cx);
            }
        }));
    let group = match question.description {
        Some(words) => group.description(words),
        None => group,
    };
    let rows = lines.into_iter().enumerate();
    let group = rows.fold(group, |group, (at, (key, input))| {
        let name = format!("{}, Answer {}", question.label, at + 1);
        group.row(key, TextField::new(&input, name).hide_label().mono())
    });
    held(group, id.into(), stops, fill, hand)
}

/// Clear, the test data and its seed at the bar's start; what is wrong and Submit at its end.
fn bar(fill: &Fill, given: usize, total: usize, stops: &[Stop], hand: &Hand) -> FormBar {
    let clear = Button::new("clear", "Clear")
        .size(ControlSize::Sm)
        .ghost()
        .icon(icons::ERASER)
        .disabled(fill.answers.0.is_empty())
        .on_click(hand.press(|app, window, cx| app.clear_answers(window, cx)));
    let test = Button::new("test-data", "Fill with test data")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::SPARKLES)
        .on_click(hand.press(|app, window, cx| app.fill_with_test_data(window, cx)));
    let seed = div().w(px(96.0)).child(
        TextField::new(&fill.seed_text, "Seed")
            .hide_label()
            .mono()
            .size(ControlSize::Sm),
    );
    let entries = stops.iter().map(|stop| {
        let id = stop.id.clone();
        let go = hand.act(move |app, window, cx| {
            if let Some(fill) = app.holds::<Fill>() {
                fill.open_issue = Some(id.clone());
                if let Some(handle) = fill.focuses.get(id.as_ref()) {
                    window.focus(handle, cx);
                }
            }
        });
        IssueEntry::new(stop.label.clone(), sokkel_gpui::Issue::critical(stop.text.clone()), go)
    });
    let send = Button::new("submit", if fill.busy { "Submitting" } else { "Submit" })
        .size(ControlSize::Sm)
        .icon(icons::SEND)
        .reason(fill.busy.then(|| "Filing".into()))
        .on_click(hand.press(|app, window, cx| app.submit(window, cx)));
    FormBar::new()
        .start(row().gap(px(8.0)).child(clear).child(test).child(seed))
        .note(match fill.seed {
            Some(seed) => format!("Test data from seed {seed}"),
            None => format!("{given} of {total} answered"),
        })
        .child(IssueCount::of("issues", entries))
        .child(send)
}
