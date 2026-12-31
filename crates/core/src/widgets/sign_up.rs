//! Sign up (sokkel-ui `SignUp`): the screen that makes an account, in the frame of [`crate::SignIn`]. It asks for a
//! name, an email address and a new password. The app's own fields are before them.

use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, Focusable as _, MouseButton, Role, SharedString,
    Stateful, Window, div, prelude::*, px,
};

use super::button::Click;
use super::door::{Door, DoorWords, could_be_email, door_options, show_button};
use crate::{
    Fielded as _, Icon, InputEvent, InputState, IssuePlacement, TextExt, TextField, TextRole, Tokens, Weight, col,
    focus_outline, icons, parts::pressable, phrase, ring, row, word,
};

/// The ids of the account's own fields.
const NAME: &str = "name";
const EMAIL: &str = "email";
const PASSWORD: &str = "password";

/// The typed values, in the form that the app gets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignUpValues {
    /// The values of the app's own fields, by their ids.
    pub fields: BTreeMap<SharedString, SharedString>,
    pub name: SharedString,
    pub email: SharedString,
    pub password: SharedString,
}

impl SignUpValues {
    /// The value of an own field of the app. It is empty if there is no such field.
    pub fn field(&self, id: &str) -> SharedString {
        self.fields.get(id).cloned().unwrap_or_default()
    }

    /// The value of a field of the form, by its id.
    fn of(&self, id: &str) -> SharedString {
        match id {
            NAME => self.name.clone(),
            EMAIL => self.email.clone(),
            PASSWORD => self.password.clone(),
            own => self.field(own),
        }
    }
}

type Check = Rc<dyn Fn(&str, &SignUpValues) -> Option<SharedString>>;

/// A field of the app, before those of the account. An example is the name of the service on a setup screen.
#[derive(Clone)]
pub struct SignUpField {
    id: SharedString,
    label: SharedString,
    placeholder: Option<SharedString>,
    help: Option<SharedString>,
    icon: Option<Icon>,
    optional: bool,
    mono: bool,
    check: Option<Check>,
}

impl SignUpField {
    /// `id` is the key of the value and of the issues. Do not use `name`, `email` or `password`.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            placeholder: None,
            help: None,
            icon: None,
            optional: false,
            mono: false,
            check: None,
        }
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// A line below the field.
    pub fn help(mut self, words: impl Into<SharedString>) -> Self {
        self.help = Some(words.into());
        self
    }

    /// The icon at the start of the field.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The user can leave the field empty. A mark beside its label shows this.
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// Shows the value in the code face, for an address or a key.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// Gives the reason to refuse a value, or `None` if the value is correct. It is not called for an empty field.
    pub fn check(mut self, check: impl Fn(&str, &SignUpValues) -> Option<SharedString> + 'static) -> Self {
        self.check = Some(Rc::new(check));
        self
    }
}

/// What the form asks for.
struct Asks {
    fields: Vec<SignUpField>,
    name: bool,
    least: usize,
}

impl Asks {
    /// The ids of the fields in their order: those of the app, then those of the account.
    fn order(&self) -> Vec<SharedString> {
        let own = self.fields.iter().map(|field| field.id.clone());
        let name = self.name.then_some(NAME);
        own.chain(name.into_iter().chain([EMAIL, PASSWORD]).map(SharedString::from))
            .collect()
    }

    /// Why the form refuses the value of the field `id`.
    fn issue(&self, id: &str, values: &SignUpValues, cx: &App) -> Option<SharedString> {
        let value = values.of(id);
        let empty = value.trim().is_empty();
        match id {
            NAME => empty.then(|| word(cx, "signUp.nameMissing")),
            EMAIL if empty => Some(word(cx, "signUp.emailMissing")),
            EMAIL => (!could_be_email(value.trim())).then(|| word(cx, "signUp.emailWrong")),
            // counted as a browser and most servers do
            PASSWORD => (value.encode_utf16().count() < self.least)
                .then(|| phrase(cx, "signUp.passwordShort", &[("count", self.least.into())])),
            own => {
                let field = self.fields.iter().find(|field| field.id == own)?;
                if empty {
                    return (!field.optional).then(|| word(cx, "signUp.missing"));
                }
                let check = field.check.as_ref()?;
                check(&value, values).filter(|issue| !issue.is_empty())
            }
        }
    }
}

type Issues = Vec<(SharedString, SharedString)>;

/// The fields of the form. The app makes this state one time and keeps it. A new state starts an empty form.
pub struct SignUpState {
    name: Entity<InputState>,
    email: Entity<InputState>,
    password: Entity<InputState>,
    own: BTreeMap<SharedString, Entity<InputState>>,
    shown: bool,
    opened: bool,
    /// The fields that the user left, whose issues show.
    left: HashSet<SharedString>,
    /// A press on the form is in progress. A new issue moves the button or the link under the pointer, so the fields
    /// that the user leaves by a press wait in `leaving` until its end.
    pressing: bool,
    leaving: Vec<SharedString>,
    /// The form was sent with an issue, so each issue shows.
    tried: bool,
    /// The field that the server refused last, and all that it refused.
    refused: Option<(SharedString, Issues)>,
    /// The user changed a value, and the app does not know it yet.
    changed: bool,
}

impl SignUpState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            name: Self::input(NAME.into(), window, cx),
            email: Self::input(EMAIL.into(), window, cx),
            password: Self::input(PASSWORD.into(), window, cx),
            own: BTreeMap::new(),
            shown: false,
            opened: false,
            left: HashSet::new(),
            pressing: false,
            leaving: Vec::new(),
            tried: false,
            refused: None,
            changed: false,
        }
    }

    fn input(id: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let secret = id == PASSWORD;
        let input = cx.new(|cx| InputState::new(window, cx).masked(secret));
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&input, move |state, _, event, cx| {
            match event {
                InputEvent::Change => state.changed = true,
                InputEvent::Blur if state.pressing => return state.leaving.push(id.clone()),
                InputEvent::Blur => _ = state.left.insert(id.clone()),
                _ => return,
            }
            cx.notify();
        })
        .detach();
        input
    }

    /// The input of a field. That of an own field is made as the form first asks for it.
    fn of(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        match id.as_ref() {
            NAME => self.name.clone(),
            EMAIL => self.email.clone(),
            PASSWORD => self.password.clone(),
            _ => match self.own.get(id) {
                Some(input) => input.clone(),
                None => {
                    let input = Self::input(id.clone(), window, cx);
                    self.own.insert(id.clone(), input.clone());
                    input
                }
            },
        }
    }

    fn pressed(&mut self, pressing: bool, cx: &mut Context<Self>) {
        self.pressing = pressing;
        if !pressing && !self.leaving.is_empty() {
            self.left.extend(self.leaving.drain(..));
            cx.notify();
        }
    }

    pub fn values(&self, cx: &App) -> SignUpValues {
        let text = |input: &Entity<InputState>| input.read(cx).value();
        let own = self.own.iter().map(|(id, input)| (id.clone(), text(input)));
        SignUpValues {
            fields: own.collect(),
            name: text(&self.name),
            email: text(&self.email),
            password: text(&self.password),
        }
    }

    /// Sets the values of the fields. An own field that is not in `values` becomes empty.
    pub fn set_values(&mut self, values: SignUpValues, window: &mut Window, cx: &mut Context<Self>) {
        let own = values.fields.keys().chain(self.own.keys()).cloned();
        let own: HashSet<SharedString> = own.collect();
        for id in own.into_iter().chain([NAME, EMAIL, PASSWORD].map(SharedString::from)) {
            let input = self.of(&id, window, cx);
            input.update(cx, |input, cx| input.set_value(values.of(&id), window, cx));
        }
        cx.notify();
    }
}

type Told = Rc<dyn Fn(&SignUpValues, &mut Window, &mut App)>;

/// The words that differ between the screens that make an account, by their ids.
pub(super) struct AccountWords {
    pub title: &'static str,
    pub submit: &'static str,
    pub busy: &'static str,
}

/// The form of [`SignUp`] and of [`crate::Setup`].
pub(super) struct Account {
    pub door: Door,
    pub state: Entity<SignUpState>,
    pub words: AccountWords,
    pub fields: Vec<SignUpField>,
    pub fields_title: Option<SharedString>,
    pub account_title: Option<SharedString>,
    pub ask_name: bool,
    pub min_length: usize,
    pub icons: bool,
    pub autofocus: bool,
    pub issues: Issues,
    pub placement: IssuePlacement,
    pub change: Option<Told>,
    pub submit: Option<Told>,
    pub sign_in: Option<Click>,
}

/// The options of every screen that makes an account, in the one impl of each. The path leads to its [`Account`].
macro_rules! account_options {
    ($($account:ident).+) => {
        /// The app's own fields, before those of the account.
        pub fn fields(mut self, fields: impl IntoIterator<Item = $crate::SignUpField>) -> Self {
            self.$($account).+.fields.extend(fields);
            self
        }

        /// Whether the form asks for the name of the person, above the email address. The default is true.
        pub fn ask_name(mut self, ask: bool) -> Self {
            self.$($account).+.ask_name = ask;
            self
        }

        /// The minimum number of characters in a new password. It shows below the field. The default is 8.
        pub fn min_length(mut self, count: usize) -> Self {
            self.$($account).+.min_length = count;
            self
        }

        /// Whether each field of the account has an icon at its start. The default is true.
        pub fn icons(mut self, icons: bool) -> Self {
            self.$($account).+.icons = icons;
            self
        }

        /// Whether the first field gets the focus when the form opens. The default is true.
        pub fn autofocus(mut self, focus: bool) -> Self {
            self.$($account).+.autofocus = focus;
            self
        }

        /// Why the server refused a field, by its id: `name`, `email`, `password`, or the id of an own field. The
        /// issues show immediately, and the first one gets the focus. They stay until the app removes them.
        pub fn issues<A: Into<gpui::SharedString>, B: Into<gpui::SharedString>>(
            mut self,
            issues: impl IntoIterator<Item = (A, B)>,
        ) -> Self {
            let issues = issues.into_iter().map(|(id, issue)| (id.into(), issue.into()));
            self.$($account).+.issues = issues.collect();
            self
        }

        /// Where the issue of a field shows. The default is a line below the field, so the user sees it while they
        /// type. With a mark, the form keeps its height.
        pub fn issue_placement(mut self, placement: $crate::IssuePlacement) -> Self {
            self.$($account).+.placement = placement;
            self
        }

        /// Why the last try was refused, above the button.
        pub fn error(mut self, error: Option<impl Into<gpui::SharedString>>) -> Self {
            self.$($account).+.door.error = error.map(Into::into);
            self
        }

        /// Called with the values when the user changes one. The app can then remove the issues of the server.
        pub fn on_change(
            mut self,
            change: impl Fn(&$crate::SignUpValues, &mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.$($account).+.change = Some(std::rc::Rc::new(change));
            self
        }

        /// Called with the values when the user sends the form and each field is correct.
        pub fn on_submit(
            mut self,
            submit: impl Fn(&$crate::SignUpValues, &mut gpui::Window, &mut gpui::App) + 'static,
        ) -> Self {
            self.$($account).+.submit = Some(std::rc::Rc::new(submit));
            self
        }
    };
}
pub(super) use account_options;

impl Account {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        state: &Entity<SignUpState>,
        words: AccountWords,
    ) -> Self {
        Self {
            door: Door::new(id, name),
            state: state.clone(),
            words,
            fields: Vec::new(),
            fields_title: None,
            account_title: None,
            ask_name: true,
            min_length: 8,
            icons: true,
            autofocus: true,
            issues: Vec::new(),
            placement: IssuePlacement::Below,
            change: None,
            submit: None,
            sign_in: None,
        }
    }

    /// The focus goes to the first field as the form opens, and to the first field that the server refuses once the
    /// try is over.
    fn follow(&self, order: &[SharedString], window: &mut Window, cx: &mut App) {
        let given = |id: &&SharedString| self.issues.iter().any(|(at, _)| at == *id);
        let refused = order.iter().find(given).filter(|_| !self.door.busy);
        let refused = refused.map(|id| (id.clone(), self.issues.clone()));
        let to = self.state.update(cx, |state, _| {
            let opens = !std::mem::replace(&mut state.opened, true) && self.autofocus;
            let new = state.refused != refused;
            state.refused = refused.clone();
            let to = refused.filter(|_| new).map(|(id, _)| id);
            to.or(order.first().filter(|_| opens).cloned())
        });
        if let Some(id) = to {
            let input = self.state.update(cx, |state, cx| state.of(&id, window, cx));
            let field = input.focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&field, cx));
        }
    }

    /// Tells the app the values after the user changed one.
    fn tell(&self, values: &SignUpValues, window: &mut Window, cx: &mut App) {
        let changed = self
            .state
            .update(cx, |state, _| std::mem::replace(&mut state.changed, false));
        if let Some(change) = self.change.clone().filter(|_| changed) {
            let values = values.clone();
            window.defer(cx, move |window, cx| change(&values, window, cx));
        }
    }

    /// The field `id`, with its issue if it shows now.
    fn field(
        &self,
        id: &SharedString,
        values: &SignUpValues,
        asks: &Asks,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> TextField {
        let input = self.state.update(cx, |state, cx| state.of(id, window, cx));
        let (shown, told) = {
            let state = self.state.read(cx);
            (state.shown, state.tried || state.left.contains(id))
        };
        let given = self.issues.iter().find(|(at, _)| at == id);
        let issue = match given {
            Some((_, issue)) => Some(issue.clone()),
            None if told => asks.issue(id, values, cx),
            None => None,
        };
        let secret = id == PASSWORD;
        let own = asks.fields.iter().find(|field| field.id == *id);
        let (label, hint, icon) = match own {
            Some(own) => (own.label.clone(), own.placeholder.clone(), own.icon),
            None => {
                let icon = match id.as_ref() {
                    NAME => icons::USER,
                    EMAIL => icons::AT_SIGN,
                    _ => icons::LOCK,
                };
                let hint = word(cx, &format!("signUp.{id}Hint"));
                let label = word(cx, &format!("signUp.{id}"));
                (label, Some(hint), self.icons.then_some(icon))
            }
        };
        input.update(cx, |input, cx| input.set_masked(secret && !shown, window, cx));
        let mut field = TextField::new(&input, label)
            .tall()
            .held(self.door.busy)
            .placeholder(hint.unwrap_or_default())
            .issue_placement(self.placement)
            .error(issue);
        if let Some(icon) = icon {
            field = field.lead(icon.size(px(16.0)).ink(t.color("muted-foreground")));
        }
        if let Some(own) = own {
            if own.optional {
                field = field.hint(word(cx, "signUp.optional"));
            }
            if own.mono {
                field = field.mono();
            }
            if let Some(help) = own.help.clone() {
                field = field.help(help);
            }
        }
        if secret {
            let state = self.state.clone();
            let words = word(cx, if shown { "signUp.hide" } else { "signUp.show" });
            let show = show_button(shown, words, move |_, cx| {
                state.update(cx, |state, cx| {
                    state.shown = !shown;
                    cx.notify();
                })
            });
            let rule = phrase(cx, "signUp.passwordRule", &[("count", asks.least.into())]);
            field = field.trail(show).help(rule);
        }
        field
    }

    /// The question whether the user has an account, and the link that leads to it.
    fn has_account(&self, t: &Tokens, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let go = self.sign_in.clone()?;
        let words = word(cx, "signUp.signIn");
        let (link, focus) = pressable("sign-in", words.clone(), window, cx);
        let link = link
            .role(Role::Link)
            .text_color(t.color("primary-ink"))
            .underline()
            .on_click(move |event, window, cx| go(event, window, cx))
            .when(focus.visible, |link| {
                link.child(ring(focus_outline(t), t.length("radius-mini"), px(0.0)))
            })
            .child(words);
        let line = row()
            .flex_wrap()
            .gap_x(px(6.0))
            .text_role(t, TextRole::Help)
            .text_color(t.color("muted-foreground"))
            .child(word(cx, "signUp.haveAccount"))
            .child(link);
        Some(line.into_any_element())
    }

    pub fn form(&mut self, t: &Tokens, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let asks = Rc::new(Asks {
            fields: std::mem::take(&mut self.fields),
            name: self.ask_name,
            least: self.min_length,
        });
        let order = asks.order();
        // each own field has its input before the values are read
        for id in &order {
            self.state.update(cx, |state, cx| _ = state.of(id, window, cx));
        }
        let values = self.state.read(cx).values(cx);
        self.tell(&values, window, cx);
        self.follow(&order, window, cx);

        let group = |title: Option<SharedString>, id: &'static str, fields: Vec<TextField>| {
            let title = title.map(|title| {
                div()
                    .id(id)
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(title.clone())
                    .text_role(t, TextRole::Body)
                    .weight(t, Weight::Medium)
                    .text_color(t.color("muted-foreground"))
                    .child(title)
            });
            col().gap(px(16.0)).children(title).children(fields)
        };
        let mut fields: Vec<TextField> = Vec::new();
        for id in &order {
            fields.push(self.field(id, &values, &asks, t, window, cx));
        }
        let account = fields.split_off(asks.fields.len());
        let own = (!fields.is_empty()).then(|| group(self.fields_title.take(), "fields-title", fields));
        let account = group(self.account_title.take(), "account-title", account);
        let fields = col().gap(px(24.0)).children(own).child(account);

        let ready = self.door.ready && !self.door.busy;
        let send = {
            let (state, submit) = (self.state.clone(), self.submit.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                if !ready {
                    return;
                }
                let values = state.read(cx).values(cx);
                if let Some(wrong) = order.iter().find(|id| asks.issue(id, &values, cx).is_some()) {
                    let field = state.update(cx, |state, cx| {
                        state.tried = true;
                        cx.notify();
                        state.of(wrong, window, cx).focus_handle(cx)
                    });
                    return window.focus(&field, cx);
                }
                if let Some(submit) = &submit {
                    submit(&values, window, cx);
                }
            })
        };
        let words = DoorWords {
            title: word(cx, self.words.title),
            submit: word(cx, self.words.submit),
            busy: word(cx, self.words.busy),
            or: word(cx, "signUp.or"),
            busy_arrow: false,
        };
        let after = self.has_account(t, window, cx);
        let (starts, ends, ends_out) = (self.state.clone(), self.state.clone(), self.state.clone());
        self.door
            .form(words, fields, after, ready, send, t)
            .capture_any_mouse_down(move |event, _, cx| {
                let left = event.button == MouseButton::Left;
                starts.update(cx, |state, cx| state.pressed(left, cx))
            })
            .capture_any_mouse_up(move |_, _, cx| ends.update(cx, |state, cx| state.pressed(false, cx)))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                ends_out.update(cx, |state, cx| state.pressed(false, cx))
            })
    }
}

/// A screen to make an account. An empty field, a text that is no email address and a short password are issues of the
/// form. An issue shows after the user leaves its field. If the user sends the form with an issue, each issue shows, and
/// the first wrong field gets the focus.
#[derive(IntoElement)]
pub struct SignUp {
    account: Account,
}

impl SignUp {
    /// The sign-up screen of the app `name`.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, state: &Entity<SignUpState>) -> Self {
        let words = AccountWords {
            title: "signUp.title",
            submit: "signUp.submit",
            busy: "signUp.busy",
        };
        Self {
            account: Account::new(id, name, state, words),
        }
    }

    door_options!(account.door);
    account_options!(account);

    /// A heading above the app's own fields.
    pub fn fields_title(mut self, title: impl Into<SharedString>) -> Self {
        self.account.fields_title = Some(title.into());
        self
    }

    /// A heading above the fields of the account.
    pub fn account_title(mut self, title: impl Into<SharedString>) -> Self {
        self.account.account_title = Some(title.into());
        self
    }

    /// Adds a link for a user who already has an account. A press on it must open the sign-in screen.
    pub fn on_sign_in(mut self, go: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.account.sign_in = Some(Rc::new(go));
        self
    }
}

impl RenderOnce for SignUp {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let seam = word(cx, "signUp.seam");
        Door::draw(self.account, |page| &mut page.door, seam, Account::form, window, cx)
    }
}
