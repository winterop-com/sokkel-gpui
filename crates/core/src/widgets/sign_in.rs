//! Sign in (sokkel-ui `SignIn`): the first screen of an app, in two panes, with the brand beside the form. On a phone,
//! the brand is a bar above the form.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, KeyDownEvent, Pixels, Role,
    SharedString, Task, Window, container_query, div, prelude::*, px,
};

use super::frame::{drags_window, window_strip};
use crate::parts::in_text;
use crate::{
    Button, CheckboxField, ControlSize, Fielded as _, Icon, IconButton, InputEvent, InputState, IssuePlacement,
    Problem, ResizeEdge, TextExt, TextField, TextRole, Tokens, col, desktop, focus_outline, icons, in_the_dark,
    parts::pressable, probe, ring, row, scroll_area, spinner, spoken, tokens, word,
};

/// Narrower than this, the brand is a bar over the form.
const PANES: f32 = 768.0;
/// The narrowest the brand is drawn, and the room the form keeps beside it.
const BRAND: Pixels = px(320.0);
const FORM: Pixels = px(480.0);
/// The pause in typing after which an address is looked up.
const PAUSE: Duration = Duration::from_millis(400);

/// How the user signs in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SignInMethod {
    #[default]
    Password,
    Token,
}

/// The kind of the first credential. The app gets it as [`SignInValues::user`] for each kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SignInIdentifier {
    #[default]
    Username,
    /// An email address. If the text is not an address, the form does not send it, and shows this below the field.
    Email,
}

/// How the form gets the server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SignInServer {
    /// The user types its address.
    #[default]
    Typed,
    /// The app looks for a server itself. The form sends nothing until the app finds one.
    Looking,
    /// The app found a server. A link shows the field for a different one.
    Found,
}

/// The answer of a server to a request at its address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInAnswer {
    Asking,
    /// The server answered, with its version if it gave one.
    Answered(Option<SharedString>),
    Silent,
}

/// The typed values, in the form that the app gets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignInValues {
    pub server: SharedString,
    pub user: SharedString,
    pub password: SharedString,
    pub token: SharedString,
    pub remember: bool,
}

impl SignInValues {
    /// The username to save for the next visit after a successful sign-in. [`SignInState::recall`] fills it in again.
    /// It is `None` if the user did not ask for this.
    pub fn kept_user(&self) -> Option<SharedString> {
        let user = self.user.trim();
        (self.remember && !user.is_empty()).then(|| user.to_owned().into())
    }
}

/// The fields of the form. The app makes this state one time and keeps it.
pub struct SignInState {
    server: Entity<InputState>,
    user: Entity<InputState>,
    password: Entity<InputState>,
    token: Entity<InputState>,
    remember: bool,
    shown: bool,
    opened: bool,
    refused: Option<SharedString>,
    /// What was sent as an email address is none.
    wrong: bool,
    /// Another server than the one found is asked for.
    another: bool,
    /// The address as typing last paused, and as it was last told.
    address: SharedString,
    told: SharedString,
    pause: Option<Task<()>>,
}

impl SignInState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut field = |secret: bool| {
            let input = cx.new(|cx| InputState::new(window, cx).masked(secret));
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
            input
        };
        let (server, user) = (field(false), field(false));
        let (password, token) = (field(true), field(true));
        cx.subscribe(&user, |state, _, event, _| {
            if matches!(event, InputEvent::Change) {
                state.wrong = false;
            }
        })
        .detach();
        cx.subscribe(&server, |state, server, event, cx| {
            if matches!(event, InputEvent::Change) {
                let typed = server.read(cx).value();
                state.pause = Some(cx.spawn(async move |state, cx| {
                    cx.background_executor().timer(PAUSE).await;
                    let settled = state.update(cx, |state, cx| {
                        state.address = typed;
                        cx.notify();
                    });
                    settled.ok();
                }));
            }
        })
        .detach();
        Self {
            server,
            user,
            password,
            token,
            remember: false,
            shown: false,
            opened: false,
            refused: None,
            wrong: false,
            another: false,
            address: SharedString::default(),
            told: SharedString::default(),
            pause: None,
        }
    }

    pub fn values(&self, cx: &App) -> SignInValues {
        let text = |input: &Entity<InputState>| input.read(cx).value();
        SignInValues {
            server: text(&self.server),
            user: text(&self.user),
            password: text(&self.password),
            token: text(&self.token),
            remember: self.remember,
        }
    }

    /// Fills in the username that was saved at the last visit, and keeps the choice to remember it.
    pub fn recall(&mut self, user: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let user = user.into();
        self.remember = !user.is_empty();
        self.user.update(cx, |input, cx| input.set_value(user, window, cx));
        cx.notify();
    }

    /// Sets the values of the fields.
    pub fn set_values(&mut self, values: SignInValues, window: &mut Window, cx: &mut Context<Self>) {
        self.address = values.server.clone();
        let put = [
            (&self.server, values.server),
            (&self.user, values.user),
            (&self.password, values.password),
            (&self.token, values.token),
        ];
        for (input, value) in put {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.remember = values.remember;
        cx.notify();
    }
}

/// As loose as a browser's own check: a host of one name is an address too.
fn could_be_email(text: &str) -> bool {
    let part = |part: &str| !part.is_empty() && !part.contains(|c: char| c.is_whitespace() || c == '@');
    text.split_once('@')
        .is_some_and(|(name, host)| part(name) && part(host))
}

type Submit = Rc<dyn Fn(&SignInValues, &mut Window, &mut App)>;
type Told<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct SignIn {
    id: ElementId,
    state: Entity<SignInState>,
    name: SharedString,
    mark: Option<Icon>,
    art: Option<AnyElement>,
    facts: Vec<(SharedString, SharedString)>,
    eyebrow: Option<SharedString>,
    description: Option<SharedString>,
    method: SignInMethod,
    identifier: SignInIdentifier,
    server: Option<SignInServer>,
    asks: Option<Told<SharedString>>,
    probe: Option<(SharedString, SignInAnswer)>,
    ready: bool,
    brand: Option<Pixels>,
    sized: Option<Told<Option<Pixels>>>,
    resizable: bool,
    remember: bool,
    error: Option<SharedString>,
    busy: bool,
    alternatives: Vec<Button>,
    footer: Option<AnyElement>,
    submit: Option<Submit>,
}

impl SignIn {
    /// The sign-in screen of the app `name`.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, state: &Entity<SignInState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            name: name.into(),
            mark: None,
            art: None,
            facts: Vec::new(),
            eyebrow: None,
            description: None,
            method: SignInMethod::default(),
            identifier: SignInIdentifier::default(),
            server: None,
            asks: None,
            probe: None,
            ready: true,
            brand: None,
            sized: None,
            resizable: false,
            remember: false,
            error: None,
            busy: false,
            alternatives: Vec::new(),
            footer: None,
            submit: None,
        }
    }

    /// The mark of the app, on a tile in the primary color.
    pub fn mark(mut self, mark: Icon) -> Self {
        self.mark = Some(mark);
        self
    }

    /// The picture above the name of the brand, such as [`crate::FlowLines`]. It does not show on a phone, where there
    /// is no space for it.
    pub fn art(mut self, art: impl IntoElement) -> Self {
        self.art = Some(art.into_any_element());
        self
    }

    /// Facts below the name of the brand, such as the instance and the version. On a phone, the bar shows the first
    /// one.
    pub fn facts<A: Into<SharedString>, B: Into<SharedString>>(
        mut self,
        facts: impl IntoIterator<Item = (A, B)>,
    ) -> Self {
        self.facts = facts
            .into_iter()
            .map(|(name, fact)| (name.into(), fact.into()))
            .collect();
        self
    }

    /// A short line above the title, such as "Welcome to Tidevann".
    pub fn eyebrow(mut self, words: impl Into<SharedString>) -> Self {
        self.eyebrow = Some(words.into());
        self
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    pub fn method(mut self, method: SignInMethod) -> Self {
        self.method = method;
        self
    }

    /// Whether the first credential is a username or an email address.
    pub fn identifier(mut self, identifier: SignInIdentifier) -> Self {
        self.identifier = identifier;
        self
    }

    /// Signs in to a server of the user's own. Its address is above the credentials.
    pub fn server(mut self, server: SignInServer) -> Self {
        self.server = Some(server);
        self
    }

    /// Called with an address when the user stops typing it. The app can then ask the server and give the answer with
    /// [`SignIn::probe`].
    pub fn on_server(mut self, asks: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.asks = Some(Rc::new(asks));
        self
    }

    /// The answer of the server at `address`, shown with the facts of the brand.
    pub fn probe(mut self, address: impl Into<SharedString>, answer: SignInAnswer) -> Self {
        self.probe = Some((address.into(), answer));
        self
    }

    /// Whether the user can send the form when its fields are filled. An example is true only after the server
    /// answered.
    pub fn ready(mut self, ready: bool) -> Self {
        self.ready = ready;
        self
    }

    /// Lets the user drag the line between the panes to set the width of the brand. A double click on it goes back to
    /// half.
    pub fn resizable(mut self) -> Self {
        self.resizable = true;
        self
    }

    /// The width of the brand at the start, such as the one saved at the last visit. The default is half the window.
    /// The form always keeps its space.
    pub fn default_brand_width(mut self, width: impl Into<Option<Pixels>>) -> Self {
        self.brand = width.into();
        self
    }

    /// Called with the new width after a drag, and with `None` when it goes back to half.
    pub fn on_brand_width(mut self, sized: impl Fn(&Option<Pixels>, &mut Window, &mut App) + 'static) -> Self {
        self.sized = Some(Rc::new(sized));
        self
    }

    /// Adds a checkbox to remember the user. The app must save the name: [`SignInValues::kept_user`] is the value to
    /// save.
    pub fn remember(mut self) -> Self {
        self.remember = true;
        self
    }

    /// Why the last try was refused. A new error moves the focus to the password or the token.
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// A try is in progress. The user cannot change the fields.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Other ways to sign in, each as wide as the form.
    pub fn alternatives(mut self, ways: impl IntoIterator<Item = Button>) -> Self {
        self.alternatives.extend(ways);
        self
    }

    /// Content below the form, such as the person to ask for an account.
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    pub fn on_submit(mut self, submit: impl Fn(&SignInValues, &mut Window, &mut App) + 'static) -> Self {
        self.submit = Some(Rc::new(submit));
        self
    }

    /// The fields it asks for, in order.
    fn fields(&self, cx: &App) -> Vec<(&'static str, Icon, Entity<InputState>, bool)> {
        let state = self.state.read(cx);
        let typed = match self.server {
            Some(SignInServer::Typed) => true,
            Some(SignInServer::Found) => state.another,
            _ => false,
        };
        let server = typed.then(|| ("server", icons::GLOBE, state.server.clone(), false));
        let mut fields: Vec<_> = server.into_iter().collect();
        match self.method {
            SignInMethod::Password => {
                let (name, icon) = match self.identifier {
                    SignInIdentifier::Username => ("user", icons::USER),
                    SignInIdentifier::Email => ("email", icons::AT_SIGN),
                };
                fields.push((name, icon, state.user.clone(), false));
                fields.push(("password", icons::LOCK, state.password.clone(), true));
            }
            SignInMethod::Token => fields.push(("token", icons::KEY_ROUND, state.token.clone(), true)),
        }
        fields
    }

    /// The focus goes to the first empty field as the form opens, and to the secret as it is refused.
    fn follow(&self, fields: &[(&'static str, Icon, Entity<InputState>, bool)], window: &mut Window, cx: &mut App) {
        let (opened, refused) = {
            let state = self.state.read(cx);
            (state.opened, state.refused != self.error)
        };
        if opened && !refused {
            return;
        }
        let empty = fields.iter().find(|field| field.2.read(cx).value().is_empty());
        let secret = fields.iter().find(|field| field.3);
        let to = match (&self.error, opened) {
            (Some(_), _) => secret,
            (None, true) => None,
            (None, false) => empty.or(fields.first()),
        };
        let to: Option<(FocusHandle, _)> = to.map(|field| (field.2.focus_handle(cx), field.2.clone()));
        if let Some((focus, input)) = to {
            window.defer(cx, move |window, cx| {
                window.focus(&focus, cx);
                input.update(cx, |input, cx| input.select_all(window, cx));
            });
        }
        let error = self.error.clone();
        self.state.update(cx, |state, _| {
            state.opened = true;
            state.refused = error;
        });
    }

    /// Tells the app an address once it stands, and once only.
    fn ask(&self, window: &mut Window, cx: &mut App) {
        let state = self.state.read(cx);
        if let Some(asks) = self.asks.clone().filter(|_| state.address != state.told) {
            let address = state.address.clone();
            self.state.update(cx, |state, _| state.told = address.clone());
            window.defer(cx, move |window, cx| asks(&address, window, cx));
        }
    }

    /// In the server field's place while the app looks for one or has found one.
    fn found(&self, t: &Tokens, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        match self.server? {
            SignInServer::Looking => Some(
                row()
                    .gap(px(8.0))
                    .text_role(t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child(spinner("look", px(14.0)))
                    .child(spoken("looking", word(cx, "signIn.looking")).around(word(cx, "signIn.looking")))
                    .into_any_element(),
            ),
            SignInServer::Found if !self.state.read(cx).another => {
                let words = word(cx, "signIn.changeServer");
                let (link, focus) = pressable("another", words.clone(), window, cx);
                let state = self.state.clone();
                let link = link
                    .text_role(t, TextRole::Help)
                    .text_color(t.color("primary-ink"))
                    .when(self.busy, |link| link.opacity(t.number("disabled-opacity")))
                    .when(!self.busy, |link| {
                        link.hover(|link| link.underline()).on_click(move |_, window, cx| {
                            state.update(cx, |state, cx| {
                                state.another = true;
                                let field = state.server.focus_handle(cx);
                                window.defer(cx, move |window, cx| window.focus(&field, cx));
                                cx.notify();
                            })
                        })
                    })
                    .when(focus.visible, |link| {
                        link.child(ring(focus_outline(t), t.length("radius-mini"), px(0.0)))
                    })
                    .child(words);
                Some(div().flex().child(link).into_any_element())
            }
            _ => None,
        }
    }

    fn form(&mut self, t: &Tokens, window: &mut Window, cx: &mut App) -> gpui::Stateful<Div> {
        let fields = self.fields(cx);
        self.follow(&fields, window, cx);
        self.ask(window, cx);
        let found = self.found(t, window, cx);
        let muted = t.color("muted-foreground");
        let (shown, wrong) = (self.state.read(cx).shown, self.state.read(cx).wrong);
        let filled = fields.iter().all(|field| !field.2.read(cx).value().trim().is_empty());
        let ready = filled && self.ready && !self.busy && self.server != Some(SignInServer::Looking);
        let submit = {
            let (state, submit) = (self.state.clone(), self.submit.clone());
            let email = self.method == SignInMethod::Password && self.identifier == SignInIdentifier::Email;
            Rc::new(move |window: &mut Window, cx: &mut App| {
                if !ready {
                    return;
                }
                let mut values = state.read(cx).values(cx);
                if email {
                    values.user = values.user.trim().to_owned().into();
                    if !could_be_email(&values.user) {
                        let field = state.update(cx, |state, cx| {
                            state.wrong = true;
                            cx.notify();
                            state.user.focus_handle(cx)
                        });
                        return window.focus(&field, cx);
                    }
                }
                if let Some(submit) = &submit {
                    submit(&values, window, cx);
                }
            })
        };
        let head = col()
            .gap(px(6.0))
            .children(self.eyebrow.take().map(|words| {
                let role = t.role(TextRole::Eyebrow);
                div()
                    .text_role(t, TextRole::Eyebrow)
                    .text_color(t.color("primary-ink"))
                    .child(crate::tracked(words.to_uppercase(), role.tracking))
            }))
            .child({
                let title = word(cx, "signIn.title");
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title.clone())
                    .text_role(t, TextRole::WelcomeTitle)
                    .child(title)
            })
            .children(
                self.description
                    .take()
                    .map(|words| div().text_role(t, TextRole::Body).text_color(muted).child(words)),
            );
        let fields = fields.into_iter().map(|(name, icon, input, secret)| {
            let hint = word(cx, &format!("signIn.{name}Hint"));
            input.update(cx, |input, cx| {
                input.set_masked(secret && !shown, window, cx);
                input.set_placeholder(hint, window, cx);
            });
            let show = secret.then(|| {
                let state = self.state.clone();
                let (icon, words) = if shown {
                    (icons::EYE_OFF, "signIn.hide")
                } else {
                    (icons::EYE, "signIn.show")
                };
                IconButton::new("show", icon, word(cx, words))
                    .size(ControlSize::Xs)
                    .pressed(shown)
                    .on_click(move |_, _, cx| {
                        state.update(cx, |state, cx| {
                            state.shown = !shown;
                            cx.notify();
                        })
                    })
            });
            let field = TextField::new(&input, word(cx, &format!("signIn.{name}")))
                .tall()
                .read_only(self.busy)
                .lead(icon.size(px(16.0)).ink(muted));
            let field = match name {
                "user" => field,
                "email" => field
                    .issue_placement(IssuePlacement::Below)
                    .error(wrong.then(|| word(cx, "signUp.emailWrong"))),
                _ => field.mono(),
            };
            match show {
                Some(show) => field.trail(show),
                None => field,
            }
        });
        let fields: Vec<TextField> = fields.collect();
        let remember = self.remember.then(|| {
            let state = self.state.clone();
            CheckboxField::new("remember", word(cx, "signIn.remember"))
                .checked(state.read(cx).remember)
                .disabled(self.busy)
                .on_change(move |on, _, cx| {
                    state.update(cx, |state, cx| {
                        state.remember = *on;
                        cx.notify();
                    })
                })
        });
        let press = submit.clone();
        let button = Button::new(
            "submit",
            word(cx, if self.busy { "signIn.busy" } else { "signIn.submit" }),
        )
        .full()
        .tall()
        .busy(self.busy)
        .waiting(!ready)
        .icon_end(icons::ARROW_RIGHT)
        .on_click(move |_, window, cx| press(window, cx));
        let ways = std::mem::take(&mut self.alternatives);
        let ways = (!ways.is_empty()).then(|| {
            let line = || div().flex_1().h(px(1.0)).bg(t.color("border"));
            col()
                .gap(px(20.0))
                .child(
                    row()
                        .gap(px(12.0))
                        .text_role(t, TextRole::Help)
                        .text_color(muted)
                        .child(line())
                        .child(word(cx, "signIn.or"))
                        .child(line()),
                )
                .child(
                    col()
                        .gap(px(8.0))
                        .children(ways.into_iter().map(|way| way.full().tall())),
                )
        });
        let error = self.error.clone();
        col()
            .id("form")
            .role(Role::Form)
            .w_full()
            .max_w(px(448.0))
            .gap(px(20.0))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" && in_text(window) {
                    cx.stop_propagation();
                    submit(window, cx);
                }
            })
            .child(head)
            .child(col().gap(px(16.0)).children(found).children(fields).children(remember))
            .child(
                col()
                    .gap(px(12.0))
                    .children(error.map(|error| Problem::new("refused", error)))
                    .child(button),
            )
            .children(ways)
            .children(
                self.footer
                    .take()
                    .map(|footer| div().text_role(t, TextRole::Help).text_color(muted).child(footer)),
            )
    }
}

/// The brand's own words and mark, in the dark whatever the page's scheme.
#[derive(IntoElement)]
struct Brand {
    name: SharedString,
    mark: Option<Icon>,
    art: Option<AnyElement>,
    facts: Vec<(SharedString, SharedString)>,
    probe: Option<(SharedString, SignInAnswer)>,
    bar: bool,
}

/// What a server answered, as the brand says it.
fn heard(answer: SignInAnswer, t: &Tokens, cx: &App) -> Option<AnyElement> {
    Some(match answer {
        SignInAnswer::Asking => row()
            .gap(px(6.0))
            .child(spinner("asking", px(12.0)))
            .child(word(cx, "signIn.asking"))
            .into_any_element(),
        SignInAnswer::Answered(version) => div().truncate().child(version?).into_any_element(),
        SignInAnswer::Silent => div()
            .text_color(t.color("critical-ink"))
            .child(word(cx, "signIn.noAnswer"))
            .into_any_element(),
    })
}

impl RenderOnce for Brand {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let tile = |side: f32, icon: f32| {
            self.mark.map(|mark| {
                row()
                    .flex_none()
                    .justify_center()
                    .size(px(side))
                    .rounded(t.radius("surface"))
                    .bg(t.color("primary"))
                    .text_color(t.color("primary-foreground"))
                    .child(mark.size(px(icon)))
            })
        };
        let lights = desktop::buttons_over(window, cx);
        let ground = div()
            .size_full()
            .bg(t.color("brand-ground"))
            .text_color(t.color("foreground"));
        let ground = if lights {
            drags_window(ground, window, cx)
        } else {
            ground
        };
        if self.bar {
            let (fact, answer) = match self.probe {
                Some((server, answer)) => (Some(server), heard(answer, &t, cx)),
                None => (self.facts.first().map(|(_, fact)| fact.clone()), None),
            };
            let fact = fact.map(|fact| {
                row()
                    .flex_1()
                    .min_w_0()
                    .justify_end()
                    .gap(px(8.0))
                    .code_role(&t, TextRole::Help)
                    .text_color(muted)
                    .child(div().min_w_0().truncate().child(fact))
                    .children(answer.map(|answer| div().flex_none().child(answer)))
            });
            return ground
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(20.0))
                .py(px(16.0))
                .when(lights, |bar| bar.pl(t.length("spacing-traffic-lights")))
                .border_b_1()
                .border_color(t.color("border"))
                .children(tile(40.0, 24.0))
                .child(
                    div()
                        .flex_none()
                        .text_role(&t, TextRole::DetailTitle)
                        .child(self.name.clone()),
                )
                .children(fact);
        }
        let mut facts: Vec<(SharedString, AnyElement)> = Vec::new();
        if let Some((server, answer)) = self.probe {
            facts.push((word(cx, "signIn.probeServer"), server.into_any_element()));
            let answer = heard(answer, &t, cx);
            facts.extend(answer.map(|answer| (word(cx, "signIn.probeVersion"), answer)));
        }
        let own = self.facts.into_iter();
        facts.extend(own.map(|(name, fact)| (name, fact.into_any_element())));
        let facts = (!facts.is_empty()).then(|| {
            let (names, facts): (Vec<_>, Vec<_>) = facts.into_iter().unzip();
            row()
                .items_start()
                .gap(px(40.0))
                .child(
                    col()
                        .flex_none()
                        .gap(px(4.0))
                        .text_color(muted)
                        .text_role(&t, TextRole::Help)
                        .line_height(px(20.0))
                        .children(names),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.0))
                        .code_role(&t, TextRole::Help)
                        .line_height(px(20.0))
                        .children(facts.into_iter().map(|fact| div().truncate().child(fact))),
                )
        });
        ground
            .flex()
            .flex_col()
            .gap(px(40.0))
            .p(px(48.0))
            .child(div().flex_1().min_h_0().children(self.art))
            .child(
                col()
                    .flex_none()
                    .gap(px(32.0))
                    .child(
                        row().min_w_0().gap(px(20.0)).children(tile(72.0, 40.0)).child(
                            div()
                                .min_w_0()
                                .text_role(&t, TextRole::BrandName)
                                .child(self.name.clone()),
                        ),
                    )
                    .children(facts),
            )
    }
}

impl RenderOnce for SignIn {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let page = t.color("background");
        let id = self.id.clone();
        let name = self.name.clone();
        let room = container_query(move |size, window, cx| {
            let t = tokens(window, cx);
            let wide = size.width >= px(PANES);
            let brand = Brand {
                name: self.name.clone(),
                mark: self.mark,
                art: self.art.take().filter(|_| wide),
                facts: std::mem::take(&mut self.facts),
                probe: self.probe.take(),
                bar: !wide,
            };
            let brand = in_the_dark(brand, cx);
            let form = self.form(&t, window, cx);
            let least = size.height;
            if !wide {
                let form = scroll_area("form-scroll", window, cx, |area| {
                    area.child(div().flex_none().w_full().px(px(20.0)).py(px(32.0)).child(form))
                });
                return col()
                    .size_full()
                    .child(div().flex_none().w_full().child(brand))
                    .child(form.flex_1().min_h_0())
                    .into_any_element();
            }
            // without a title bar, the top of the form's side moves the window as the brand does
            let strip = window_strip("strip", window, cx);
            let form = form.when(strip.is_some(), |form| form.block_mouse_except_scroll());
            let form = scroll_area("form-scroll", window, cx, |area| {
                area.child(
                    col()
                        .flex_none()
                        .w_full()
                        .min_h(least)
                        .items_center()
                        .justify_center()
                        .p(px(48.0))
                        .child(form),
                )
            });
            // half the window, or as it was dragged, while the form keeps its room
            let most = (size.width - FORM).max(BRAND);
            let half = (size.width / 2.0).clamp(BRAND, most).round();
            let own = window.use_keyed_state("brand-width", cx, |_, _| self.brand);
            let width = own.read(cx).map_or(half, |width| width.clamp(BRAND, most));
            let seam = self.resizable.then(|| {
                let sized = self.sized.take();
                ResizeEdge::new("seam", word(cx, "signIn.seam"), width)
                    .limits(BRAND, most)
                    .reset(half)
                    .on_change(move |to, window, cx| {
                        let to = (*to != half).then_some(*to);
                        own.update(cx, |own, cx| {
                            *own = to;
                            cx.notify();
                        });
                        if let Some(sized) = &sized {
                            sized(&to, window, cx);
                        }
                    })
            });
            div()
                .relative()
                .flex()
                .size_full()
                // under the seam and the form, which keep their presses
                .children(strip.map(|strip| strip.left(width)))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(width)
                        .h_full()
                        .child(brand)
                        .children(seam),
                )
                .child(form.flex_1().min_w_0().h_full())
                .into_any_element()
        });
        div()
            .id(id)
            .role(Role::Main)
            .aria_label(name.clone())
            .relative()
            .size_full()
            .bg(page)
            .child(probe(name))
            .child(room)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, Modifiers, MouseButton, MouseDownEvent, Render, ScrollDelta, ScrollEvent, TestAppContext,
        VisualTestContext, point, size,
    };

    use super::*;
    use crate::widgets::frame::DRAGGED;

    struct Door(Entity<SignInState>);

    impl Render for Door {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            // as in a window without a title bar
            crate::desktop::buttons(true, SignIn::new("door", "Tidevann", &self.0).resizable())
        }
    }

    fn door(cx: &mut TestAppContext, wide: f32, high: f32) -> VisualTestContext {
        cx.update(|cx| {
            if !cx.has_global::<crate::Theme>() {
                crate::init(cx);
            }
        });
        let window = cx.add_window(|window, cx| Door(cx.new(|cx| SignInState::new(window, cx))));
        let cx = VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(size(px(wide), px(high)));
        cx.run_until_parked();
        cx
    }

    /// Presses at a point and moves. Gives how many times the window started to move.
    fn moves_from(cx: &mut VisualTestContext, x: f32, y: f32) -> usize {
        let before = DRAGGED.get().0;
        let to = point(px(x + 6.0), px(y + 2.0));
        cx.simulate_mouse_down(point(px(x), px(y)), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        DRAGGED.get().0 - before
    }

    #[gpui::test]
    fn the_top_strip_over_the_form_moves_the_window(cx: &mut TestAppContext) {
        let mut cx = door(cx, 1200.0, 800.0);
        // the brand is the left half, and the form is the right half
        assert_eq!(moves_from(&mut cx, 900.0, 20.0), 1);
        assert_eq!(moves_from(&mut cx, 1190.0, 4.0), 1);
        assert_eq!(moves_from(&mut cx, 200.0, 20.0), 1);
        assert_eq!(moves_from(&mut cx, 900.0, 60.0), 0, "below the strip");
    }

    #[gpui::test]
    fn a_double_click_in_the_strip_over_the_form_zooms_the_window(cx: &mut TestAppContext) {
        let mut cx = door(cx, 1200.0, 800.0);
        let before = DRAGGED.get();
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(900.0), px(20.0)),
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        assert_eq!(DRAGGED.get(), (before.0, before.1 + 1));
    }

    #[gpui::test]
    fn the_bar_of_the_narrow_layout_moves_the_window(cx: &mut TestAppContext) {
        let mut cx = door(cx, 600.0, 800.0);
        assert_eq!(moves_from(&mut cx, 300.0, 20.0), 1);
        assert_eq!(moves_from(&mut cx, 590.0, 4.0), 1);
    }

    #[gpui::test]
    fn the_form_and_the_seam_keep_their_presses_in_the_strip(cx: &mut TestAppContext) {
        let mut cx = door(cx, 1200.0, 300.0);
        assert_eq!(moves_from(&mut cx, 900.0, 20.0), 1, "the space above the form");
        // the form scrolls up, under the strip
        cx.simulate_event(ScrollEvent {
            position: point(px(900.0), px(150.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-120.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        assert_eq!(moves_from(&mut cx, 900.0, 20.0), 0, "the form");
        assert_eq!(moves_from(&mut cx, 640.0, 20.0), 1, "the space beside the form");
        for x in [598.0, 602.0] {
            assert_eq!(moves_from(&mut cx, x, 20.0), 0, "the seam");
        }
    }
}
