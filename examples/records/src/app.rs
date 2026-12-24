//! The app's state and its frame: the rail of its pages, the server's menu, the banner while the
//! server does not answer, and the page the address names.

use std::time::Duration;

use gpui::{AnyElement, App, Context, Render, Task, Window, prelude::*, px};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{
    ApiSent, Banner, BannerTone, Button, ControlSize, Crumb, MenuItem, NotFound, Rail, RailEntry, RailGroup,
    ServerMenu, ServerState, Shell, ShellPage, ShortcutGroup, StatusLine, Toast, TopBar, icons, now, zone,
};
use tidevann_shared::backend::LATENCY;
use tidevann_shared::{Demo, Frame, MARK, account_menu, reset_question};

use crate::data::backend::{self, Backend, Failure, ME, ReceiptState, SERVER};
use crate::pages::{self, palette, settings};
use crate::parts::{failed, statuses, told};

pub type Hand = tidevann_shared::Hand<Records>;

/// How long the server takes to say that it answers.
const PROBE: Duration = Duration::from_millis(600);

/// What the person set, kept for the next start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The next form opens reporting from the place the last one was filed for.
    pub keep_place: bool,
    pub last_place: Option<String>,
    /// The count grid's questions stand in columns.
    pub questions_across: bool,
    pub response_width: f32,
    pub source_width: f32,
    pub presets_folded: bool,
    pub presets_width: f32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            keep_place: true,
            last_place: None,
            questions_across: false,
            response_width: 576.0,
            source_width: 576.0,
            presets_folded: false,
            presets_width: 288.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    server: backend::Kept,
    sent: Vec<ApiSent>,
}

pub struct Records {
    pub frame: Frame,
    pub backend: Backend,
    pub server: ServerState,
    pub prefs: Prefs,
    /// What the playground sent, the newest first.
    pub sent: Vec<ApiSent>,
    pub open: pages::Open,
    pub register: pages::Register,
    /// The page `open` is the state of: a new one opens as it starts.
    mounted: Option<String>,
    probing: Option<Task<()>>,
}

impl Demo for Records {
    const NAME: &'static str = "records";
    const THEMES: &'static [&'static str] = &["tidevann", "indigo", "paper", "contrast", "terminal", "steel", "ember"];
    type Kept = Kept;

    fn init(cx: &mut App) {
        sokkel_gpui::set_statuses(cx, statuses());
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut app = Self {
            frame: Frame::new("appearance", window, cx),
            backend: Backend::seeded(now(cx), &zone(cx)),
            server: ServerState::Checking,
            prefs: Prefs::default(),
            sent: Vec::new(),
            open: pages::Open::plain(),
            register: pages::Register::default(),
            mounted: None,
            probing: None,
        };
        app.check(cx);
        app
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            server: self.backend.kept(),
            sent: self.sent.clone(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.sent = kept.sent;
        self.backend.restore(kept.server);
        self.mounted = None;
        self.check(cx);
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        if section == "forms" {
            self.prefs.keep_place = true;
        }
    }
}

impl Records {
    /// Asks the server whether it answers.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        self.server = ServerState::Checking;
        self.probing = Some(cx.spawn(async move |app, cx| {
            cx.background_executor().timer(PROBE).await;
            app.update(cx, |app, cx| {
                app.server = if app.backend.down {
                    ServerState::Down
                } else {
                    ServerState::Up
                };
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn go_to(&mut self, path: &str) {
        self.frame.go(path);
    }

    /// Asks something of the server, which answers after the wait a request takes; `then` hears it.
    pub fn ask<T: 'static>(
        &mut self,
        request: impl FnOnce(&mut Backend, i64) -> Result<T, Failure> + 'static,
        then: impl FnOnce(&mut Self, Result<T, Failure>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |app, cx| {
            cx.background_executor().timer(Duration::from_millis(LATENCY)).await;
            app.update_in(cx, |app, window, cx| {
                let answer = request(&mut app.backend, now(cx));
                then(app, answer, window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Sends every received response on to the register, and says how it went.
    pub fn send_all_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(
            Backend::forward_all,
            |_, answer, window, cx| {
                match answer {
                    Ok((0, 0)) => Toast::new("Nothing waits to be sent on"),
                    Ok((taken, refused)) => told(
                        format!("{} sent on to the register", taken + refused),
                        if refused == 0 {
                            "The register took them all.".to_owned()
                        } else {
                            format!("{refused} refused; each receipt says why.")
                        },
                    ),
                    Err(why) => failed("Nothing was sent on", why.to_string()),
                }
                .show(window, cx);
            },
            window,
            cx,
        );
    }

    /// How many responses wait to be sent on.
    pub fn waiting(&self) -> usize {
        self.held(ReceiptState::Received)
    }

    pub fn held(&self, state: ReceiptState) -> usize {
        let all = self.backend.receipts.rows().iter();
        all.filter(|receipt| receipt.state == state).count()
    }

    /// Opens the page the address names as it starts, once: choosing a place on the map or a state
    /// to list keeps the page.
    fn mount(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = &self.frame.path;
        let page = match path.first().map(String::as_str) {
            Some("places") => "places".to_owned(),
            Some("responses") if path.get(1).is_none_or(|id| id == "in") => "responses".to_owned(),
            _ => path.join("/"),
        };
        if self.mounted.as_ref() != Some(&page) {
            self.mounted = Some(page);
            self.open = pages::Open::at(self, window, cx);
        }
    }

    fn places(&self, hand: &Hand) -> [RailGroup; 3] {
        let page = match self.frame.page() {
            "" => "overview",
            page => page,
        };
        let entry = |id: &'static str, label: &'static str, says: &'static str, icon| {
            let go = hand.go(if id == "overview" { "" } else { id });
            RailEntry::new(id, label)
                .description(says)
                .icon(icon)
                .active(page == id)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let responses = entry("responses", "Responses", "What was filed", icons::INBOX);
        let responses = match self.waiting() {
            0 => responses,
            waiting => responses.count(waiting),
        };
        [
            RailGroup::new(
                "records",
                [
                    entry("overview", "Overview", "What waits for review", icons::LAYOUT_DASHBOARD),
                    entry("forms", "Forms", "Start a record", icons::CLIPBOARD_LIST),
                    responses,
                    entry("people", "Households", "Who the survey follows", icons::USERS)
                        .keywords(["people", "register"]),
                    entry("places", "Places", "Regions and sites", icons::MAP_PIN).keywords(["map", "hierarchy"]),
                ],
            ),
            RailGroup::new(
                "server",
                [
                    entry("playground", "Playground", "Try the API", icons::BRACES),
                    entry("server", "Server", "What the server offers", icons::SERVER_COG),
                    entry(
                        "health",
                        "Metadata health",
                        "Names, codes and translations",
                        icons::HEART_PULSE,
                    ),
                ],
            )
            .title("Server"),
            RailGroup::new(
                "system",
                [
                    entry("settings", "Settings", "Look, forms, demo server", icons::SETTINGS)
                        .keywords(["preferences", "theme"]),
                ],
            ),
        ]
    }

    fn server_menu(&self, hand: &Hand) -> ServerMenu {
        let (offers, demo) = (hand.go("server"), hand.go("settings/demo"));
        let menu = ServerMenu::new("server", SERVER.name, self.server.clone())
            .fact(SERVER.address)
            .fact("Serves forms, places, households and responses")
            .fact("Keeps every response it receives")
            .on_check(hand.hear(|app, _: &ServerState, _, cx| app.check(cx)))
            .item(
                MenuItem::action("What this server offers", move |_, window, cx| offers(window, cx))
                    .icon(icons::SERVER_COG),
            )
            .item(
                MenuItem::action("Demo server settings", move |_, window, cx| demo(window, cx)).icon(icons::SETTINGS),
            );
        if matches!(self.server, ServerState::Up) {
            menu.version(SERVER.version)
        } else {
            menu
        }
    }
}

impl Render for Records {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.mount(window, cx);
        let hand = Hand::new(cx);
        let places = self.places(&hand);
        let title = match self.frame.page() {
            "" => Some("Overview"),
            "forms" => Some("Forms"),
            "responses" => Some("Responses"),
            "people" => Some("Households"),
            "places" => Some("Places"),
            "playground" => Some("Playground"),
            "server" => Some("Server"),
            "health" => Some("Metadata health"),
            _ => None,
        };
        let page: AnyElement = match title {
            Some(_) => pages::draw(self, &hand, window, cx),
            None => {
                let address = format!("#/{}", self.frame.path.join("/"));
                let home = hand.press(|app, _, _| app.go_to(""));
                ShellPage::new()
                    .child(NotFound::new("missing", address).on_home(home))
                    .into_any_element()
            }
        };
        let (home, account) = (hand.go(""), hand.clone());
        let rail = Rail::new("rail", "Records", places.clone())
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, ME, &account).location(SERVER.address));
        let trail = [
            Crumb::new("juniper")
                .code()
                .on_click(hand.press(|app, _, _| app.go_to(""))),
            Crumb::new(title.unwrap_or("Not found")),
        ];
        let top = TopBar::new("top").trail(trail).action(self.server_menu(&hand));
        let mut shell = Shell::new("records")
            .rail(rail)
            .top(top)
            .route(self.frame.path.join("/"))
            .commands(palette::commands(&places, &hand, cx))
            .palette(palette::dress(&hand))
            .shortcut_groups([ShortcutGroup::new(
                "Forms",
                [
                    ("tab", "Move to the next field"),
                    ("enter", "Save a count and move down"),
                ],
            )])
            .child(page);
        if let Some(note) = pages::foot(self, cx) {
            shell = shell.foot(StatusLine::new().note(note));
        }
        if matches!(self.server, ServerState::Down) {
            let again = Button::new("check-again", "Check again")
                .size(ControlSize::Sm)
                .outline()
                .on_click(hand.press(|app, _, cx| app.check(cx)));
            let words = "The server is not answering. What is shown was read before it stopped; nothing can be filed or \
                         sent on.";
            shell = shell.banner(Banner::new("down", words).tone(BannerTone::Critical).action(again));
        }
        gpui::div()
            .size_full()
            .child(shell)
            .children(
                self.frame
                    .settings
                    .clone()
                    .map(|section| settings::draw(self, section, &hand, cx)),
            )
            .children(pages::question(self, &hand))
            .children(reset_question(&self.frame, &hand))
    }
}
