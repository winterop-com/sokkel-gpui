//! The screens that make an account: sign-up and the setup of a new installation.

use gpui::{App, Context, Entity, Render, SharedString, Window, prelude::*};
use sokkel_gpui::{
    Button, FlowLines, IssuePlacement, LevelBars, Setup, SignUp, SignUpField, SignUpState, SignUpValues, icons,
};

use crate::Story;

const TAKEN: &str = "That address already has an account.";

struct Making {
    state: Entity<SignUpState>,
    dress: fn(SignUp) -> SignUp,
}

impl Render for Making {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let page = SignUp::new("sign-up", "Tidevann", &self.state)
            .mark(icons::WAVES)
            .facts([("instance", "tidevann.example.org"), ("version", "2.4.0")])
            .eyebrow("Welcome to Tidevann");
        (self.dress)(page)
    }
}

fn typed(name: &'static str, own: &[(&'static str, &'static str)]) -> SignUpValues {
    if name.is_empty() {
        return SignUpValues::default();
    }
    let own = own.iter().map(|(id, value)| (SharedString::from(*id), (*value).into()));
    SignUpValues {
        fields: own.collect(),
        name: name.into(),
        email: format!("{}@example.org", name.to_lowercase()).into(),
        password: "tidewater-2".into(),
    }
}

fn state(values: SignUpValues, window: &mut Window, cx: &mut App) -> Entity<SignUpState> {
    cx.new(|cx| {
        let mut state = SignUpState::new(window, cx);
        state.set_values(values, window, cx);
        state
    })
}

fn sign_up(name: &'static str, dress: fn(SignUp) -> SignUp, window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let state = state(typed(name, &[]), window, cx);
    cx.new(|_| Making { state, dress }).into()
}

struct Installing {
    state: Entity<SignUpState>,
    refused: bool,
}

impl Render for Installing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let service = SignUpField::new("service", "Name")
            .placeholder("Tidevann")
            .help("Shown on the sign-in screen.")
            .icon(icons::TAG);
        let address = SignUpField::new("address", "Address")
            .mono()
            .placeholder("https://tidevann.example.org")
            .icon(icons::GLOBE)
            .check(|value, _| {
                (!value.trim().starts_with("https://")).then(|| "Enter an address that starts with https://".into())
            });
        let error = "The database did not answer. Check that it is running and try again.";
        let page = Setup::new("setup", "Tidevann", &self.state)
            .mark(icons::WAVES)
            .facts([("version", "2.4.0")])
            .fields([service, address])
            .error(self.refused.then_some(error));
        match self.refused {
            true => page.art(FlowLines::new().seed(4)),
            false => page
                .art(FlowLines::new().seed(15))
                .eyebrow("Welcome to Tidevann")
                .description("Name this installation and make the first account, which can invite the others."),
        }
    }
}

fn setup(refused: bool, window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let own = [("service", "Tidevann"), ("address", "https://tidevann.example.org")];
    let values = typed(if refused { "Margaret" } else { "" }, &own);
    let state = state(values, window, cx);
    cx.new(|_| Installing { state, refused }).into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Sign up", "Empty", (1100.0, 760.0), |window, cx| {
            let dress = |page: SignUp| {
                page.art(LevelBars::new().seed(12))
                    .description("Make an account to follow the runs of the harbor.")
                    .on_sign_in(|_, _, _| {})
            };
            sign_up("", dress, window, cx)
        })
        .act("sent", |s| {
            s.activate();
            s.keys("enter");
        })
        .act("left", |s| {
            s.activate();
            s.type_text("Ada");
            s.keys("tab");
            s.type_text("ada");
            s.keys("tab");
            s.type_text("tidewater");
            s.click("Show the password");
        }),
        Story::new("Sign up", "Taken", (1100.0, 760.0), |window, cx| {
            let dress = |page: SignUp| {
                page.art(LevelBars::new().seed(5))
                    .issues([("email", TAKEN)])
                    .on_sign_in(|_, _, _| {})
            };
            sign_up("Ada", dress, window, cx)
        }),
        Story::new("Sign up", "Issue in a mark", (1100.0, 760.0), |window, cx| {
            let dress = |page: SignUp| {
                page.art(LevelBars::new().seed(5))
                    .issues([("email", TAKEN)])
                    .issue_placement(IssuePlacement::Mark)
                    .icons(false)
            };
            sign_up("Ada", dress, window, cx)
        })
        .light_only(),
        Story::new("Sign up", "Busy", (1100.0, 760.0), |window, cx| {
            sign_up("Linus", |page| page.art(LevelBars::new()).busy(true), window, cx)
        }),
        Story::new("Sign up", "Own field", (1100.0, 860.0), |window, cx| {
            let dress = |page: SignUp| {
                page.art(LevelBars::new().seed(21).lit(0))
                    .fields([SignUpField::new("station", "Station").optional().icon(icons::MAP_PIN)])
                    .fields_title("Your place of work")
                    .account_title("Your account")
                    .alternatives([Button::new("passkey", "Use a passkey").outline().icon(icons::KEY_ROUND)])
                    .on_sign_in(|_, _, _| {})
                    .footer("The person who runs your station must approve the account.")
            };
            sign_up("Grace", dress, window, cx)
        })
        .light_only(),
        Story::new("Sign up", "Phone", (390.0, 760.0), |window, cx| {
            let dress = |page: SignUp| page.ask_name(false).min_length(12).on_sign_in(|_, _, _| {});
            sign_up("", dress, window, cx)
        })
        .phone(),
        Story::new("Setup", "Fresh", (1100.0, 900.0), |window, cx| setup(false, window, cx)).act("sent", |s| {
            s.activate();
            s.type_text("Tidevann");
            s.keys("tab");
            s.type_text("tidevann.example.org");
            s.keys("enter");
        }),
        Story::new("Setup", "Refused", (1100.0, 960.0), |window, cx| {
            setup(true, window, cx)
        }),
    ]
}
