use gpui::{AnyElement, App, Context, Entity, Render, Window, div, point, prelude::*, px};
use sokkel_gpui::{
    Button, Contours, FlowLines, LevelBars, SettingsDialog, SettingsGroup, SettingsSection, SignIn, SignInAnswer,
    SignInIdentifier, SignInMethod, SignInServer, SignInState, SignInValues, StreetRoute, ThemePicker, desktop, icons,
    tokens,
};

use crate::stories::frame::window_buttons;
use crate::{Story, page, still};

struct Door {
    state: Entity<SignInState>,
    dress: fn(SignIn) -> SignIn,
}

impl Render for Door {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let door = SignIn::new("door", "Tidevann", &self.state)
            .mark(icons::WAVES)
            .art(FlowLines::new())
            .eyebrow("Welcome to Tidevann")
            .description("Sign in with the account of your station.")
            .facts([("instance", "tidevann.example.org"), ("version", "2.4.0")]);
        (self.dress)(door)
    }
}

fn door(user: &'static str, dress: fn(SignIn) -> SignIn, window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let state = cx.new(|cx| {
        let mut state = SignInState::new(window, cx);
        let values = SignInValues {
            user: user.into(),
            password: user.into(),
            ..Default::default()
        };
        state.set_values(values, window, cx);
        state
    });
    cx.new(|_| Door { state, dress }).into()
}

/// The door as a window without a title bar shows it, the window's buttons over the brand.
fn in_a_window(window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let door = door("", |door| door.remember(), window, cx);
    cx.new(|_| InWindow(door)).into()
}

struct InWindow(gpui::AnyView);

impl Render for InWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .child(desktop::buttons(true, self.0.clone()))
            .child(window_buttons())
    }
}

fn picker(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    page().child(div().w(px(360.0)).child(ThemePicker::new("look").system().motion()))
}

fn settings(_: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let look = ThemePicker::new("look").system().settings(cx);
    let look = SettingsSection::new("appearance", "Appearance", look).icon(icons::PALETTE);
    SettingsDialog::new("settings", [SettingsGroup::new(None, [look])])
}

fn art(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let ground = tokens(window, cx).color("brand-ground");
    div()
        .flex()
        .size_full()
        .gap(px(24.0))
        .bg(ground)
        .p(px(24.0))
        .child(div().flex_1().h_full().child(FlowLines::new()))
        .child(div().flex_1().h_full().child(FlowLines::new().seed(8)))
}

/// Cities by their seeds, one of them with its route unlit, in boxes that crop them each their way.
fn cities(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let ground = tokens(window, cx).color("brand-ground");
    let boxes = [
        StreetRoute::new(),
        StreetRoute::new().seed(11).rings(1),
        StreetRoute::new().seed(23).avenues(9).streets(7).lit(false),
    ];
    div()
        .flex()
        .size_full()
        .gap(px(24.0))
        .bg(ground)
        .p(px(24.0))
        .children(boxes.map(|art| div().flex_1().h_full().child(art)))
}

/// Arts beside each other on the ground of the brand.
fn side_by_side(arts: [AnyElement; 3], window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let ground = tokens(window, cx).color("brand-ground");
    let arts = arts.into_iter().map(|art| div().flex_1().h_full().child(art));
    div()
        .flex()
        .size_full()
        .gap(px(24.0))
        .bg(ground)
        .p(px(24.0))
        .children(arts)
}

/// Rows of bars by their seeds, one of them with other bars in another color.
fn bars(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let teal = tokens(window, cx).color("kind-teal-ink");
    let arts = [
        LevelBars::new(),
        LevelBars::new().seed(12),
        LevelBars::new().seed(21).count(28).lit(3).breathe(false).color(teal),
    ];
    side_by_side(arts.map(IntoElement::into_any_element), window, cx)
}

/// Maps by their seeds, one of them without its bright line and its grid.
fn maps(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let arts = [
        Contours::new(),
        Contours::new().seed(17),
        Contours::new().seed(33).levels(6).hills(2).lit(false).grid(false),
    ];
    side_by_side(arts.map(IntoElement::into_any_element), window, cx)
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Sign in", "Password", (1100.0, 760.0), |window, cx| {
            door("", |door| door.remember(), window, cx)
        })
        .act("typed", |s| {
            s.activate();
            s.click("Username");
            s.type_text("ada");
        }),
        Story::new("Sign in", "Refused", (1100.0, 760.0), |window, cx| {
            let dress = |door: SignIn| door.remember().error(Some("That username and password do not match."));
            door("ada", dress, window, cx)
        })
        .act("shown", |s| s.click("Show the password")),
        Story::new("Sign in", "In a window", (1100.0, 480.0), in_a_window).light_only(),
        Story::new("Sign in", "In a narrow window", (600.0, 480.0), in_a_window).light_only(),
        Story::new("Sign in", "Email", (1100.0, 760.0), |window, cx| {
            let dress = |door: SignIn| door.remember().identifier(SignInIdentifier::Email);
            door("ada", dress, window, cx)
        })
        .light_only()
        .act("no address", |s| s.click("Sign in")),
        Story::new("Sign in", "By a street route", (1100.0, 760.0), |window, cx| {
            door("", |door| door.remember().art(StreetRoute::new().seed(11)), window, cx)
        }),
        Story::new("Sign in", "Busy", (1100.0, 760.0), |window, cx| {
            door("ada", |door| door.busy(true), window, cx)
        })
        .light_only(),
        Story::new("Sign in", "Token", (1100.0, 760.0), |window, cx| {
            let dress = |door: SignIn| {
                door.method(SignInMethod::Token)
                    .server(SignInServer::Typed)
                    .alternatives([Button::new("passkey", "Use a passkey").outline().icon(icons::KEY_ROUND)])
                    .footer("No account? Ask the one who runs your station.")
            };
            door("", dress, window, cx)
        }),
        Story::new("Sign in", "Server found", (1100.0, 760.0), |window, cx| {
            let dress = |door: SignIn| {
                let answer = SignInAnswer::Answered(Some("2.4.0".into()));
                door.server(SignInServer::Found)
                    .facts([("station", "Harbor")])
                    .probe("https://harbor.example.org", answer)
                    .resizable()
            };
            door("ada", dress, window, cx)
        })
        .light_only()
        .act("another", |s| {
            s.activate();
            s.click("Connect to a different server");
        })
        .act("narrow", |s| {
            let seam = s.find("Brand pane width").center();
            s.drag(seam, point(px(100.0), seam.y));
        }),
        Story::new("Sign in", "Server asked", (1100.0, 760.0), |window, cx| {
            let dress = |door: SignIn| {
                door.server(SignInServer::Looking)
                    .facts([("station", "Harbor")])
                    .probe("https://harbor.example.org", SignInAnswer::Asking)
            };
            door("ada", dress, window, cx)
        })
        .light_only(),
        Story::new("Sign in", "Server silent", (390.0, 760.0), |window, cx| {
            let dress = |door: SignIn| {
                door.server(SignInServer::Typed)
                    .ready(false)
                    .facts([("station", "Harbor")])
                    .probe("https://harbor.example.org", SignInAnswer::Silent)
            };
            door("ada", dress, window, cx)
        })
        .phone()
        .light_only(),
        Story::new("Sign in", "Phone", (390.0, 760.0), |window, cx| {
            door("", |door| door.remember(), window, cx)
        })
        .phone(),
        Story::new("Flow lines", "Seeds", (1000.0, 420.0), |_, cx| still(cx, art)),
        Story::new("Street route", "Seeds", (1100.0, 420.0), |_, cx| still(cx, cities)),
        Story::new("Level bars", "Seeds", (1100.0, 340.0), |_, cx| still(cx, bars)),
        Story::new("Contours", "Seeds", (1100.0, 480.0), |_, cx| still(cx, maps)),
        Story::new("Sign in", "By contours", (1100.0, 760.0), |window, cx| {
            door("", |door| door.remember().art(Contours::new()), window, cx)
        })
        .light_only(),
        Story::new("Theme picker", "Rows", (456.0, 460.0), |_, cx| still(cx, picker)).act("open", |s| s.click("Theme")),
        Story::new("Theme picker", "Settings", (1000.0, 640.0), |_, cx| still(cx, settings)),
    ]
}
