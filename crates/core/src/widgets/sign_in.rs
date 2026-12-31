//! Sign in (sokkel-ui `SignIn`): the first screen of an app, in two panes, with the brand beside the form. On a phone,
//! the brand is a bar above the form.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, SharedString, Stateful, Task,
    Window, div, prelude::*, px,
};

use super::door::{Door, DoorWords, could_be_email, door_options, show_button};
use crate::{
    CheckboxField, Fielded as _, Icon, InputEvent, InputState, IssuePlacement, TextExt, TextField, TextRole, Tokens,
    col, focus_outline, icons, parts::pressable, ring, row, spinner, spoken, word,
};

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

type Submit = Rc<dyn Fn(&SignInValues, &mut Window, &mut App)>;
type Told<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct SignIn {
    door: Door,
    state: Entity<SignInState>,
    method: SignInMethod,
    identifier: SignInIdentifier,
    server: Option<SignInServer>,
    asks: Option<Told<SharedString>>,
    remember: bool,
    submit: Option<Submit>,
}

impl SignIn {
    /// The sign-in screen of the app `name`.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, state: &Entity<SignInState>) -> Self {
        Self {
            door: Door::new(id, name),
            state: state.clone(),
            method: SignInMethod::default(),
            identifier: SignInIdentifier::default(),
            server: None,
            asks: None,
            remember: false,
            submit: None,
        }
    }

    door_options!(door);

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
        self.door.probe = Some((address.into(), answer));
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
        self.door.error = error.map(Into::into);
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
            (state.opened, state.refused != self.door.error)
        };
        if opened && !refused {
            return;
        }
        let empty = fields.iter().find(|field| field.2.read(cx).value().is_empty());
        let secret = fields.iter().find(|field| field.3);
        let to = match (&self.door.error, opened) {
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
        let error = self.door.error.clone();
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
                    .when(self.door.busy, |link| link.opacity(t.number("disabled-opacity")))
                    .when(!self.door.busy, |link| {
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

    fn form(&mut self, t: &Tokens, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let fields = self.fields(cx);
        self.follow(&fields, window, cx);
        self.ask(window, cx);
        let found = self.found(t, window, cx);
        let muted = t.color("muted-foreground");
        let (shown, wrong) = (self.state.read(cx).shown, self.state.read(cx).wrong);
        let filled = fields.iter().all(|field| !field.2.read(cx).value().trim().is_empty());
        let ready = filled && self.door.ready && !self.door.busy && self.server != Some(SignInServer::Looking);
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
        let fields = fields.into_iter().map(|(name, icon, input, secret)| {
            let hint = word(cx, &format!("signIn.{name}Hint"));
            input.update(cx, |input, cx| {
                input.set_masked(secret && !shown, window, cx);
                input.set_placeholder(hint, window, cx);
            });
            let show = secret.then(|| {
                let state = self.state.clone();
                let words = word(cx, if shown { "signIn.hide" } else { "signIn.show" });
                show_button(shown, words, move |_, cx| {
                    state.update(cx, |state, cx| {
                        state.shown = !shown;
                        cx.notify();
                    })
                })
            });
            let field = TextField::new(&input, word(cx, &format!("signIn.{name}")))
                .tall()
                .read_only(self.door.busy)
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
                .disabled(self.door.busy)
                .on_change(move |on, _, cx| {
                    state.update(cx, |state, cx| {
                        state.remember = *on;
                        cx.notify();
                    })
                })
        });
        let fields = col().gap(px(16.0)).children(found).children(fields).children(remember);
        let words = DoorWords {
            title: word(cx, "signIn.title"),
            submit: word(cx, "signIn.submit"),
            busy: word(cx, "signIn.busy"),
            or: word(cx, "signIn.or"),
            busy_arrow: true,
        };
        self.door.form(words, fields, None, ready, submit, t)
    }
}

impl RenderOnce for SignIn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let seam = word(cx, "signIn.seam");
        Door::draw(self, |page| &mut page.door, seam, Self::form, window, cx)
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
