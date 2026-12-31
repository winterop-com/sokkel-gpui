//! Questionnaire (sokkel-ui's primitive `questionnaire`): questions that an assistant asks back, one at a time.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, Focusable as _, KeyDownEvent, Role, SharedString,
    Subscription, Window, accesskit::Invalid, div, prelude::*, px,
};
use gpui_base::input::{Enter, MoveDown, MoveUp};

use crate::parts::in_text;
use crate::widgets::values::radio::radio_mark;
use crate::{
    Button, Fielded, Focus, InputEvent, InputState, Issue, IssuePlacement, PaintExt, TextExt, TextField, TextRole,
    Tokens, Weight, col, focus_outline, icons, noted, phrase, probe, ring, row, spoken, tokens, word,
};

/// An answer that a person can choose in a [`Question`].
pub struct QuestionChoice {
    value: SharedString,
    label: SharedString,
    description: Option<SharedString>,
    disabled: bool,
}

impl QuestionChoice {
    /// `value` is the name of the choice for the app, and `label` is its text.
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            description: None,
            disabled: false,
        }
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// The person cannot choose it. It has no key, and the arrow keys pass it.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// One question of a questionnaire. Its answer is one choice, or more with [`Question::multiple`], or a text that the
/// person types with [`Question::typed`]. A question can have choices and a text.
pub struct Question {
    name: SharedString,
    title: SharedString,
    description: Option<SharedString>,
    choices: Vec<QuestionChoice>,
    multiple: bool,
    typed: Option<SharedString>,
    chosen: Vec<SharedString>,
    text: SharedString,
    required: bool,
    disabled: bool,
    missing: Option<SharedString>,
}

impl Question {
    /// `name` is the name of the question for the app, and `title` is the question.
    pub fn new(name: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            title: title.into(),
            description: None,
            choices: Vec::new(),
            multiple: false,
            typed: None,
            chosen: Vec::new(),
            text: SharedString::default(),
            required: false,
            disabled: false,
            missing: None,
        }
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    pub fn choices(mut self, choices: impl IntoIterator<Item = QuestionChoice>) -> Self {
        self.choices = choices.into_iter().collect();
        self
    }

    /// Lets the person choose more than one answer.
    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    /// Adds a field for a text, with the words that it shows while it is empty. If the person can give only one answer,
    /// a text takes the place of the choice.
    pub fn typed(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.typed = Some(placeholder.into());
        self
    }

    /// The values of the choices that are chosen at the start.
    pub fn chosen<V: Into<SharedString>>(mut self, values: impl IntoIterator<Item = V>) -> Self {
        self.chosen = values.into_iter().map(Into::into).collect();
        self
    }

    /// The text in the field at the start.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self
    }

    /// The person must give an answer. Without this, the question has a Skip button.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// Shows the answer, which the person cannot change.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The words below the question when the person continues without an answer.
    pub fn missing(mut self, words: impl Into<SharedString>) -> Self {
        self.missing = Some(words.into());
        self
    }
}

/// The answer to one [`Question`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionAnswer {
    /// The name of the question.
    pub name: SharedString,
    /// The values of the chosen answers, in the order of the choices.
    pub choices: Vec<SharedString>,
    /// The text that the person typed, without spaces at its ends.
    pub text: Option<SharedString>,
    pub skipped: bool,
}

/// The keys that choose the answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionKeys {
    /// A to Z.
    Letters,
    /// 1 to 9.
    Numbers,
}

impl QuestionKeys {
    fn key(self, nth: usize) -> Option<char> {
        let (first, count) = match self {
            Self::Letters => (b'A', 26),
            Self::Numbers => (b'1', 9),
        };
        (nth < count).then(|| char::from(first + nth as u8))
    }
}

/// A question with what the person did with it.
struct Asked {
    question: Question,
    choices: Vec<FocusHandle>,
    on: Vec<bool>,
    input: Option<Entity<InputState>>,
    /// The text in the field is the answer, or one of the answers.
    typed: bool,
    skipped: bool,
    /// The person tried to continue.
    tried: bool,
    refused: Option<SharedString>,
}

/// An answer that can have the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Choice(usize),
    Text,
}

impl Asked {
    fn answered(&self) -> bool {
        self.typed || self.on.contains(&true)
    }

    fn passes(&self) -> bool {
        self.question.disabled || self.skipped || self.refused.is_none() && self.answered()
    }

    /// Only one answer at a time.
    fn radios(&self) -> bool {
        !self.question.multiple
    }

    fn can_skip(&self) -> bool {
        !self.question.required && !self.question.disabled
    }

    /// The answers that the person can use, from the top down.
    fn spots(&self) -> Vec<Spot> {
        if self.question.disabled {
            return Vec::new();
        }
        let choices = self.question.choices.iter().enumerate();
        let choices = choices.filter(|(_, choice)| !choice.disabled);
        let text = self.input.is_some().then_some(Spot::Text);
        choices.map(|(nth, _)| Spot::Choice(nth)).chain(text).collect()
    }

    fn is_on(&self, spot: Spot) -> bool {
        match spot {
            Spot::Choice(nth) => self.on[nth],
            Spot::Text => self.typed,
        }
    }

    fn choose(&mut self, nth: usize) {
        if self.radios() {
            if self.on[nth] {
                return;
            }
            self.on.fill(false);
            self.typed = false;
            self.on[nth] = true;
        } else {
            self.on[nth] = !self.on[nth];
        }
        self.touched();
    }

    fn typed(&mut self, text: &str) {
        self.typed = !text.trim().is_empty();
        if self.typed && self.radios() {
            self.on.fill(false);
        }
        self.touched();
    }

    fn touched(&mut self) {
        self.skipped = false;
        self.refused = None;
    }

    fn answer(&self, cx: &App) -> QuestionAnswer {
        let chosen = self.question.choices.iter().zip(&self.on).filter(|(_, on)| **on);
        let text = self.input.as_ref().filter(|_| self.typed);
        QuestionAnswer {
            name: self.question.name.clone(),
            choices: chosen.map(|(choice, _)| choice.value.clone()).collect(),
            text: text.map(|input| input.read(cx).value().trim().to_owned().into()),
            skipped: self.skipped,
        }
    }

    fn focus_of(&self, spot: Spot, cx: &App) -> Option<FocusHandle> {
        match spot {
            Spot::Choice(nth) => self.choices.get(nth).cloned(),
            Spot::Text => self.input.as_ref().map(|input| input.focus_handle(cx)),
        }
    }
}

/// The questions and their answers. The app makes it and keeps it while a [`Questionnaire`] shows it.
pub struct QuestionnaireState {
    asked: Vec<Asked>,
    at: usize,
    /// The focus of the question itself, which a new question gets.
    title: FocusHandle,
    _heard: Vec<Subscription>,
}

impl QuestionnaireState {
    pub fn new(questions: impl IntoIterator<Item = Question>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut heard = Vec::new();
        let asked = questions.into_iter().enumerate().map(|(nth, question)| {
            let input = question.typed.clone().map(|placeholder| {
                let text = question.text.clone();
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).default_value(text));
                heard.push(cx.subscribe(&input, move |this: &mut Self, input, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        let text = input.read(cx).value();
                        this.asked[nth].typed(&text);
                        cx.notify();
                    }
                }));
                input
            });
            let mut on: Vec<_> = question
                .choices
                .iter()
                .map(|choice| question.chosen.contains(&choice.value))
                .collect();
            if !question.multiple {
                let first = on.iter().position(|on| *on);
                on.iter_mut().enumerate().for_each(|(nth, on)| *on = Some(nth) == first);
            }
            let typed = input.is_some() && !question.text.trim().is_empty();
            Asked {
                choices: question.choices.iter().map(|_| cx.focus_handle()).collect(),
                typed: typed && (question.multiple || !on.contains(&true)),
                on,
                question,
                input,
                skipped: false,
                tried: false,
                refused: None,
            }
        });
        let asked = asked.collect();
        Self {
            asked,
            at: 0,
            title: cx.focus_handle(),
            _heard: heard,
        }
    }

    /// The name of the question that shows at the start. The default is the first question.
    pub fn start(mut self, name: &str) -> Self {
        self.at = self.place(name).unwrap_or(0);
        self
    }

    /// The name of the question that shows now.
    pub fn current(&self) -> Option<&SharedString> {
        self.asked.get(self.at).map(|asked| &asked.question.name)
    }

    /// The answers of now, one for each question. An answer can be empty.
    pub fn answers(&self, cx: &App) -> Vec<QuestionAnswer> {
        self.asked.iter().map(|asked| asked.answer(cx)).collect()
    }

    /// Why the app refuses the answer to a question. The words show below the question until the person changes the
    /// answer, and the person cannot continue before that.
    pub fn refuse(&mut self, name: &str, why: impl Into<SharedString>, cx: &mut Context<Self>) {
        if let Some(at) = self.place(name) {
            self.asked[at].refused = Some(why.into());
            cx.notify();
        }
    }

    fn place(&self, name: &str) -> Option<usize> {
        self.asked.iter().position(|asked| asked.question.name == name)
    }

    fn go(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.at = to;
        window.focus(&self.title, cx);
        cx.notify();
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at > 0 {
            self.go(self.at - 1, window, cx);
        }
    }

    /// Goes to the next question, or gives the answers after the last one. If an answer is not correct, the focus goes
    /// to it.
    fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Vec<QuestionAnswer>> {
        let last = self.at + 1 >= self.asked.len();
        // a question before this one can have no answer, because the start can be at any question
        let checked = if last {
            0..self.asked.len()
        } else {
            self.at..self.at + 1
        };
        let mut wrong = None;
        for nth in checked {
            self.asked[nth].tried = true;
            if wrong.is_none() && !self.asked[nth].passes() {
                wrong = Some(nth);
            }
        }
        cx.notify();
        if let Some(wrong) = wrong {
            self.at = wrong;
            let asked = &self.asked[wrong];
            let spot = asked.typed.then_some(Spot::Text);
            let spot = spot.or_else(|| asked.spots().first().copied());
            let to = spot.and_then(|spot| asked.focus_of(spot, cx));
            window.focus(&to.unwrap_or_else(|| self.title.clone()), cx);
            return None;
        }
        if last {
            return Some(self.answers(cx));
        }
        self.go(self.at + 1, window, cx);
        None
    }

    fn skip(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Vec<QuestionAnswer>> {
        let asked = self.asked.get_mut(self.at).filter(|asked| asked.can_skip())?;
        asked.on.fill(false);
        asked.typed = false;
        asked.touched();
        asked.skipped = true;
        if let Some(input) = &asked.input {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.go_on(window, cx)
    }

    fn choose(&mut self, nth: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = self.asked.get_mut(self.at) else {
            return;
        };
        if asked.question.disabled || asked.question.choices[nth].disabled {
            return;
        }
        asked.choose(nth);
        window.focus(&asked.choices[nth], cx);
        cx.notify();
    }

    fn spot(&self, window: &Window, cx: &App) -> Option<Spot> {
        let asked = self.asked.get(self.at)?;
        let mut spots = asked.spots().into_iter();
        spots.find(|spot| asked.focus_of(*spot, cx).is_some_and(|own| own.is_focused(window)))
    }

    /// Up or Down from one answer to the next. The last one continues at the first one.
    fn walk(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(asked) = self.asked.get(self.at) else {
            return false;
        };
        let spots = asked.spots();
        let from = self
            .spot(window, cx)
            .and_then(|spot| spots.iter().position(|one| *one == spot));
        let to = match from {
            _ if spots.is_empty() => return false,
            Some(at) if down => spots[(at + 1) % spots.len()],
            Some(at) => spots[(at + spots.len() - 1) % spots.len()],
            None if !self.title.is_focused(window) => return false,
            None => {
                let chosen = spots.iter().copied().find(|spot| asked.is_on(*spot));
                chosen.unwrap_or(spots[if down { 0 } else { spots.len() - 1 }])
            }
        };
        match to {
            Spot::Choice(nth) if asked.radios() => self.choose(nth, window, cx),
            to => {
                if let Some(own) = asked.focus_of(to, cx) {
                    window.focus(&own, cx);
                }
            }
        }
        true
    }

    /// The choice that has `key`, or the field after the choices.
    fn keyed(&self, keys: QuestionKeys, key: &str) -> Option<Spot> {
        let asked = self.asked.get(self.at)?;
        let mut letters = key.chars();
        let key = letters
            .next()
            .filter(|_| letters.next().is_none())?
            .to_ascii_uppercase();
        let mut spots = asked.spots().into_iter().enumerate();
        spots
            .find(|(nth, _)| keys.key(*nth) == Some(key))
            .map(|(_, spot)| spot)
            .filter(|spot| matches!(spot, Spot::Choice(_)))
    }
}

type Submit = Rc<dyn Fn(&Vec<QuestionAnswer>, &mut Window, &mut App)>;

/// Shows the questions of a [`QuestionnaireState`] one at a time, with the buttons to go back, to skip and to continue.
/// Put it in a [`crate::Surface`] or in a message.
///
/// - Up and Down go through the answers. In a question with one answer, they also choose.
/// - Left and Right go to the question before and to the one after.
/// - Enter on a chosen answer continues, and so does Cmd+Enter or Ctrl+Enter from any place.
#[derive(IntoElement)]
pub struct Questionnaire {
    state: Entity<QuestionnaireState>,
    keys: Option<QuestionKeys>,
    submit: Option<Submit>,
}

impl Questionnaire {
    pub fn new(state: &Entity<QuestionnaireState>) -> Self {
        Self {
            state: state.clone(),
            keys: None,
            submit: None,
        }
    }

    /// Gives each choice a key, which shows at its end.
    pub fn shortcuts(mut self, keys: QuestionKeys) -> Self {
        self.keys = Some(keys);
        self
    }

    /// Called with an answer for each question when the person submits the last question.
    pub fn on_submit(mut self, submit: impl Fn(&Vec<QuestionAnswer>, &mut Window, &mut App) + 'static) -> Self {
        self.submit = Some(Rc::new(submit));
        self
    }
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

impl RenderOnce for Questionnaire {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = self.state;
        let id = ElementId::from(("questionnaire", state.entity_id()));
        let root = col().id(id.clone()).w_full().min_w_0().gap(t.px(16.0));
        let (at, total) = (state.read(cx).at, state.read(cx).asked.len());
        if at >= total {
            return root.into_any_element();
        }

        let step = |take: fn(&mut QuestionnaireState, &mut Window, &mut Context<QuestionnaireState>) -> _| -> Act {
            let (state, submit) = (state.clone(), self.submit.clone());
            Rc::new(move |window, cx| {
                let answers: Option<Vec<QuestionAnswer>> = state.update(cx, |state, cx| take(state, window, cx));
                if let (Some(answers), Some(submit)) = (answers, &submit) {
                    submit(&answers, window, cx);
                }
            })
        };
        let go_on = step(QuestionnaireState::go_on);
        let skip = step(QuestionnaireState::skip);
        let back = step(|state, window, cx| {
            state.back(window, cx);
            None
        });

        let progress = (total > 1).then(|| {
            let count = [("number", (at + 1).into()), ("total", total.into())];
            let words = phrase(cx, "stepIndicator.step", &count);
            let line = div()
                .id((id.clone(), "progress"))
                .role(Role::ProgressIndicator)
                .aria_label(words.clone())
                .text_role(&t, TextRole::Xs)
                .weight(&t, Weight::Medium)
                .tabular()
                .text_color(t.color("muted-foreground"))
                .child(words.clone());
            let line = noted(line, move |node| {
                node.set_min_numeric_value(1.0);
                node.set_max_numeric_value(total as f64);
                node.set_numeric_value((at + 1) as f64);
            });
            spoken((id.clone(), "step"), words).changes().around(line)
        });

        let question = draw_question(&id, &state, self.keys, &t, window, cx);
        let can_skip = state.read(cx).asked[at].can_skip();
        let press = |act: &Act| {
            let act = act.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| act(window, cx)
        };
        let button = |part: &'static str, id_of: &str| Button::new((id.clone(), part), word(cx, id_of));
        let previous = (at > 0).then(|| {
            button("previous", "questionnaire.previous")
                .outline()
                .on_click(press(&back))
        });
        let skipping = can_skip.then(|| button("skip", "questionnaire.skip").outline().on_click(press(&skip)));
        let on = if at + 1 < total {
            button("next", "questionnaire.next")
        } else {
            button("submit", "questionnaire.submit")
        };
        let actions = row()
            .w_full()
            .min_w_0()
            .gap(t.px(8.0))
            .children(previous)
            .child(div().flex_1())
            .children(skipping)
            .child(on.on_click(press(&go_on)));

        let walk = |down: bool| {
            let state = state.clone();
            move |window: &mut Window, cx: &mut App| {
                // a text that is there keeps its own keys
                let free = match state.read(cx).asked[at].input.as_ref() {
                    Some(input) if in_text(window) => input.read(cx).value().trim().is_empty(),
                    _ => true,
                };
                if free && state.update(cx, |state, cx| state.walk(down, window, cx)) {
                    cx.stop_propagation();
                }
            }
        };
        let (up, down) = (walk(false), walk(true));
        let entered = {
            let (state, go_on) = (state.clone(), go_on.clone());
            move |enter: &Enter, window: &mut Window, cx: &mut App| {
                let asked = &state.read(cx).asked[at];
                let composing = asked.input.as_ref().is_some_and(|input| input.read(cx).is_composing());
                if !composing && (enter.secondary || asked.typed) {
                    cx.stop_propagation();
                    go_on(window, cx);
                }
            }
        };
        let keys = key_handler(state, self.keys, [back, go_on], walk_keys(up.clone(), down.clone()));
        root.capture_action(move |_: &MoveUp, window, cx| up(window, cx))
            .capture_action(move |_: &MoveDown, window, cx| down(window, cx))
            .capture_action(entered)
            .capture_key_down(keys)
            .children(progress)
            .child(question)
            .child(actions)
            .into_any_element()
    }
}

fn walk_keys(
    up: impl Fn(&mut Window, &mut App) + 'static,
    down: impl Fn(&mut Window, &mut App) + 'static,
) -> impl Fn(bool, &mut Window, &mut App) {
    move |goes_down, window, cx| match goes_down {
        true => down(window, cx),
        false => up(window, cx),
    }
}

/// The keys outside the text field, which has its own.
fn key_handler(
    state: Entity<QuestionnaireState>,
    keys: Option<QuestionKeys>,
    [back, go_on]: [Act; 2],
    walk: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        let stroke = &event.keystroke;
        let held = stroke.modifiers;
        let key = stroke.key.as_str();
        if in_text(window) {
            return;
        }
        if key == "enter" && (held.platform || held.control) && !held.alt && !held.shift {
            cx.stop_propagation();
            if !event.is_held {
                go_on(window, cx);
            }
            return;
        }
        if held.platform || held.control || held.alt {
            return;
        }
        let (spot, chosen, radio, passes) = {
            let this = state.read(cx);
            let asked = &this.asked[this.at];
            let spot = this.spot(window, cx);
            let radio = asked.radios() && matches!(spot, Some(Spot::Choice(_)));
            (
                spot,
                spot.is_some_and(|spot| asked.is_on(spot)),
                radio,
                asked.answered() || asked.skipped,
            )
        };
        match key {
            "up" | "down" => walk(key == "down", window, cx),
            // the arrows of a radio button
            "left" | "right" if radio => walk(key == "right", window, cx),
            "left" | "right" => {
                cx.stop_propagation();
                match key {
                    _ if event.is_held => {}
                    "left" => back(window, cx),
                    _ if !passes => {}
                    _ if state.read(cx).at + 1 < state.read(cx).asked.len() => go_on(window, cx),
                    _ => {}
                }
            }
            "enter" if spot.is_some() => {
                cx.stop_propagation();
                if chosen && !event.is_held {
                    go_on(window, cx);
                }
            }
            _ => {
                let spot = keys.and_then(|keys| state.read(cx).keyed(keys, key));
                if let Some(Spot::Choice(nth)) = spot {
                    cx.stop_propagation();
                    if !event.is_held {
                        state.update(cx, |state, cx| state.choose(nth, window, cx));
                    }
                }
            }
        }
    }
}

fn draw_question(
    id: &ElementId,
    state: &Entity<QuestionnaireState>,
    keys: Option<QuestionKeys>,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let this = state.read(cx);
    let (at, own) = (this.at, this.title.clone());
    let asked = &this.asked[at];
    let question = &asked.question;
    let error = asked.refused.clone().or_else(|| {
        (asked.tried && !asked.passes()).then(|| {
            question.missing.clone().unwrap_or_else(|| {
                let id = match question.choices.is_empty() {
                    true => "schemaIssue.enter",
                    false => "schemaIssue.choose",
                };
                word(cx, id)
            })
        })
    });
    let invalid = error.is_some() && !question.disabled;
    let muted = t.color("muted-foreground");
    let radios = asked.radios();
    let spots = asked.spots();
    let stop = spots
        .iter()
        .find(|spot| asked.is_on(**spot))
        .or(spots.first())
        .copied()
        // from a typed answer, Shift+Tab goes to the first choice
        .filter(|spot| matches!(spot, Spot::Choice(_)))
        .or(spots.first().copied());

    let count = question.choices.len();
    let rows = question.choices.iter().enumerate().map(|(nth, choice)| {
        let spot = Spot::Choice(nth);
        let place = spots.iter().position(|one| *one == spot);
        let own = Focus::of(asked.choices[nth].clone(), window);
        let key = keys.zip(place).and_then(|(keys, place)| keys.key(place));
        let on = asked.on[nth];
        draw_choice(
            (id.clone(), format!("{at}-{nth}")).into(),
            choice,
            Look {
                on,
                radios,
                invalid,
                shut: place.is_none(),
                focus: own,
                stop: !radios || stop == Some(spot),
                key,
                place: (nth, count),
            },
            state,
            t,
        )
    });
    let rows: Vec<_> = rows.collect();
    let input = asked.input.clone();
    let (title, description) = (question.title.clone(), question.description.clone());
    let (placeholder, shut) = (question.typed.clone(), question.disabled);

    let field = input.map(|input| {
        // its edge is the mark, and the words are below
        let issue = error.clone().map(Issue::critical);
        TextField::new(&input, title.clone())
            .placeholder(placeholder.unwrap_or_default())
            .hide_label()
            .issue_placement(IssuePlacement::Edge)
            .issues(issue)
            .disabled(shut)
    });
    let head = col()
        .min_w_0()
        .child(div().text_role(t, TextRole::DetailTitle).child(title.clone()))
        .children(
            description
                .clone()
                .map(|words| div().text_role(t, TextRole::Sm).text_color(muted).child(words)),
        );
    let role = if radios && !rows.is_empty() {
        Role::RadioGroup
    } else {
        Role::Group
    };
    let group = col()
        .id((id.clone(), format!("question-{at}")))
        .role(role)
        .aria_label(title)
        .when_some(description, |el, words| el.aria_description(words))
        .track_focus(&own)
        .min_w_0()
        .gap(t.px(16.0))
        .child(head)
        .when(!rows.is_empty(), |el| {
            el.child(col().min_w_0().gap(t.px(8.0)).children(rows))
        })
        .children(field)
        .children(error.filter(|_| invalid).map(|words| {
            let line = div()
                .mt(t.px(8.0))
                .text_role(t, TextRole::Sm)
                .text_color(t.color("destructive"))
                .child(words.clone())
                .child(probe(words.clone()));
            spoken((id.clone(), format!("error-{at}")), words)
                .urgent(true)
                .around(line)
        }));
    noted(group, move |node| {
        if invalid {
            node.set_invalid(Invalid::True);
        }
    })
    .into_any_element()
}

struct Look {
    on: bool,
    radios: bool,
    invalid: bool,
    shut: bool,
    focus: Focus,
    stop: bool,
    key: Option<char>,
    place: (usize, usize),
}

fn draw_choice(
    id: ElementId,
    choice: &QuestionChoice,
    look: Look,
    state: &Entity<QuestionnaireState>,
    t: &Tokens,
) -> AnyElement {
    let (nth, count) = look.place;
    let told = choice.description.is_some();
    let lower = px(if told { 2.0 } else { 1.8 });
    let line = px(t.role(TextRole::Sm).size * 1.375);
    let edge = match () {
        () if look.invalid => t.color_at("critical", 0.8),
        () if look.on => t.color_at("primary", 0.4),
        () => t.color("input"),
    };
    let ground = match () {
        () if look.on => Some(t.color("muted")),
        () if t.dark => Some(t.color_at("input", 0.2)),
        () => None,
    };
    let mark = if look.radios {
        radio_mark(look.on, false, t)
    } else {
        let state = if look.on { "checked" } else { "rest" };
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .border_1()
            .rounded(t.radius("sm"))
            .paint(t.paint(&format!("checkbox-field.base.{state}.box")))
            .when(look.on, |el| el.child(icons::CHECK.size(px(14.0))))
    };
    let words = col()
        .flex_1()
        .min_w_0()
        .gap(t.px(2.0))
        .child(div().child(choice.label.clone()))
        .children(
            choice
                .description
                .clone()
                .map(|words| div().text_color(t.color("muted-foreground")).child(words)),
        );
    let key = look.key.map(|key| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .mt(lower)
            .size(px(20.0))
            .rounded(t.radius("md"))
            .border_1()
            .border_color(t.color("input"))
            .bg(t.color("background"))
            .code_role(t, TextRole::TwoXs)
            .font_family(t.mono(t.weight(Weight::Medium)))
            .text_color(t.color("muted-foreground"))
            .child(key.to_string())
    });
    let hover = t.color("hover");
    let state = state.clone();
    let radius = t.radius("control");
    let row = row()
        .id(id)
        .role(if look.radios { Role::RadioButton } else { Role::CheckBox })
        .aria_label(choice.label.clone())
        .aria_toggled(look.on.into())
        .when_some(choice.description.clone(), |el, words| el.aria_description(words))
        .when(look.radios, |el| {
            el.aria_position_in_set(nth + 1).aria_size_of_set(count)
        })
        .relative()
        .items_start()
        .w_full()
        .min_w_0()
        .min_h(px(44.0))
        .gap(t.px(10.0))
        .px(t.px(12.0))
        .py(t.px(10.0))
        .rounded(radius)
        .border_1()
        .border_color(edge)
        .when_some(ground, |el, ground| el.bg(ground))
        .text_role(t, TextRole::Sm)
        .line_height(line)
        .child(mark.mt(lower))
        .child(words)
        .children(key)
        .child(probe(choice.label.clone()));
    let row = match look.shut {
        true => row.opacity(t.number("disabled-opacity")).cursor_not_allowed(),
        false => row
            .track_focus(&look.focus.handle.clone().tab_stop(look.stop))
            .cursor_pointer()
            .when(!look.on, |el| el.hover(|el| el.bg(hover)))
            .when(look.focus.visible, |el| {
                el.child(ring(focus_outline(t), radius, px(1.0)))
            })
            .on_click(move |_, window, cx| state.update(cx, |state, cx| state.choose(nth, window, cx))),
    };
    let (shut, key) = (look.shut, look.key);
    noted(row, move |node| {
        if shut {
            node.set_disabled();
        }
        if let Some(key) = key {
            node.set_keyboard_shortcut(key.to_string());
        }
    })
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::{Render, TestAppContext};

    use super::*;

    struct Page(Entity<QuestionnaireState>);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(Questionnaire::new(&self.0))
        }
    }

    fn names(window: &mut Window, cx: &mut App) -> Vec<(String, String)> {
        window.draw(cx).clear(cx);
        let tree = window.debug_a11y_tree_json().expect("the tree is on");
        let tree: serde_json::Value = serde_json::from_str(&tree).expect("it is JSON");
        let nodes = tree["nodes"].as_object().expect("it has nodes").values();
        let words = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_owned();
        nodes
            .map(|node| (words(&node["aria"]["role"]), words(&node["aria"]["label"])))
            .collect()
    }

    #[gpui::test]
    fn a_screen_reader_finds_the_question_and_its_answers(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (page, cx) = cx.add_window_view(|window, cx| {
            let one = Question::new("action", "What should happen to import-orders?")
                .choices([QuestionChoice::new("rerun", "Rerun it now")]);
            let more = Question::new("notify", "Who hears when it fails again?")
                .choices([QuestionChoice::new("email", "Email")])
                .multiple()
                .typed("A person");
            Page(cx.new(|cx| QuestionnaireState::new([one, more], window, cx)))
        });
        cx.simulate_accessibility_activation();
        let has = |all: &[(String, String)], role: &str, name: &str| {
            let found = all.iter().any(|(a, b)| a == role && b == name);
            assert!(found, "no {role} named {name} among {all:?}");
        };
        let all = cx.update(names);
        has(&all, "RadioGroup", "What should happen to import-orders?");
        has(&all, "RadioButton", "Rerun it now");
        has(&all, "ProgressIndicator", "Step 1 of 2");
        let state = page.read_with(cx, |page, _| page.0.clone());
        cx.update(|window, cx| state.update(cx, |state, cx| state.go(1, window, cx)));
        let all = cx.update(names);
        has(&all, "Group", "Who hears when it fails again?");
        has(&all, "CheckBox", "Email");
        has(&all, "TextInput", "Who hears when it fails again?");
        has(&all, "Button", "Previous");
    }
}
