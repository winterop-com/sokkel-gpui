//! The screens that make an account: what they refuse and when, where the keyboard goes, and what the app gets.

use gpui::{Context, Entity, SharedString, div, prelude::*, px};
use sokkel_gpui::{Setup, SignUp, SignUpField, SignUpState, SignUpValues};

use crate::{
    Test,
    play::{Page, Play, put},
};

pub const TESTS: &[Test] = &[
    ("a sign-up goes from field to field by Tab and out by Enter", walked),
    ("a sign-up tells an issue once its field is left", issue_on_leave),
    ("a sign-up refused goes to the first field that is wrong", first_wrong),
    (
        "a press on the button sends a sign-up with an empty field",
        pressed_empty,
    ),
    ("a sign-up without a name does not ask for one", nameless),
    ("a password's length is the app's own", password_length),
    ("a password that is new can be shown", password_shown),
    ("an app's own fields are first and checked", own_fields),
    ("what a server refused gets the focus, one time", server_refused),
    ("a sign-up at work takes no text and no press", busy),
    ("a sign-up that is not ready is not sent", not_ready),
    ("an app hears each change of a sign-up", changes_told),
    ("a sign-up leads to the sign-in", leads_to_sign_in),
    ("a setup asks for the installation and then the account", setup_sent),
];

#[derive(Clone, Default)]
struct Held {
    sent: Vec<SignUpValues>,
    changed: Vec<SignUpValues>,
    issues: Vec<(&'static str, &'static str)>,
    busy: bool,
    went: usize,
}

const SHORT: &str = "Use at least 8 characters";
const SIZE: (f32, f32) = (1000.0, 900.0);

fn whole(part: impl IntoElement) -> gpui::AnyElement {
    div().absolute().inset_0().child(part).into_any_element()
}

fn form(held: &Held, state: &Entity<SignUpState>, cx: &Context<Page<Held>>) -> SignUp {
    SignUp::new("sign-up", "Harbor", state)
        .issues(held.issues.clone())
        .busy(held.busy)
        .on_submit(put(cx, |held: &mut Held, values: &SignUpValues| {
            held.sent.push(values.clone())
        }))
}

/// A sign-up, dressed by the test.
macro_rules! play {
    ($held:expr, |$page:ident, $cx:ident| $dress:expr) => {
        Play::new(SIZE, $held, |held: &Held, window, $cx| {
            let state = window.use_keyed_state("state", $cx, SignUpState::new);
            let $page = form(held, &state, $cx);
            whole($dress)
        })
    };
    () => {
        play!(Held::default(), |page, cx| page)
    };
}

/// The words of the form, from sokkel-design.
fn said(play: &mut Play<Held>, id: &'static str) -> String {
    play.stage.update(|_, cx| sokkel_gpui::word(cx, id).to_string())
}

/// The issue below a field, by its words.
fn shows(play: &mut Play<Held>, id: &'static str) -> bool {
    let words = said(play, id);
    play.stage.has(&words)
}

fn walked() {
    let mut play = play!();
    // the first field has the focus as the form opens
    play.stage.type_text("Ada");
    play.stage.keys("tab");
    play.stage.type_text(" ada@example.org");
    play.stage.keys("tab");
    play.stage.type_text("tidewater-2");
    play.stage.keys("enter");
    let sent = play.held().sent;
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0].name.as_ref(), sent[0].email.as_ref(), sent[0].password.as_ref()),
        ("Ada", " ada@example.org", "tidewater-2"),
        "as it was typed"
    );
}

fn issue_on_leave() {
    let mut play = play!();
    assert!(!shows(&mut play, "signUp.nameMissing"), "nothing is wrong yet");
    play.stage.keys("tab");
    assert!(shows(&mut play, "signUp.nameMissing"));
    play.stage.type_text("ada");
    assert!(!shows(&mut play, "signUp.emailWrong"), "not while the user types");
    play.stage.keys("tab");
    assert!(shows(&mut play, "signUp.emailWrong"));
    // the issue goes as the value becomes correct
    play.stage.keys("shift-tab end");
    play.stage.type_text("@example.org");
    assert!(!shows(&mut play, "signUp.emailWrong"));
}

fn first_wrong() {
    let mut play = play!();
    play.stage.type_text("Ada");
    play.stage.keys("tab tab");
    play.stage.type_text("tide");
    play.stage.keys("enter");
    assert!(play.held().sent.is_empty());
    assert!(shows(&mut play, "signUp.emailMissing"));
    assert!(play.stage.has(SHORT), "each issue shows");
    // the address has the focus
    play.stage.type_text("ada@example.org");
    play.stage.keys("enter");
    assert!(play.held().sent.is_empty());
    // and now the password, with what it has
    play.stage.keys("end");
    play.stage.type_text("water");
    play.stage.keys("enter");
    let sent = play.held().sent;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].password.as_ref(), "tidewater");
}

fn pressed_empty() {
    let mut play = play!();
    let send = said(&mut play, "signUp.submit");
    play.stage.click(&send);
    for id in ["signUp.nameMissing", "signUp.emailMissing"] {
        assert!(shows(&mut play, id), "{id}");
    }
    assert!(play.stage.has(SHORT));
    play.stage.type_text("Ada");
    play.stage.keys("tab");
    play.stage.type_text("ada@example.org");
    play.stage.keys("tab");
    play.stage.type_text("tidewater-2");
    play.stage.click(&send);
    assert_eq!(play.held().sent.len(), 1, "the name had the focus");
    assert_eq!(play.held().sent[0].name.as_ref(), "Ada");
}

fn nameless() {
    let mut play = play!(Held::default(), |page, cx| page.ask_name(false));
    let name = said(&mut play, "signUp.name");
    assert!(!play.stage.has(&name));
    play.stage.type_text("ada@example.org");
    play.stage.keys("tab");
    play.stage.type_text("tidewater-2");
    play.stage.keys("enter");
    assert_eq!(play.held().sent.len(), 1);
}

fn password_length() {
    let mut play = play!(Held::default(), |page, cx| page.ask_name(false).min_length(4));
    play.stage.type_text("ada@example.org");
    play.stage.keys("tab");
    play.stage.type_text("tid");
    play.stage.keys("enter");
    assert!(play.held().sent.is_empty());
    play.stage.type_text("e");
    play.stage.keys("enter");
    assert_eq!(play.held().sent.len(), 1);
}

fn password_shown() {
    let mut play = play!();
    let (show, hide) = (said(&mut play, "signUp.show"), said(&mut play, "signUp.hide"));
    play.stage.keys("tab tab");
    play.stage.type_text("tidewater-2");
    play.stage.keys("tab enter");
    assert!(play.stage.has(&hide) && !play.stage.has(&show));
    assert!(
        play.held().sent.is_empty(),
        "Enter on the button is a press on it alone"
    );
    play.stage.click(&hide);
    assert!(play.stage.has(&show));
}

fn own_fields() {
    let mut play = play!(Held::default(), |page, cx| page.ask_name(false).fields([
        SignUpField::new("station", "Station").check(|value, values| {
            assert_eq!(values.field("station").as_ref(), value);
            (value != "larkspur").then(|| "No such station".into())
        }),
        SignUpField::new("note", "Note").optional(),
    ]));
    play.stage.keys("enter");
    assert!(shows(&mut play, "signUp.missing"));
    play.stage.type_text("harbor");
    assert!(play.stage.has("No such station"));
    play.stage.keys("shift-home");
    play.stage.type_text("larkspur");
    assert!(!play.stage.has("No such station") && !shows(&mut play, "signUp.missing"));
    play.stage.keys("tab tab");
    play.stage.type_text("ada@example.org");
    play.stage.keys("tab");
    play.stage.type_text("tidewater-2");
    play.stage.keys("enter");
    let sent = play.held().sent;
    assert_eq!(sent.len(), 1, "an optional field stays empty");
    assert_eq!(sent[0].field("station").as_ref(), "larkspur");
    assert_eq!(sent[0].field("note").as_ref(), "");
    assert_eq!(sent[0].name.as_ref(), "");
}

const TAKEN: &str = "That address already has an account.";

fn server_refused() {
    let mut play = play!();
    play.stage.type_text("Ada");
    play.stage.keys("tab");
    play.stage.type_text("ada@example.org");
    play.stage.keys("tab");
    play.stage.type_text("tidewater-2");
    play.stage.keys("enter");
    play.set(|held| held.busy = true);
    play.set(|held| held.issues = vec![("password", "Too common"), ("email", TAKEN)]);
    play.set(|held| held.busy = false);
    assert!(play.stage.has(TAKEN) && play.stage.has("Too common"));
    // the address is before the password
    play.stage.keys("end");
    play.stage.type_text(".no");
    // the same issues do not take the focus again
    play.stage.keys("tab end");
    play.stage.type_text("!");
    play.stage.keys("enter");
    let sent = play.held().sent;
    assert_eq!(sent.len(), 2, "issues of the server do not stop the next try");
    assert_eq!(sent[1].email.as_ref(), "ada@example.org.no");
    assert_eq!(sent[1].password.as_ref(), "tidewater-2!");
}

fn busy() {
    let mut play = play!();
    play.stage.type_text("Ada");
    play.stage.keys("tab");
    play.stage.type_text("ada@example.org");
    play.stage.keys("tab");
    play.stage.type_text("tidewater-2");
    play.set(|held| held.busy = true);
    play.stage.type_text("3");
    play.stage.keys("enter");
    let label = said(&mut play, "signUp.busy");
    play.stage.click(&label);
    assert!(play.held().sent.is_empty());
    // the field kept the focus and its text
    play.set(|held| held.busy = false);
    play.stage.keys("enter");
    assert_eq!(play.held().sent[0].password.as_ref(), "tidewater-2");
}

fn not_ready() {
    let mut play = play!(Held::default(), |page, cx| page.ready(false));
    play.stage.keys("enter");
    let send = said(&mut play, "signUp.submit");
    play.stage.click(&send);
    assert!(play.held().sent.is_empty());
    assert!(!shows(&mut play, "signUp.emailMissing"), "it was not a try");
}

fn changes_told() {
    let mut play = play!(Held::default(), |page, cx| page.on_change(put(
        cx,
        |held: &mut Held, values: &SignUpValues| {
            held.changed.push(values.clone());
            held.issues.clear();
        }
    )));
    assert!(play.held().changed.is_empty(), "nothing is typed yet");
    play.set(|held| held.issues = vec![("email", TAKEN)]);
    assert!(play.held().changed.is_empty());
    play.stage.type_text("a");
    let changed = play.held().changed;
    assert_eq!(changed.last().map(|values| values.email.as_ref()), Some("a"));
    assert!(!play.stage.has(TAKEN), "the app removed it");
}

fn leads_to_sign_in() {
    let mut play = play!(Held::default(), |page, cx| page
        .on_sign_in(put(cx, |held: &mut Held, _: &gpui::ClickEvent| held.went += 1)));
    let link = said(&mut play, "signUp.signIn");
    // the press leaves the empty name, whose issue must not move the link before the press ends
    play.stage.click(&link);
    assert_eq!(play.held().went, 1);
    assert!(shows(&mut play, "signUp.nameMissing"));
    play.stage.keys("enter");
    assert_eq!(play.held().went, 2, "by the keyboard too");
    assert!(play.held().sent.is_empty());
}

fn setup_sent() {
    let mut play = Play::new(SIZE, Vec::<SignUpValues>::new(), |_, window, cx| {
        let state = window.use_keyed_state("state", cx, SignUpState::new);
        let sent = put(cx, |held: &mut Vec<SignUpValues>, values: &SignUpValues| {
            held.push(values.clone())
        });
        let field = SignUpField::new("service", "Service");
        whole(Setup::new("setup", "Harbor", &state).fields([field]).on_submit(sent))
    });
    let (service, name) = (play.stage.find("Service"), play.stage.find("Name"));
    assert!(service.bottom() + px(24.0) < name.top(), "a heading is between them");
    assert!(!play.stage.has("Sign in"), "there is no account yet");
    for value in ["Tidevann", "Margaret", "margaret@example.org", "tidewater-2"] {
        play.stage.type_text(value);
        play.stage.keys("tab");
    }
    let send = play.stage.update(|_, cx| sokkel_gpui::word(cx, "setup.submit"));
    play.stage.click(&send);
    let sent = play.held();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].field("service"), SharedString::from("Tidevann"));
    assert_eq!(sent[0].name.as_ref(), "Margaret");
}
