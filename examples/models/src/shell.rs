//! The app around its pages: the rail of places, the runner in the top bar, the palette, the keys,
//! the panel beside a conversation and the line along the foot.

use std::cmp::Reverse;

use gpui::{Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Crumb, MenuItem, NotFound, PaletteCommand, PaletteFoot, PaletteGroup, Rail, RailEntry, RailGroup, ServerMenu,
    ServerState, Shell, ShellPage, Shortcut, ShortcutGroup, StatusItem, StatusLine, StatusTone, TopBar, icons, listen,
    now, place_commands,
};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Hand, Models};
use crate::data::format::{bytes, counted, uptime};
use crate::data::model::{Conversation, Download, DownloadState, LoadState, Loaded, RunnerStatus};
use crate::engine::Engine;
use crate::pages::{self, Page, chat, compare, discover};
use crate::{delete, settings};

impl Models {
    fn pulling(&self) -> Vec<&Download> {
        let pulls = self.engine.downloads.rows().iter();
        pulls.filter(|pull| pull.state.going()).collect()
    }

    fn ready(&self) -> Vec<&Loaded> {
        let loaded = self.engine.loaded.rows().iter();
        loaded.filter(|one| one.state == LoadState::Ready).collect()
    }

    fn places(&self, page: &Page, hand: &Hand) -> [RailGroup; 5] {
        let shown = page.place().map(|(place, _)| place);
        let place = |id: &'static str, label: &'static str, icon, words: &[&'static str]| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .icon(icon)
                .keywords(words.iter().copied())
                .active(shown == Some(id))
                .on_go(move |_, window, cx| go(window, cx))
        };
        let count = |entry: RailEntry, count: usize| if count > 0 { entry.count(count) } else { entry };
        [
            RailGroup::new(
                "library",
                [
                    place("library", "Models", icons::BOXES, &["models", "library"]),
                    place("disk", "Disk usage", icons::HARD_DRIVE, &["storage", "space"]),
                ],
            )
            .title("Library"),
            RailGroup::new(
                "get",
                [
                    place("discover", "Discover", icons::SEARCH, &["search", "pull", "hub"]),
                    count(
                        place("downloads", "Downloads", icons::ARROW_DOWN_TO_LINE, &["pulls"]),
                        self.pulling().len(),
                    ),
                ],
            )
            .title("Get models"),
            RailGroup::new(
                "use",
                [
                    place("chat", "Chat", icons::MESSAGE_SQUARE, &["conversations", "ask"]),
                    place("compare", "Compare", icons::COLUMNS_3, &["side by side"]),
                ],
            )
            .title("Use"),
            RailGroup::new(
                "run",
                [count(
                    place("runner", "Runner", icons::CPU, &["memory", "loaded", "server"]),
                    self.ready().len(),
                )],
            )
            .title("Run"),
            RailGroup::new(
                "system",
                [place(
                    "settings",
                    "Settings",
                    icons::SETTINGS,
                    &["preferences", "root", "theme"],
                )],
            )
            .title("System"),
        ]
    }

    fn trail(&self, page: &Page, hand: &Hand) -> Vec<Crumb> {
        let Some((place, label)) = page.place() else {
            return vec![Crumb::new("Not found")];
        };
        let engine = &self.engine;
        let name = match page {
            Page::Model(id) => Crumb::new(engine.name_of(id).to_owned()).code(),
            Page::Chat(Some(id)) => {
                let title = engine.conversations.get(id).map(|talk| &talk.title);
                Crumb::new(title.unwrap_or(id).clone())
            }
            Page::Compare(Some(id)) if id == compare::NEW => Crumb::new("New"),
            Page::Compare(Some(_)) => Crumb::new("Comparison"),
            _ => return vec![Crumb::new(label)],
        };
        let up = hand.go(place);
        vec![Crumb::new(label).on_click(move |_, window, cx| up(window, cx)), name]
    }

    fn actions(&self, hand: &Hand) -> PaletteGroup {
        let mut chat =
            PaletteCommand::new("new-chat", "New chat", hand.act(Self::new_chat)).icon(icons::MESSAGE_SQUARE_PLUS);
        if let Some(model) = self.default_model() {
            chat = chat.hint(model.name.clone());
        }
        let runner = match self.engine.runner.status {
            RunnerStatus::Up => PaletteCommand::new("runner-stop", "Stop the runner", hand.act(Self::turn_runner))
                .icon(icons::POWER_OFF),
            _ => {
                PaletteCommand::new("runner-start", "Start the runner", hand.act(Self::turn_runner)).icon(icons::POWER)
            }
        };
        let mut commands = vec![
            chat,
            PaletteCommand::new("pull", "Pull a model", hand.go("discover"))
                .icon(icons::ARROW_DOWN_TO_LINE)
                .keywords(["download", "discover"]),
            PaletteCommand::new(
                "compare",
                "Compare models",
                hand.go(format!("compare/{}", compare::NEW)),
            )
            .icon(icons::COLUMNS_3)
            .keywords(["side by side"]),
            runner,
        ];
        if self.engine.downloads.rows().iter().any(|pull| pull.state.ended()) {
            let clear = hand.act(|app, window, cx| app.run(window, cx, Engine::clear_ended));
            commands.push(PaletteCommand::new("clear-pulls", "Clear ended downloads", clear).icon(icons::TRASH_2));
        }
        PaletteGroup::new("Actions", commands).rank(4)
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &gpui::App) -> Vec<PaletteGroup> {
        let engine = &self.engine;
        let models = engine.models.rows();
        let open = models.iter().map(|model| {
            let words = [&model.family, &model.publisher].into_iter().chain(&model.tags);
            let words = words.cloned().chain([model.format.key().to_owned()]);
            PaletteCommand::new(
                format!("model-{}", model.id),
                model.name.clone(),
                hand.go(format!("library/{}", model.id)),
            )
            .code(model.quant.clone())
            .icon(icons::BOXES)
            .hint(bytes(model.size))
            .keywords(words)
        });
        let talk = models.iter().map(|model| {
            let id = model.id.clone();
            PaletteCommand::new(
                format!("chat-{}", model.id),
                format!("Chat with {}", model.name),
                hand.act(move |app, window, cx| app.chat_with(&id, window, cx)),
            )
            .icon(icons::MESSAGE_SQUARE_PLUS)
            .hint(model.quant.clone())
            .keywords(["new chat".to_owned(), model.family.clone()])
        });
        let mut talks: Vec<&Conversation> = engine.conversations.rows().iter().collect();
        talks.sort_by_key(|talk| Reverse(talk.time));
        let back = talks.into_iter().map(|talk| {
            PaletteCommand::new(
                format!("conversation-{}", talk.id),
                talk.title.clone(),
                hand.go(format!("chat/{}", talk.id)),
            )
            .icon(icons::MESSAGE_SQUARE)
            .hint(engine.name_of(&talk.model).to_owned())
        });
        let mut groups = place_commands(places, cx);
        groups.extend([
            self.actions(hand),
            PaletteGroup::new("Models", open).rank(5),
            PaletteGroup::new("Chat with", talk).rank(6),
            PaletteGroup::new("Conversations", back).rank(7),
        ]);
        groups.extend(demo_commands(hand, cx));
        groups
    }

    fn turn_runner(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |engine| match engine.runner_up() {
            true => engine.stop_runner(),
            false => engine.start_runner(),
        });
    }

    fn server(&self, hand: &Hand, now: i64) -> ServerMenu {
        let runner = &self.engine.runner;
        let status = runner.status;
        let (state, word) = match status {
            _ if self.engine.probing => (ServerState::Checking, "Starting"),
            RunnerStatus::Up => (ServerState::Up, "Running"),
            RunnerStatus::Down => (ServerState::Down, "Stopped"),
            RunnerStatus::Starting => (ServerState::Checking, "Starting"),
            RunnerStatus::Stopping => (ServerState::Checking, "Stopping"),
        };
        let fact = match status {
            RunnerStatus::Up => format!(
                "Up for {}, {} loaded",
                uptime((now - runner.since) as f64),
                counted(self.ready().len() as f64, "model")
            ),
            RunnerStatus::Down => "Stopped; chats cannot be answered until it starts".to_owned(),
            _ => word.to_owned(),
        };
        let turn = hand.act(Self::turn_runner);
        let turn = match status {
            RunnerStatus::Up => {
                MenuItem::action("Stop the runner", move |_, window, cx| turn(window, cx)).icon(icons::POWER_OFF)
            }
            _ => MenuItem::action("Start the runner", move |_, window, cx| turn(window, cx))
                .icon(icons::POWER)
                .disabled(status != RunnerStatus::Down),
        };
        let open = hand.go("runner");
        ServerMenu::new("server", "Local runner", state)
            .version(runner.version.clone())
            .words("Runner", word)
            .fact("runner.example.org:8400")
            .fact(fact)
            .on_check(hand.hear(|app, _: &ServerState, window, cx| app.run(window, cx, Engine::probe)))
            .item(turn)
            .item(
                MenuItem::action("Open the runner", move |_, window, cx| open(window, cx)).icon(icons::SQUARE_TERMINAL),
            )
    }

    fn status(&self, now: i64) -> StatusLine {
        let (pulling, runner) = (self.pulling(), &self.engine.runner);
        let ready: Vec<&str> = self.ready().iter().map(|one| one.model.as_str()).collect();
        let down = runner.status == RunnerStatus::Down;
        let note = if down {
            "The runner is stopped".to_owned()
        } else if pulling.is_empty() {
            format!("Runner up for {}", uptime((now - runner.since) as f64))
        } else {
            let names: Vec<&str> = pulling.iter().map(|pull| pull.name.as_str()).collect();
            format!("Pulling {}", names.join(", "))
        };
        let ready = if ready.is_empty() {
            "none".to_owned()
        } else {
            ready.join(", ")
        };
        let mut line = StatusLine::new()
            .note(note)
            .item(StatusItem::new(ready).label("loaded"));
        if pulling.iter().any(|pull| pull.state == DownloadState::Running) {
            line = line.live();
        }
        if down { line.tone(StatusTone::Warn) } else { line }
    }

    fn keys(hand: &Hand) -> Vec<Shortcut> {
        let go = |keys: &str, label: &'static str, path: &'static str| {
            Shortcut::new(keys, hand.go(path)).label(label).group("Go to")
        };
        vec![
            Shortcut::new("n", hand.act(Self::new_chat))
                .label("New chat")
                .group("Chat"),
            go("l", "Go to the models", "library"),
            go("c", "Go to the chat", "chat"),
            go("d", "Go to Discover", "discover"),
            go("r", "Go to the runner", "runner"),
        ]
    }
}

impl Render for Models {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (hand, now) = (Hand::new(cx), now(cx));
        listen("keys", Self::keys(&hand), window, cx);
        let page = Page::of(&self.frame.path);
        let places = self.places(&page, &hand);
        let commands = self.commands(&places, &hand, cx);
        let route = self.frame.path.join("/");

        let content = match pages::draw(self, &page, &hand, window, cx) {
            // the chat runs to the window's edges
            Some(parts) if matches!(page, Page::Chat(_)) => div().size_full().children(parts).into_any_element(),
            Some(parts) if page.fills() => ShellPage::new().fill().children(parts).into_any_element(),
            Some(parts) => ShellPage::new().children(parts).into_any_element(),
            None => {
                let home = hand.press(|app, _, _| app.go("library"));
                ShellPage::new()
                    .child(NotFound::new("missing", format!("#/{route}")).on_home(home))
                    .into_any_element()
            }
        };

        let (home, account) = (hand.go("library"), hand.clone());
        let rail = Rail::new("rail", "Models", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account));
        let mut shell = Shell::new("models")
            .rail(rail)
            .top(
                TopBar::new("top")
                    .trail(self.trail(&page, &hand))
                    .action(self.server(&hand, now)),
            )
            .route(route)
            .commands(commands)
            .palette(|palette| {
                palette
                    .placeholder("Go to a page, open a model or a conversation")
                    .foot(PaletteFoot::new().name("Models").mark(MARK))
            })
            .shortcut_groups([ShortcutGroup::new(
                "Chat and compare",
                [
                    ("enter", "Send the message, or run the comparison"),
                    ("shift-enter", "Break the line"),
                ],
            )])
            .foot(self.status(now));
        let talk = match &page {
            Page::Chat(Some(id)) => self.engine.conversations.get(id).cloned(),
            _ => None,
        };
        if let Some(talk) = &talk {
            let panel = pages::chat_panel(self, talk, &hand, window, cx);
            shell = shell
                .panel(panel)
                .panel_open(self.desk.panel)
                .on_panel_open_change(hand.hear(|app, open: &bool, _, _| app.desk.panel = *open));
        }
        let conversations = talk.and_then(|talk| chat::sheet(self, &talk.id, &hand));
        let entry = (page == Page::Discover)
            .then(|| discover::sheet(self, &hand, window, cx))
            .flatten();
        let section: Option<SharedString> = self.frame.settings.clone();
        div()
            .size_full()
            .child(shell.child(content))
            .children(conversations)
            .children(entry)
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(delete::question(self, &hand))
            .children(reset_question(&self.frame, &hand))
    }
}
