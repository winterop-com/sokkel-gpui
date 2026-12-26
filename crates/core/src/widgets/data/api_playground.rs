//! API playground (sokkel-ui `ApiPlayground`): sends one request to a server and shows exactly what the server answers.

use std::fmt::Write as _;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, Focusable as _, KeyDownEvent, MouseButton, Role,
    SharedString, Subscription, Task, Window, div, prelude::*, px,
};
use gpui_base::input::{Enter, Escape};
use serde::{Deserialize, Serialize};

use super::{Badge, BadgeVariant, Chip, ChipTone, Example, ExampleGroup, ExampleList, press};
use crate::widgets::menu::Highlight;
use crate::{
    Align, Button, CodeBlock, CodeEditor, CodeEditorEvent, CodeEditorState, CodeLanguage, ControlSize, CopyButton,
    Fielded, FoldingRail, IconButton, InputEvent, InputState, Place, Section, Select, SelectOption, Side, TextExt,
    TextField, TextRole, Weight, attach, col, focus, focus_outline, icons, phrase, popup_surface, probe, ring, row,
    spinner, tokens, word,
};

/// A query parameter, as the user types it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiParam {
    pub name: SharedString,
    pub value: SharedString,
}

impl ApiParam {
    pub fn new(name: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

/// One request: its path below the base of the server, and a body for a method that sends one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiRequest {
    pub method: SharedString,
    pub path: SharedString,
    pub params: Vec<ApiParam>,
    pub body: Option<SharedString>,
}

impl ApiRequest {
    pub fn new(method: impl Into<SharedString>, path: impl Into<SharedString>) -> Self {
        Self {
            method: method.into(),
            path: path.into(),
            params: Vec::new(),
            body: None,
        }
    }

    pub fn get(path: impl Into<SharedString>) -> Self {
        Self::new("GET", path)
    }

    pub fn param(mut self, name: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.params.push(ApiParam::new(name, value));
        self
    }

    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }

    fn sends_body(&self) -> bool {
        self.method != "GET"
    }

    /// The path with its parameters as a query, with each name and value encoded. It always starts with `/`, so after a
    /// base it stays below the base: `@host/x` cannot name another host.
    pub fn target(&self) -> String {
        let mut target = match self.path.starts_with('/') {
            true => self.path.to_string(),
            false => format!("/{}", self.path),
        };
        for param in self.params.iter().filter(|param| !param.name.trim().is_empty()) {
            target.push(if target.contains('?') { '&' } else { '?' });
            encode(param.name.trim(), &mut target);
            target.push('=');
            encode(&param.value, &mut target);
        }
        target
    }

    /// The full address of the request.
    pub fn address(&self, base: &str) -> String {
        format!("{}{}", base.trim_end_matches('/'), self.target())
    }

    /// The request as a curl command, with the headers of every request, and with its body as written.
    pub fn curl(&self, base: &str, headers: &[(SharedString, SharedString)]) -> String {
        // a method that is no plain word is quoted too, so it cannot run as a second command
        let method = match !self.method.is_empty() && self.method.chars().all(|c| c.is_ascii_alphabetic()) {
            true => self.method.to_string(),
            false => quoted(&self.method),
        };
        let mut line = format!("curl -X {method} {}", quoted(&self.address(base)));
        for (name, value) in headers {
            line += &format!(" -H {}", quoted(&format!("{name}: {value}")));
        }
        if let Some(body) = self
            .body
            .as_ref()
            .filter(|body| self.sends_body() && !body.trim().is_empty())
        {
            line += &format!(" --data-raw {}", quoted(body));
        }
        line
    }
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Adds `text` as a query's name or value: every byte but the unreserved ones as `%XX`.
fn encode(text: &str, to: &mut String) {
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => to.push(byte.into()),
            b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => to.push(byte.into()),
            _ => {
                write!(to, "%{byte:02X}").ok();
            }
        }
    }
}

/// The answer of a server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiAnswer {
    pub status: u16,
    /// The status in words, such as `Not Found`.
    pub words: SharedString,
    /// The time from the start of the request to the end of the answer.
    pub took: Duration,
    pub body: SharedString,
}

/// A sent request and its result: the answer, or why there was no answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiSent {
    pub request: ApiRequest,
    pub answer: Result<ApiAnswer, SharedString>,
}

/// A request that the server gives as a start. It fills the builder, and is never sent automatically.
#[derive(Clone, Debug)]
pub struct ApiPreset {
    id: SharedString,
    request: ApiRequest,
    description: Option<SharedString>,
}

impl ApiPreset {
    pub fn new(id: impl Into<SharedString>, request: ApiRequest) -> Self {
        Self {
            id: id.into(),
            request,
            description: None,
        }
    }

    /// What the request asks for, in a sentence.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }
}

/// Presets below a heading, such as the read requests of the server.
#[derive(Clone, Debug)]
pub struct ApiPresetGroup {
    title: SharedString,
    note: Option<SharedString>,
    presets: Vec<ApiPreset>,
}

impl ApiPresetGroup {
    pub fn new(title: impl Into<SharedString>, presets: impl IntoIterator<Item = ApiPreset>) -> Self {
        Self {
            title: title.into(),
            note: None,
            presets: presets.into_iter().collect(),
        }
    }

    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }
}

/// A parameter that a path accepts.
#[derive(Clone, Debug)]
pub struct ApiParamHint {
    name: SharedString,
    description: Option<SharedString>,
}

impl ApiParamHint {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            description: None,
        }
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }
}

type Send = Rc<dyn Fn(&ApiRequest, &mut Window, &mut App) -> Task<Result<ApiAnswer, SharedString>>>;
type OnSent = Rc<dyn Fn(&ApiSent, &mut Window, &mut App)>;

/// The request that the user builds. The app makes this state one time and keeps it.
pub struct ApiPlaygroundState {
    method: SharedString,
    path: Entity<InputState>,
    params: Vec<(Entity<InputState>, Entity<InputState>)>,
    body: Entity<CodeEditorState>,
    /// The preset the builder was filled from, until the request is changed.
    preset: Option<SharedString>,
    sent: Option<ApiSent>,
    flight: Option<Task<()>>,
    send: Option<Send>,
    on_sent: Option<OnSent>,
}

impl ApiPlaygroundState {
    pub fn new(request: &ApiRequest, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let body = cx.new(|cx| CodeEditorState::new(request.body.clone().unwrap_or_default(), window, cx));
        cx.subscribe(&body, |state, _, event, cx| {
            if matches!(event, CodeEditorEvent::Change) {
                state.changed(cx);
            }
        })
        .detach();
        let path = Self::line(&request.path, window, cx);
        let params = Self::lines(&request.params, window, cx);
        Self {
            method: request.method.clone(),
            path,
            params,
            body,
            preset: None,
            sent: None,
            flight: None,
            send: None,
            on_sent: None,
        }
    }

    fn line(text: &SharedString, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let text = text.clone();
        let line = cx.new(|cx| InputState::new(window, cx).default_value(text));
        cx.subscribe_in(&line, window, |state, _, event, window, cx| match event {
            InputEvent::Change => state.changed(cx),
            InputEvent::PressEnter { .. } => state.go(window, cx),
            _ => {}
        })
        .detach();
        line
    }

    fn lines(
        params: &[ApiParam],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(Entity<InputState>, Entity<InputState>)> {
        let mut line = |text| Self::line(text, window, cx);
        params
            .iter()
            .map(|param| (line(&param.name), line(&param.value)))
            .collect()
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.preset = None;
        cx.notify();
    }

    /// The request as a send would give it now. A GET has no body.
    pub fn request(&self, cx: &App) -> ApiRequest {
        let params = self.params.iter().map(|(name, value)| ApiParam {
            name: name.read(cx).value(),
            value: value.read(cx).value(),
        });
        let request = ApiRequest {
            method: self.method.clone(),
            path: self.path.read(cx).value(),
            params: params.collect(),
            body: None,
        };
        let body = request.sends_body().then(|| self.body.read(cx).text(cx));
        ApiRequest { body, ..request }
    }

    /// Puts a request in the builder. It does not send the request.
    pub fn fill(&mut self, request: &ApiRequest, window: &mut Window, cx: &mut Context<Self>) {
        self.method = request.method.clone();
        self.path
            .update(cx, |path, cx| path.set_value(request.path.clone(), window, cx));
        self.params = Self::lines(&request.params, window, cx);
        let body = request.body.clone().unwrap_or_default();
        self.body.update(cx, |state, cx| state.set_text(body, window, cx));
        self.preset = None;
        cx.notify();
    }

    fn add(&mut self, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let empty = self
            .params
            .iter()
            .find(|(name, value)| name.read(cx).value().trim().is_empty() && value.read(cx).value().is_empty());
        match empty.filter(|_| !name.is_empty()).cloned() {
            Some((line, value)) => {
                line.update(cx, |line, cx| line.set_value(name, window, cx));
                value.update(cx, |value, cx| value.focus(window, cx));
            }
            None => {
                let named = !name.is_empty();
                let line = Self::line(&name, window, cx);
                let value = Self::line(&SharedString::default(), window, cx);
                let first = if named { &value } else { &line };
                first.update(cx, |first, cx| first.focus(window, cx));
                self.params.push((line, value));
            }
        }
        self.changed(cx);
    }

    fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let request = self.request(cx);
        let Some(send) = self.send.clone().filter(|_| self.flight.is_none()) else {
            return;
        };
        if request.path.trim().is_empty() {
            return;
        }
        let answer = send(&request, window, cx);
        self.flight = Some(cx.spawn_in(window, async move |state, cx| {
            let answer = answer.await;
            state
                .update_in(cx, |state, window, cx| {
                    let sent = ApiSent { request, answer };
                    state.flight = None;
                    state.sent = Some(sent.clone());
                    cx.notify();
                    if let Some(on_sent) = state.on_sent.clone() {
                        window.defer(cx, move |window, cx| on_sent(&sent, window, cx));
                    }
                })
                .ok();
        }));
        cx.notify();
    }
}

/// A parameter's name being typed, and the names offered for it.
struct Naming {
    line: Entity<InputState>,
    open: bool,
    marked: Highlight,
    _typed: Subscription,
}

impl Naming {
    fn new(line: Entity<InputState>, cx: &mut Context<Self>) -> Self {
        let typed = cx.subscribe(&line, |this, _, event, cx| match event {
            InputEvent::Change => this.show(true, cx),
            InputEvent::Blur => this.show(false, cx),
            _ => {}
        });
        Self {
            line,
            open: false,
            marked: Highlight::default(),
            _typed: typed,
        }
    }

    fn show(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        self.marked = Highlight::default();
        cx.notify();
    }

    fn take(&mut self, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.line.update(cx, |line, cx| line.set_value(name, window, cx));
        self.show(false, cx);
    }
}

/// The names that hold what is typed, in any case.
fn completing(hints: &[ApiParamHint], typed: &str) -> Vec<ApiParamHint> {
    let typed = typed.trim().to_lowercase();
    let holds = |hint: &&ApiParamHint| hint.name.to_lowercase().contains(&typed);
    hints.iter().filter(holds).cloned().collect()
}

/// Lists the names the path answers to under a parameter's own while it is typed.
fn completed(
    field: TextField,
    line: &Entity<InputState>,
    hints: &[ApiParamHint],
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let id = ElementId::from(("naming", line.entity_id()));
    let naming = window.use_keyed_state(id, cx, |_, cx| Naming::new(line.clone(), cx));
    let open = naming.read(cx).open && line.focus_handle(cx).is_focused(window);
    let offered = if open {
        completing(hints, &line.read(cx).value())
    } else {
        Vec::new()
    };
    let marked = naming.read(cx).marked.at.filter(|at| *at < offered.len());
    let mut field = attach(field).place(Place::new(Side::Bottom, Align::Start).gap(px(4.0)));
    let (count, picked) = (offered.len(), marked.map(|at| offered[at].name.clone()));
    if count > 0 {
        let naming = naming.clone();
        field = field.hangs().popup(move |room, window, cx| {
            let t = tokens(window, cx);
            let rows = offered.into_iter().enumerate().map(|(at, hint)| {
                let on = marked == Some(at);
                let (over, naming, name) = (naming.clone(), naming.clone(), hint.name.clone());
                col()
                    .id(("name", at))
                    .role(Role::ListBoxOption)
                    .aria_label(hint.name.clone())
                    .aria_selected(on)
                    .relative()
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(t.length("radius-md"))
                    .cursor_default()
                    .when(on, |el| {
                        el.bg(t.color("accent")).text_color(t.color("accent-foreground"))
                    })
                    .on_mouse_move(move |_, _, cx| {
                        if !on {
                            over.update(cx, |naming, cx| {
                                naming.marked = Highlight::standing(Some(at));
                                cx.notify();
                            });
                        }
                    })
                    // at the press, before the name is left
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        naming.update(cx, |naming, cx| naming.take(name.clone(), window, cx));
                    })
                    .child(probe(hint.name.clone()))
                    .child(div().code_role(&t, TextRole::Body).child(hint.name))
                    .children(hint.description.map(|words| {
                        div()
                            .text_role(&t, TextRole::Help)
                            .text_color(t.color("muted-foreground"))
                            .child(words)
                    }))
            });
            popup_surface(&t)
                .id("names")
                .role(Role::ListBox)
                .aria_label(word(cx, "apiPlayground.answers"))
                .w(room.trigger.size.width)
                .p(px(4.0))
                .occlude()
                .children(rows.collect::<Vec<_>>())
        });
    }
    let (step, enter, escape) = (naming.clone(), naming.clone(), naming);
    div()
        .relative()
        .w_full()
        .min_w_0()
        .when(count > 0, |el| {
            el.on_key_down(move |event: &KeyDownEvent, _, cx| {
                let way = event.keystroke.key.as_str();
                if matches!(way, "down" | "up") {
                    cx.stop_propagation();
                    step.update(cx, |naming, cx| {
                        naming.marked.step(way == "down", &vec![true; count]);
                        cx.notify();
                    });
                }
            })
            .capture_action(move |_: &Escape, _, cx| {
                cx.stop_propagation();
                escape.update(cx, |naming, cx| naming.show(false, cx));
            })
            .when_some(picked, |el, name| {
                el.capture_action(move |_: &Enter, window, cx| {
                    cx.stop_propagation();
                    enter.update(cx, |naming, cx| naming.take(name.clone(), window, cx));
                })
            })
        })
        .child(field)
}

/// A builder for requests, and their answers. The app sends the request, and gives back the status, the time and the
/// body. Thus a fake backend and a real server both work. The server's own requests are beside the builder, in a rail
/// that folds.
#[derive(IntoElement)]
pub struct ApiPlayground {
    state: Entity<ApiPlaygroundState>,
    base: SharedString,
    send: Send,
    methods: Vec<SharedString>,
    presets: Vec<ApiPresetGroup>,
    rail: Option<Box<dyn FnOnce(FoldingRail) -> FoldingRail>>,
    hints: Option<Rc<dyn Fn(&str) -> Vec<ApiParamHint>>>,
    headers: Vec<(SharedString, SharedString)>,
    note: Option<SharedString>,
    actions: Vec<AnyElement>,
    history: Vec<ApiSent>,
    on_sent: Option<OnSent>,
}

impl ApiPlayground {
    /// `base` is the address above the paths.
    pub fn new(
        state: &Entity<ApiPlaygroundState>,
        base: impl Into<SharedString>,
        send: impl Fn(&ApiRequest, &mut Window, &mut App) -> Task<Result<ApiAnswer, SharedString>> + 'static,
    ) -> Self {
        Self {
            state: state.clone(),
            base: base.into(),
            send: Rc::new(send),
            methods: vec!["GET".into(), "POST".into()],
            presets: Vec::new(),
            rail: None,
            hints: None,
            headers: Vec::new(),
            note: None,
            actions: Vec::new(),
            history: Vec::new(),
            on_sent: None,
        }
    }

    /// The methods that the user can choose. The default is GET and POST. Every method except GET sends a body.
    pub fn methods(mut self, methods: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.methods = methods.into_iter().map(Into::into).collect();
        self
    }

    pub fn presets(mut self, groups: impl IntoIterator<Item = ApiPresetGroup>) -> Self {
        self.presets = groups.into_iter().collect();
        self
    }

    /// Changes the rail of the presets: its width and whether it is folded, if the app controls them.
    pub fn rail(mut self, dress: impl FnOnce(FoldingRail) -> FoldingRail + 'static) -> Self {
        self.rail = Some(Box::new(dress));
        self
    }

    /// The parameters that a path accepts, shown as chips. A press on a chip adds the parameter.
    pub fn param_hints(mut self, hints: impl Fn(&str) -> Vec<ApiParamHint> + 'static) -> Self {
        self.hints = Some(Rc::new(hints));
        self
    }

    /// A header of every request. The curl command includes it.
    pub fn header(mut self, name: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// A sentence below the path, such as what every request includes.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }

    /// A button after the one that copies the request.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The earlier requests, with the newest first. The app keeps them.
    pub fn history(mut self, sent: impl IntoIterator<Item = ApiSent>) -> Self {
        self.history = sent.into_iter().collect();
        self
    }

    pub fn on_sent(mut self, sent: impl Fn(&ApiSent, &mut Window, &mut App) + 'static) -> Self {
        self.on_sent = Some(Rc::new(sent));
        self
    }
}

impl RenderOnce for ApiPlayground {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.state.update(cx, |state, _| {
            state.send = Some(self.send.clone());
            state.on_sent = self.on_sent.take();
        });
        let state = self.state.clone();
        let presets = std::mem::take(&mut self.presets);
        let rail = self.rail.take();
        let builder = col()
            .w_full()
            .min_w_0()
            .gap(tokens(window, cx).density("page-gap"))
            .child(self.request(window, cx))
            .child(self.answer(window, cx))
            .children(self.sent(window, cx));
        if presets.is_empty() {
            return builder.into_any_element();
        }
        let groups = presets.iter().map(|group| {
            let examples = group.presets.iter().map(|preset| {
                let one = Example::new(preset.id.clone()).code(format!(
                    "{} {}",
                    preset.request.method,
                    preset.request.target()
                ));
                match &preset.description {
                    Some(words) => one.description(words.clone()),
                    None => one,
                }
            });
            let one = ExampleGroup::new(group.title.clone(), examples);
            match &group.note {
                Some(note) => one.note(note.clone()),
                None => one,
            }
        });
        let list = ExampleList::new("presets", groups.collect::<Vec<_>>())
            .chosen(state.read(cx).preset.clone())
            .on_select(move |id, window, cx| {
                let preset = presets
                    .iter()
                    .flat_map(|group| &group.presets)
                    .find(|one| one.id == *id);
                if let Some(preset) = preset {
                    state.update(cx, |state, cx| {
                        state.fill(&preset.request, window, cx);
                        state.preset = Some(preset.id.clone());
                    });
                }
            });
        let folding = FoldingRail::new(("presets", self.state.entity_id()), word(cx, "apiPlayground.presets"))
            .words(
                word(cx, "apiPlayground.fold"),
                word(cx, "apiPlayground.unfold"),
                word(cx, "apiPlayground.resize"),
            )
            .rail(list)
            .child(builder);
        match rail {
            Some(dress) => dress(folding),
            None => folding,
        }
        .into_any_element()
    }
}

impl ApiPlayground {
    fn request(&mut self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let state = self.state.clone();
        let request = state.read(cx).request(cx);
        let busy = state.read(cx).flight.is_some();
        let methods = self.methods.iter().map(|m| SelectOption::new(m.clone(), m.clone()));
        let on_method = state.clone();
        let method = Select::new("method", word(cx, "apiPlayground.method"), methods.collect::<Vec<_>>())
            .value(request.method.clone())
            .mono()
            .full()
            .on_change(move |method, _, cx| {
                on_method.update(cx, |state, cx| {
                    state.method = method.clone();
                    state.changed(cx);
                })
            });
        let method = crate::ControlField::new("method-field", word(cx, "apiPlayground.method"), method);
        let (path, body) = (state.read(cx).path.clone(), state.read(cx).body.clone());
        let send = state.clone();
        let line = div()
            .flex()
            .flex_wrap()
            .items_end()
            .min_w_0()
            .gap(px(8.0))
            .child(div().flex_none().w(px(112.0)).child(method))
            .child(
                div()
                    .flex_grow_1()
                    .flex_shrink_1()
                    .flex_basis(px(192.0))
                    .min_w(px(192.0))
                    .child(TextField::new(&path, word(cx, "apiPlayground.path")).mono()),
            )
            .child(
                Button::new(
                    "send",
                    word(
                        cx,
                        if busy {
                            "apiPlayground.sending"
                        } else {
                            "apiPlayground.send"
                        },
                    ),
                )
                .size(ControlSize::Md)
                .icon(icons::SEND)
                .busy(busy)
                .disabled(request.path.trim().is_empty())
                .on_click(move |_, window, cx| send.update(cx, |state, cx| state.go(window, cx))),
            );
        let help = |words: SharedString| div().text_role(&t, TextRole::Help).text_color(muted).child(words);
        let curl = CopyButton::new("curl", request.curl(&self.base, &self.headers))
            .words(word(cx, "apiPlayground.copyCurl"), word(cx, "apiPlayground.copied"))
            .labeled(icons::SQUARE_TERMINAL);
        let address = request.address(&self.base);
        Section::new("request", word(cx, "apiPlayground.request")).child(
            col()
                .min_w_0()
                .gap(px(16.0))
                .child(line)
                .children(self.note.take().map(help))
                .child(self.params(&request, window, cx))
                .when(request.sends_body(), |el| {
                    let label = word(cx, "apiPlayground.body");
                    el.child(
                        col()
                            .min_w_0()
                            .gap(px(6.0))
                            .child(div().text_role(&t, TextRole::Label).child(label.clone()))
                            .child(CodeEditor::new(&body, label).language(CodeLanguage::Json)),
                    )
                })
                .child(
                    row()
                        .flex_wrap()
                        .min_w_0()
                        .gap(px(8.0))
                        .child(curl)
                        .children(std::mem::take(&mut self.actions))
                        .child(
                            div()
                                .min_w_0()
                                .code_role(&t, TextRole::Xs)
                                .text_color(muted)
                                .child(address),
                        ),
                ),
        )
    }

    fn params(&self, request: &ApiRequest, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let state = self.state.clone();
        let path = request.path.split('?').next().unwrap_or_default();
        let hints = self.hints.as_ref().map(|hints| hints(path)).unwrap_or_default();
        let chips = hints.iter().cloned().enumerate().map(|(n, hint)| {
            let (state, name) = (state.clone(), hint.name.clone());
            let chip = Chip::new(("hint", n), hint.name)
                .mono()
                .tone(ChipTone::Outline)
                .on_click(move |_, window, cx| {
                    state.update(cx, |state, cx| state.add(name.clone(), window, cx));
                });
            match hint.description {
                Some(words) => chip.title(words),
                None => chip,
            }
        });
        let chips: Vec<_> = chips.collect();
        let lines = state.read(cx).params.clone();
        let lines = lines.into_iter().enumerate().map(|(n, (name, value))| {
            let state = state.clone();
            let said = name.read(cx).value();
            let said: &str = if said.is_empty() { "undefined" } else { &said };
            let remove = phrase(cx, "apiPlayground.removeParam", &[("name", said.into())]);
            let field = |line: &Entity<InputState>, label: &str| {
                let label = word(cx, label);
                TextField::new(line, label.clone())
                    .placeholder(label)
                    .hide_label()
                    .mono()
            };
            let (named, valued) = (
                field(&name, "apiPlayground.paramName"),
                field(&value, "apiPlayground.paramValue"),
            );
            let named = completed(named, &name, &hints, window, cx);
            row()
                .min_w_0()
                .gap(px(8.0))
                .child(div().flex_1().min_w_0().child(named))
                .child(div().flex_1().min_w_0().child(valued))
                .child(
                    IconButton::new(("remove", n), icons::X, remove).on_click(move |_, _, cx| {
                        state.update(cx, |state, cx| {
                            state.params.remove(n);
                            state.changed(cx);
                        })
                    }),
                )
        });
        let lines: Vec<_> = lines.collect();
        col()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_role(&t, TextRole::Label)
                    .child(word(cx, "apiPlayground.params")),
            )
            .when(!chips.is_empty(), |el| {
                el.child(
                    row()
                        .flex_wrap()
                        .min_w_0()
                        .gap(px(6.0))
                        .text_role(&t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .child(word(cx, "apiPlayground.answers"))
                        .children(chips),
                )
            })
            .children(lines)
            .child(
                row().child(
                    Button::new("add", word(cx, "apiPlayground.addParam"))
                        .outline()
                        .size(ControlSize::Sm)
                        .icon(icons::PLUS)
                        .on_click(move |_, window, cx| {
                            state.update(cx, |state, cx| state.add(SharedString::default(), window, cx));
                        }),
                ),
            )
    }

    fn answer(&self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let (busy, sent) = {
            let state = self.state.read(cx);
            (state.flight.is_some(), state.sent.clone())
        };
        let help = |words: SharedString, ink| div().text_role(&t, TextRole::Help).text_color(ink).child(words);
        let mut section = Section::new("answer", word(cx, "apiPlayground.answer"));
        if let Some(Ok(answer)) = sent.as_ref().map(|sent| &sent.answer) {
            section = section.meta(took(answer, cx));
        }
        let content = match sent {
            _ if busy => row()
                .id("sending")
                .role(Role::Status)
                .gap(px(8.0))
                .child(spinner("busy", px(16.0)))
                .child(help(word(cx, "apiPlayground.sending"), muted))
                .into_any_element(),
            None => help(word(cx, "apiPlayground.nothingSent"), muted).into_any_element(),
            Some(ApiSent { answer: Err(why), .. }) => {
                let words = format!("{} {why}", word(cx, "apiPlayground.noAnswer"));
                help(words.into(), t.color("critical-ink")).into_any_element()
            }
            Some(ApiSent {
                request,
                answer: Ok(answer),
            }) => {
                let good = answer.status < 400;
                let status = Badge::new("status", format!("{} {}", answer.status, answer.words)).variant(match good {
                    true => BadgeVariant::Secondary,
                    false => BadgeVariant::Destructive,
                });
                let (body, language) = match answer.body.is_empty() {
                    true => (word(cx, "apiPlayground.emptyBody"), CodeLanguage::Text),
                    false => (answer.body, CodeLanguage::Json),
                };
                col()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(
                        row().min_w_0().gap(px(8.0)).child(status).child(
                            div()
                                .min_w_0()
                                .truncate()
                                .code_role(&t, TextRole::Xs)
                                .text_color(muted)
                                .child(format!("{} {}", request.method, request.target())),
                        ),
                    )
                    .child(CodeBlock::new("body", body).language(language).max_height(384.0))
                    .into_any_element()
            }
        };
        section.child(content)
    }

    fn sent(&self, window: &mut Window, cx: &mut App) -> Option<impl IntoElement + use<>> {
        if self.history.is_empty() {
            return None;
        }
        let t = tokens(window, cx);
        let (hover, radius) = (t.color("hover"), t.radius("control"));
        let mut rows = Vec::new();
        for (n, one) in self.history.iter().enumerate() {
            let target = one.request.target();
            let bad = one.answer.as_ref().map_or(true, |answer| answer.status >= 400);
            let came: SharedString = match &one.answer {
                Ok(answer) => answer.status.to_string().into(),
                Err(_) => word(cx, "apiPlayground.noAnswer"),
            };
            let own = focus((ElementId::from("sent"), n.to_string()), window, cx);
            let (state, request) = (self.state.clone(), one.request.clone());
            let click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                state.update(cx, |state, cx| state.fill(&request, window, cx));
            };
            let line = row()
                .relative()
                .min_w_0()
                .gap(px(12.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(radius)
                .code_role(&t, TextRole::Xs)
                .hover(|el| el.bg(hover))
                .child(
                    div()
                        .flex_none()
                        .w(px(48.0))
                        .font_family(t.mono(t.weight(Weight::Medium)))
                        .child(one.request.method.clone()),
                )
                .child(div().flex_1().min_w_0().truncate().child(target.clone()))
                .child(
                    div()
                        .flex_none()
                        .text_color(t.color(if bad { "critical-ink" } else { "muted-foreground" }))
                        .child(came.clone()),
                );
            let name = format!("{} {target}, {came}", one.request.method);
            rows.push(
                press(line, ("sent", n), Role::Button, name, &own, Rc::new(click))
                    .when(own.visible, |el| el.child(ring(focus_outline(&t), radius, px(0.0)))),
            );
        }
        let section = Section::new("history", word(cx, "apiPlayground.history"))
            .meta(self.history.len().to_string())
            .description(word(cx, "apiPlayground.historyNote"));
        Some(section.child(col().min_w_0().children(rows)))
    }
}

fn took(answer: &ApiAnswer, cx: &App) -> SharedString {
    let ms = (answer.took.as_secs_f64() * 1000.0).round();
    phrase(cx, "apiPlayground.took", &[("ms", ms.into())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_is_encoded_and_a_nameless_parameter_left_out() {
        let request = ApiRequest::get("forms")
            .param("q", "a b&c")
            .param(" ", "lost")
            .param("side", "rød");
        assert_eq!(request.target(), "/forms?q=a%20b%26c&side=r%C3%B8d");
        assert_eq!(
            ApiRequest::get("/forms?page=2").param("count", "5").target(),
            "/forms?page=2&count=5"
        );
    }

    #[test]
    fn a_name_is_offered_for_any_part_of_it() {
        let hints = ["count", "page", "Order"].map(ApiParamHint::new);
        let names = |typed| {
            completing(&hints, typed)
                .iter()
                .map(|hint| hint.name.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("o"), ["count", "Order"]);
        assert_eq!(names(" PAGE"), ["page"]);
        assert!(names("x").is_empty());
    }

    #[test]
    fn a_path_stays_under_its_base() {
        let base = "https://records.example.org/api//";
        assert_eq!(
            ApiRequest::get("@other.example.org/x").address(base),
            "https://records.example.org/api/@other.example.org/x"
        );
    }

    #[test]
    fn a_curl_line_runs_one_command() {
        let headers = [("Accept".into(), "application/json".into())];
        let request = ApiRequest::new("POST", "/responses").body("{\"by\": \"ada's\"}");
        assert_eq!(
            request.curl("https://records.example.org", &headers),
            "curl -X POST 'https://records.example.org/responses' -H 'Accept: application/json' \
             --data-raw '{\"by\": \"ada'\\''s\"}'"
        );
        let request = ApiRequest::new("GET; rm x", "/");
        assert!(
            request
                .curl("https://a.example.org", &[])
                .starts_with("curl -X 'GET; rm x' ")
        );
        let request = ApiRequest::get("/").body("x");
        assert!(!request.curl("https://a.example.org", &[]).contains("--data-raw"));
    }
}
