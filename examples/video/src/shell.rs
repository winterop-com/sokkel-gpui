//! The site around its pages: the rail of its places, the top bar's search, the palette, and the
//! page the address names.

use std::time::Duration;

use gpui::{Context, IntoElement, Render, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    Crumb, Icon, PaletteCommand, PaletteFilter, PaletteGroup, PaletteSearch, Rail, RailEntry, RailGroup, RailMode,
    SearchField, SearchGroup, SearchHit, SearchResult, Shell, ShellPage, Tokens, TopBar, icons, now, place_commands,
    tokens,
};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Hand, VideoSite};
use crate::catalog::{VIEWER, channel_by_id, video_by_id};
use crate::clips::Stills;
use crate::data::WATCH_LATER;
use crate::format::{plural, short};
use crate::pages;
use crate::parts::nowhere;
use crate::{dialogs, search, settings};

/// How many videos the palette lists of those it finds.
const LISTED: usize = 6;

/// The pages the rail goes to.
fn label_of(page: &str) -> Option<&'static str> {
    Some(match page {
        "home" => "Home",
        "subscriptions" => "Subscriptions",
        "library" => "Library",
        "history" => "History",
        WATCH_LATER => "Watch later",
        "liked" => "Liked videos",
        "playlists" => "Playlists",
        "downloads" => "Downloads",
        "settings" => "Settings",
        _ => return None,
    })
}

impl VideoSite {
    fn places(&self, hand: &Hand, t: &Tokens) -> [RailGroup; 4] {
        let at = self.frame.page();
        let entry = |id: &'static str, icon: Icon| {
            let go = hand.go(if id == "home" { "" } else { id });
            let active = match id {
                "home" => at.is_empty(),
                "playlists" => matches!(at, "playlists" | "playlist"),
                id => at == id,
            };
            RailEntry::new(id, label_of(id).unwrap_or(id))
                .icon(icon)
                .active(active)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let later = self.keeps.later().map_or(0, |list| list.videos.len());
        let here = self.frame.path.get(1).filter(|_| at == "channel");
        let followed = self.keeps.followed().into_iter().map(|channel| {
            let go = hand.go(format!("channel/{}", channel.id));
            RailEntry::new(format!("channel-{}", channel.id), channel.name)
                .dot(channel.color.fill(t))
                .active(here.is_some_and(|id| id == channel.id))
                .keywords(["channel", channel.handle])
                .on_go(move |_, window, cx| go(window, cx))
        });
        [
            RailGroup::new(
                "browse",
                [
                    entry("home", icons::HOUSE).description("Videos picked for you, by topic"),
                    entry("subscriptions", icons::USERS).description("The latest from the channels you follow"),
                    entry("library", icons::LIBRARY_BIG).description("Everything you keep, in one place"),
                ],
            ),
            RailGroup::new(
                "yours",
                [
                    entry("history", icons::HISTORY),
                    entry(WATCH_LATER, icons::CLOCK).count(later),
                    entry("liked", icons::THUMBS_UP).count(self.keeps.liked().len()),
                    entry("playlists", icons::LIST_VIDEO).count(self.keeps.own_lists().count()),
                    entry("downloads", icons::DOWNLOAD).count(self.keeps.downloads.rows().len()),
                ],
            )
            .title("You"),
            RailGroup::new("following", followed.collect::<Vec<_>>()).title("Following"),
            RailGroup::new(
                "system",
                [entry("settings", icons::SETTINGS)
                    .description("Playback, captions, look")
                    .keywords(["preferences", "captions", "quality"])],
            ),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &gpui::App) -> Vec<PaletteGroup> {
        let lists = self.keeps.own_lists().map(|list| {
            let go = hand.go(format!("playlist/{}", list.id));
            PaletteCommand::new(format!("playlist-{}", list.id), list.name.clone(), go)
                .icon(icons::LIST_VIDEO)
                .hint(plural(list.videos.len(), "video"))
                .keywords(["playlist"])
        });
        let turn = |id: &'static str, on: bool, words: [&'static str; 2], icon: Icon, act: fn(&mut Self)| {
            let label = if on { words[0] } else { words[1] };
            PaletteCommand::new(id, label, hand.act(move |app, _, _| act(app))).icon(icon)
        };
        let prefs = &self.prefs;
        let player = [
            turn(
                "autoplay",
                prefs.autoplay,
                ["Turn autoplay off", "Turn autoplay on"],
                icons::PLAY,
                |app| app.prefs.autoplay = !app.prefs.autoplay,
            )
            .keywords(["next", "up next"]),
            turn(
                "theater",
                prefs.theater,
                ["Leave theater mode", "Theater mode"],
                icons::RECTANGLE_HORIZONTAL,
                |app| app.prefs.theater = !app.prefs.theater,
            ),
            turn(
                "stats",
                prefs.stats,
                ["Hide the stats", "Show the stats"],
                icons::ACTIVITY,
                |app| app.prefs.stats = !app.prefs.stats,
            ),
            PaletteCommand::new("clear-history", "Clear watch history", hand.go("history/clear"))
                .icon(icons::TRASH_2)
                .keywords(["history"]),
        ];
        let watched = self.playing.as_ref().map(|playing| playing.video);
        watched
            .map(|video| pages::watch::commands(self, video, hand))
            .into_iter()
            .chain(place_commands(places, cx).into_iter().map(|group| group.title("Go to")))
            .chain([
                PaletteGroup::new("Playlists", lists.collect::<Vec<_>>()).rank(4),
                PaletteGroup::new("Player", player).rank(6),
            ])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn trail(&self, hand: &Hand) -> Vec<Crumb> {
        let up = |label: &'static str, path: String| {
            let go = hand.go(path);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let mut path = self.frame.path.iter().map(String::as_str);
        let (page, id) = (path.next().unwrap_or("home"), path.next().unwrap_or(""));
        match page {
            "watch" if let Some(video) = video_by_id(id) => {
                let channel = video.channel();
                vec![
                    up(channel.name, format!("channel/{}", channel.id)),
                    Crumb::new(video.title),
                ]
            }
            "channel" if let Some(channel) = channel_by_id(id) => vec![Crumb::new(channel.name)],
            "playlist" => {
                let list = self.keeps.playlists.get(id);
                let name = list.map_or("Playlist".to_owned(), |list| list.name.clone());
                vec![up("Playlists", "playlists".to_owned()), Crumb::new(name)]
            }
            "search" => vec![Crumb::new("Search")],
            page => vec![Crumb::new(label_of(page).unwrap_or("Not found"))],
        }
    }

    /// The page the address names.
    fn page(&mut self, hand: &Hand, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let path = self.frame.path.clone();
        let mut parts = path.iter().map(String::as_str);
        let (page, id, more) = (
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
        );
        let address = path.join("/");
        let at = now(cx);
        let content = match page {
            "" => pages::home::draw(self, hand),
            "watch" => match video_by_id(id) {
                Some(video) => return pages::watch::draw(self, video, hand, window, cx),
                None => return nowhere("video", &address, hand).into_any_element(),
            },
            "channel" => match channel_by_id(id) {
                Some(channel) => pages::channel::draw(self, channel, more == "about", hand, &tokens(window, cx)),
                None => return nowhere("channel", &address, hand).into_any_element(),
            },
            "subscriptions" => pages::subscriptions::draw(self, hand),
            "library" => pages::library::draw(self, at, hand),
            "history" => pages::history::draw(self, hand, cx),
            "liked" => pages::liked::draw(self, hand),
            "playlists" => pages::playlists::draw(self, at, hand),
            "downloads" => pages::downloads::draw(self, hand),
            "search" => pages::search::draw(self, hand),
            WATCH_LATER | "playlist" => {
                let id = if page == WATCH_LATER { WATCH_LATER } else { id };
                match self.keeps.playlists.get(id).cloned() {
                    Some(list) => pages::playlist::draw(self, &list, hand, window, cx),
                    None => return nowhere("playlist", &address, hand).into_any_element(),
                }
            }
            _ => return nowhere("page", &address, hand).into_any_element(),
        };
        content.into_any_element()
    }

    /// What stands over the page: a dialog of its own, or one any page opens.
    fn over(&self, hand: &Hand, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if let Some(dialog) = dialogs::draw(self, hand, window, cx) {
            return Some(dialog);
        }
        let list = self.frame.path.get(1).and_then(|id| self.keeps.playlists.get(id));
        match self.frame.page() {
            "subscriptions" if self.open.managing => Some(pages::subscriptions::manage(self, hand).into_any_element()),
            "history" if self.open.clearing => Some(pages::history::question(hand).into_any_element()),
            "playlist" if self.open.deleting => Some(pages::playlist::question(list?, hand).into_any_element()),
            _ => None,
        }
    }
}

/// What the palette finds as one types: videos by their words, and channels.
fn finder(stills: Stills, hand: &Hand) -> PaletteSearch {
    let ask = move |query: &SharedString, _: &mut gpui::App| {
        let (videos, channels) = search::glance(query);
        let count = videos.len();
        let videos = videos.into_iter().take(LISTED).map(|video| {
            let stills = stills.clone();
            SearchResult::new(video.id, video.title)
                .detail(SharedString::from(video.channel().name))
                .meta(SharedString::from(format!("{} views", short(video.views))))
                .artwork(move |_, _| sokkel_gpui_media::Artwork::picture(stills.of(video)))
        });
        let channels = channels.into_iter().map(|channel| {
            SearchResult::new(channel.id, channel.name)
                .detail(SharedString::from(channel.handle))
                .meta(SharedString::from(format!("{} followers", short(channel.followers))))
                .icon(icons::USERS)
        });
        Task::ready(Ok(vec![
            SearchGroup::new("videos", "Videos", videos).total(count),
            SearchGroup::new("channels", "Channels", channels),
        ]))
    };
    let open = hand.hear(|app, hit: &SearchHit, _, _| {
        let id = &hit.result.id;
        let page = if hit.kind == "channels" { "channel" } else { "watch" };
        app.go(&format!("{page}/{id}"));
    });
    PaletteSearch::results(ask, open)
        .least(2)
        .pause(Duration::from_millis(60))
}

impl Render for VideoSite {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tidy(window, cx);
        let hand = Hand::new(cx);
        let places = self.places(&hand, &tokens(window, cx));
        let commands = self.commands(&places, &hand, cx);
        let trail = self.trail(&hand);
        let watching = self.playing.is_some();
        // every search is one page, whatever it looks for
        let route = match self.frame.page() {
            "search" => "search".to_owned(),
            _ => self.frame.path.join("/"),
        };
        let content = self.page(&hand, window, cx);
        let page = ShellPage::new();
        let page = if self.frame.page() == "downloads" {
            page.fill()
        } else {
            page
        };
        let (home, account) = (hand.go(""), hand.clone());
        let rail = Rail::new("rail", "Video", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, VIEWER.name(), &account));
        let field = SearchField::new(&self.query).placeholder("Search").shortcut(true);
        let find = finder(self.stills.clone(), &hand);
        let shell = Shell::new("video")
            .rail(rail)
            .rail_mode(if watching { RailMode::Collapsed } else { RailMode::App })
            .top(TopBar::new("top").trail(trail).search(field))
            .route(route)
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms).search(find))
            .child(page.child(content));
        let section = self.frame.settings.clone();
        div()
            .size_full()
            .child(shell)
            .children(self.over(&hand, window, cx))
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(reset_question(&self.frame, &hand))
    }
}
