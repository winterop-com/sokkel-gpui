//! What stands around the pages: the strip and the conversations beside it, the trail with its
//! search, the palette and the window's keys.

use gpui::{Context, IntoElement, Render, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    ChannelEntry, ChannelList, ChannelPlace, ChannelSection, Crumb, Moved, PaletteCommand, PaletteFilter, PaletteGroup,
    Rail, RailEntry, RailGroup, Search, SearchGroup, SearchHit, Shell, Shortcut, TopBar, icons, listen, now,
    place_commands,
};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Asked, Chat, Hand, Place};
use crate::model::{Channel, Kind, ME, Talks};
use crate::{dialogs, pages, panel, settings};

/// How many of each kind the search at the top lists.
const LISTED: usize = 5;

impl Chat {
    fn strip(&self, hand: &Hand) -> [RailGroup; 2] {
        let place = self.place();
        let entry = |path: &str, label: &'static str, icon, active| {
            let go = hand.go(path);
            RailEntry::new(path.to_owned(), label)
                .icon(icon)
                .active(active)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let home = matches!(place, Place::Talk { .. } | Place::Threads | Place::Saved);
        let mut places = vec![
            entry(&format!("c/{}", self.last), "Home", icons::HOUSE, home),
            entry(
                "people",
                "People",
                icons::USERS,
                matches!(place, Place::People | Place::Profile(_)),
            ),
            entry("search", "Search", icons::SEARCH, place == Place::Search),
        ];
        if let Some(call) = &self.live.call {
            let on = entry("call", "Call", icons::PHONE, place == Place::Call);
            places.push(on.count(call.joined.len() + 1));
        }
        let settings =
            entry("settings", "Settings", icons::SETTINGS, false).description("Conversations, teammates, look");
        [RailGroup::new("places", places), RailGroup::new("system", [settings])]
    }

    fn conversations(&self, hand: &Hand) -> ChannelList {
        let entry = |channel: &&Channel| {
            let unread = self.talks.unread(channel);
            let (id, name) = (channel.id.clone(), channel.name.clone());
            let entry = match channel.kind {
                Kind::Channel => ChannelEntry::channel(id, name),
                Kind::Private => ChannelEntry::private(id, name),
                Kind::Direct => ChannelEntry::direct(id, name).presence(self.live.presence(&channel.name)),
            };
            entry
                .unread(unread.messages > 0)
                .mentions(unread.mentions)
                .muted(channel.muted)
        };
        let moves = |put: fn(&mut Talks, usize, usize)| {
            hand.hear(move |app, to: &Moved, _, _| put(&mut app.talks, to.from, to.to))
        };
        let starred = self.talks.starred();
        let starred = (!starred.is_empty()).then(|| {
            ChannelSection::new("starred", "Starred", starred.iter().map(entry))
                .icon(icons::STAR)
                .on_move(moves(Talks::move_star))
        });
        let channels = ChannelSection::new("channels", "Channels", self.talks.plain(false).iter().map(entry))
            .icon(icons::HASH)
            .on_add(hand.act(|app, _, _| app.asked = Some(Asked::NewChannel)))
            .on_move(moves(Talks::move_channel));
        let direct = ChannelSection::new("direct", "Direct messages", self.talks.plain(true).iter().map(entry))
            .icon(icons::MESSAGES_SQUARE);
        let threads = self.talks.my_threads();
        let replies = threads.iter().map(|thread| thread.fresh(self.threads_read)).sum();
        let active = match self.place() {
            Place::Talk { id, .. } => Some(id.into()),
            Place::Threads => Some("threads".into()),
            Place::Saved => Some("saved".into()),
            _ => None,
        };
        ChannelList::new("conversations", starred.into_iter().chain([channels, direct]))
            .title("Tidevann")
            .find()
            .places([
                ChannelPlace::new("threads", "Threads", icons::MESSAGES_SQUARE).count(replies),
                ChannelPlace::new("saved", "Saved", icons::BOOKMARK),
            ])
            .active(active)
            .on_select(hand.hear(|app, id: &SharedString, _, _| match id.as_ref() {
                "threads" | "saved" => app.go(id),
                _ => app.go(&format!("c/{id}")),
            }))
    }

    fn commands(&self, strip: &[RailGroup], hand: &Hand, cx: &Context<Self>) -> Vec<PaletteGroup> {
        let here = self.open().map(|channel| {
            let title = channel.title();
            let label = match self.on_call(&channel.id) {
                true => "Back to the call".to_owned(),
                false => format!("Start a call in {title}"),
            };
            let id = channel.id.clone();
            let call = hand.act(move |app, _, cx| app.call(&id, cx));
            PaletteGroup::new(title, [PaletteCommand::new("call", label, call).icon(icons::PHONE)])
        });
        let new = hand.act(|app, _, _| app.asked = Some(Asked::NewChannel));
        let read = hand.act(|app, _, cx| app.talks.read_all(now(cx)));
        let keys = hand.act(|app, _, _| app.frame.shortcuts = true);
        let own = [
            PaletteCommand::new("new-channel", "New channel", new).icon(icons::PLUS),
            PaletteCommand::new("read-all", "Mark all as read", read).icon(icons::CHECK_CHECK),
            PaletteCommand::new("shortcuts", "Keyboard shortcuts", keys).icon(icons::KEYBOARD),
        ];
        let talks = self.talks.channels.rows().iter().map(|channel| {
            let icon = match channel.kind {
                Kind::Private => icons::LOCK,
                Kind::Direct => icons::MESSAGE_SQUARE,
                Kind::Channel => icons::HASH,
            };
            let go = hand.go(format!("c/{}", channel.id));
            PaletteCommand::new(format!("go-{}", channel.id), channel.title(), go).icon(icon)
        });
        let lists = [
            ("threads", "Threads", icons::MESSAGES_SQUARE),
            ("saved", "Saved", icons::BOOKMARK),
        ];
        let lists = lists.map(|(path, label, icon)| {
            let go = hand.go(path);
            RailEntry::new(path, label)
                .icon(icon)
                .on_go(move |_, window, cx| go(window, cx))
        });
        let mut places = strip.to_vec();
        places.push(RailGroup::new("lists", lists));
        let places = place_commands(&places, cx).into_iter();
        here.into_iter()
            .chain([
                PaletteGroup::new("Chat", own),
                PaletteGroup::new("Conversations", talks),
            ])
            .chain(places.map(|group| group.title("Go to")))
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn keys(&self, hand: &Hand) -> Vec<Shortcut> {
        let home = format!("c/{}", self.last);
        let going = [
            ("g h", home.as_str(), "Go to Home"),
            ("g t", "threads", "Go to Threads"),
            ("g s", "saved", "Go to Saved"),
            ("g p", "people", "Go to People"),
        ];
        going
            .map(|(keys, path, label)| Shortcut::new(keys, hand.go(path)).label(label).group("Going"))
            .into()
    }

    fn top(&self, hand: &Hand) -> TopBar {
        let crumb = |label: &str, path: String| {
            let go = hand.go(path);
            Crumb::new(label.to_owned()).on_click(move |_, window, cx| go(window, cx))
        };
        let label = match self.place() {
            Place::Talk { id, .. } => self.talks.title(&id),
            Place::Threads => "Threads".to_owned(),
            Place::Saved => "Saved".to_owned(),
            Place::People => "People".to_owned(),
            Place::Profile(person) => person.name.to_owned(),
            Place::Search => "Search".to_owned(),
            Place::Call => "Call".to_owned(),
            Place::Missing => "Not found".to_owned(),
        };
        let mut trail = vec![crumb("Chat", format!("c/{}", self.last))];
        if matches!(self.place(), Place::Profile(_)) {
            trail.push(crumb("People", "people".to_owned()));
        }
        trail.push(Crumb::new(label));
        let ask = hand.clone();
        let search = Search::new("search", move |query, cx| {
            let found = ask.read(cx, |app| pages::searched(&app.talks, query, &app.clock(cx)));
            let found = found.unwrap_or_default().into_iter();
            let some = found.filter(|group| !group.results.is_empty()).map(|group| {
                let total = group.results.len();
                let results = group.results.into_iter().take(LISTED);
                SearchGroup::new(group.kind, group.title, results).total(total)
            });
            Task::ready(Ok(some.collect()))
        })
        .placeholder("Search Tidevann")
        .on_open(hand.hear(|app, hit: &SearchHit, _, cx| app.open_found(hit, cx)))
        .on_see_all(hand.hear(|app, query: &SharedString, _, _| app.search(query)));
        TopBar::new("top").trail(trail).search(search)
    }
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.settle(window, cx);
        let hand = Hand::new(cx);
        listen("keys", self.keys(&hand), window, cx);
        let strip = self.strip(&hand);
        let commands = self.commands(&strip, &hand, cx);
        let (home, account) = (hand.go(format!("c/{}", self.last)), hand.clone());
        let rail = Rail::new("rail", "Chat", strip)
            .strip()
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .foot(move |room, _, _| account_menu(room, ME, &account));
        // the search's address follows what is typed, which goes nowhere
        let route = match self.frame.page() {
            "search" => "search".to_owned(),
            _ => self.frame.path.join("/"),
        };
        let mut shell = Shell::new("chat")
            .rail(rail)
            .channels(self.conversations(&hand))
            .top(self.top(&hand))
            .route(route)
            .shortcuts_open(self.frame.shortcuts)
            .on_shortcuts_open_change(hand.hear(|app, open: &bool, _, _| app.frame.shortcuts = *open))
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms));
        if let Some(panel) = panel::draw(self, &hand, window, cx) {
            shell = shell
                .panel(panel)
                .panel_open(self.panel_open())
                .on_panel_open_change(hand.hear(|app, open: &bool, _, _| app.show_panel(*open)));
        }
        let page = pages::draw(self, &hand, window, cx);
        let section = self.frame.settings.clone();
        let settings = section.map(|section| settings::draw(self, section, &hand, cx));
        div()
            .size_full()
            .child(shell.child(page))
            .children(settings)
            .children(dialogs::draw(self, &hand))
            .children(reset_question(&self.frame, &hand))
    }
}
