//! The app around its pages: the rail of places with the library's tree, the search, the palette,
//! the player's keys, the queue beside the page and the player along the foot.

use std::rc::Rc;

use gpui::{Context, DragMoveEvent, IntoElement, Render, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    Crumb, DragData, NotFound, PaletteCommand, PaletteFilter, PaletteGroup, PaletteSearch, Rail, RailBody, RailEntry,
    RailGroup, Search, SearchField, SearchHit, Shell, ShellPage, Shortcut, TopBar, Tree, TreeNode, icons, listen,
    place_commands,
};
use sokkel_gpui_media::RepeatMode;
use tidevann_shared::order::locale_compare;
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Hand, Music};
use crate::catalog::{StationKind, album_by_id, albums, albums_of_artist, artist_by_id, artists, library_song, songs};
use crate::data::{FavoriteKind, Playlist};
use crate::dialogs::{self, Asked};
use crate::pages::{self, Page};
use crate::player::Start;
use crate::{panel, player_bar, search, settings, songs as rows};

/// The key that a page's rail entry of a playlist starts with, its id after it.
const PLAYLIST: &str = "playlist:";

/// How far a key moves the playhead, in seconds, and the volume.
const STEP: f64 = 5.0;
const LOUDER: f64 = 0.05;

fn after(mode: RepeatMode) -> RepeatMode {
    match mode {
        RepeatMode::Off => RepeatMode::All,
        RepeatMode::All => RepeatMode::One,
        RepeatMode::One => RepeatMode::Off,
    }
}

/// The library as the rail's tree: each artist by name, their albums under them, newest first.
fn library() -> Rc<Vec<TreeNode>> {
    let mut all: Vec<_> = artists().iter().collect();
    all.sort_by(|a, b| locale_compare(&a.name, &b.name, false));
    let artist = |artist: &crate::catalog::Artist| {
        let albums = albums_of_artist(&artist.id);
        let nodes = albums.iter().map(|album| {
            TreeNode::new(format!("albums/{}", album.id), album.title.clone()).meta(album.year.to_string())
        });
        TreeNode::new(format!("artists/{}", artist.id), artist.name.clone())
            .meta(albums.len().to_string())
            .children(nodes)
    };
    Rc::new(all.into_iter().map(artist).collect())
}

impl Music {
    fn places(&self, page: &Page, hand: &Hand) -> [RailGroup; 3] {
        let library = &self.library;
        let own = match page {
            Page::Playlist(id) => library.playlist(id).map(|playlist| &playlist.id),
            _ => None,
        };
        // an album stands under its artist in the tree
        let shown = match page {
            Page::Album(id) if album_by_id(id).is_some() => Some("artists"),
            _ => page.place().map(|(place, _)| place),
        };
        let entry = |id: String, path: String, label: SharedString, icon| {
            let go = hand.go(path);
            RailEntry::new(id, label)
                .icon(icon)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let place = |id: &'static str, label: &'static str, says: String, icon| {
            entry(id.to_owned(), id.to_owned(), label.into(), icon)
                .description(says)
                .active(own.is_none() && shown == Some(id))
        };
        let coming = library.coming_in();
        let downloads = match coming {
            0 => "Kept on this device".to_owned(),
            count => format!("{count} coming in"),
        };
        let on_air = match (&self.player.radio, &self.player.source) {
            (Some(_), Some(source)) => format!("On air: {}", source.label),
            _ => "Stations without end".to_owned(),
        };
        let mut lists: Vec<_> = library.playlists.iter().collect();
        lists.sort_by(|a, b| locale_compare(&a.name, &b.name, false));
        let list = |playlist: &Playlist| {
            let to = playlist.id.clone();
            let drop = hand.hear(move |app, drag: &DragData, window, cx| {
                let song = rows::song_dragged(drag).and_then(|id| app.library.song(id));
                if let Some(song) = song {
                    rows::add_to_playlist(app, &to, &[song.id], song.title, window, cx);
                }
            });
            let id = format!("{PLAYLIST}{}", playlist.id);
            entry(
                id,
                playlist.path().to_string(),
                playlist.name.clone(),
                icons::LIST_MUSIC,
            )
            .keywords(["playlist"])
            .active(own == Some(&playlist.id))
            .on_drop(|drag| rows::song_dragged(drag).is_some(), drop)
        };
        let all = place(
            "playlists",
            "All playlists",
            format!("{} playlists", lists.len()),
            icons::LIST_MUSIC,
        );
        [
            RailGroup::new(
                "library",
                [
                    place("albums", "Albums", format!("{} albums", albums().len()), icons::DISC_3),
                    place(
                        "artists",
                        "Artists",
                        "The library as a tree".to_owned(),
                        icons::MIC_VOCAL,
                    ),
                    place("tracks", "Tracks", format!("{} songs", songs().len()), icons::MUSIC_2),
                    place(
                        "favorites",
                        "Favorites",
                        format!("{} starred", library.favorites.len()),
                        icons::STAR,
                    ),
                    place("downloads", "Downloads", downloads, icons::CLOUD_DOWNLOAD).count(coming),
                    place("radio", "Radio", on_air, icons::RADIO),
                ],
            ),
            RailGroup::new("playlists", [all].into_iter().chain(lists.into_iter().map(list))).title("Playlists"),
            RailGroup::new(
                "system",
                [place(
                    "settings",
                    "Settings",
                    "Playback, visualizer, look".to_owned(),
                    icons::SETTINGS,
                )],
            ),
        ]
    }

    /// The library's tree, in the rail while the listener browses it by artist.
    fn tree(&self, page: &Page, hand: &Hand, cx: &gpui::App) -> Option<RailBody> {
        let (chosen, artist) = match page {
            Page::Artists => (None, None),
            Page::Artist(id) => {
                let artist = artist_by_id(id).map(|artist| &artist.id);
                (artist.map(|id| format!("artists/{id}")), artist)
            }
            Page::Album(id) => {
                let album = album_by_id(id)?;
                (Some(format!("albums/{id}")), Some(&album.artist))
            }
            _ => return None,
        };
        let choose = hand.hear(|app, ids: &[SharedString], _, _| {
            if let Some(path) = ids.first() {
                app.go(path);
            }
        });
        let tree = Tree::new("tree", "Artists and albums", library())
            .query(self.filters.tree.read(cx).value())
            .selected(chosen)
            .default_open(artist.map(|id| format!("artists/{id}")))
            .on_select(choose);
        let filter = SearchField::new(&self.filters.tree)
            .placeholder("Filter")
            .shortcut(false);
        Some(RailBody::new(tree).title("Library").search(filter))
    }

    fn trail(&self, page: &Page, hand: &Hand) -> Vec<Crumb> {
        let link = |label: SharedString, path: String| {
            let go = hand.go(path);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let Some((place, label)) = page.place() else {
            return vec![Crumb::new("Not found")];
        };
        let up = link(label.into(), place.to_owned());
        match page {
            Page::Album(id) => match album_by_id(id) {
                Some(album) => {
                    let artist = crate::catalog::artist_name(&album.artist);
                    let artist = link(artist, format!("artists/{}", album.artist));
                    vec![up, artist, Crumb::new(album.title.clone())]
                }
                None => vec![up],
            },
            Page::Artist(id) => [up]
                .into_iter()
                .chain(artist_by_id(id).map(|artist| Crumb::new(artist.name.clone())))
                .collect(),
            Page::Playlist(id) => [up]
                .into_iter()
                .chain(
                    self.library
                        .playlist(id)
                        .map(|playlist| Crumb::new(playlist.name.clone())),
                )
                .collect(),
            Page::Search(query) if !query.is_empty() => {
                vec![Crumb::new(label), Crumb::new(format!("\u{201c}{query}\u{201d}"))]
            }
            _ => vec![Crumb::new(label)],
        }
    }

    /// Opens what a search found; a song opens its album and plays it from there.
    fn open_found(&mut self, kind: &str, id: &str, cx: &mut Context<Self>) {
        if kind != "songs" {
            self.go(&format!("{kind}/{id}"));
            return;
        }
        let Some(song) = library_song(id) else { return };
        let album = crate::catalog::songs_of_album(&song.album);
        let at = album.iter().position(|one| one.id == song.id).unwrap_or(0);
        self.play_album(&song.album, Start::At(at), cx);
        self.go(&format!("albums/{}", song.album));
    }

    fn finder(hand: &Hand) -> Search {
        Search::new("search", |query, _| Task::ready(Ok(search::groups(query))))
            .least(2)
            .on_open(hand.hear(|app, hit: &SearchHit, _, cx| app.open_found(&hit.kind, &hit.result.id, cx)))
            .on_see_all(hand.hear(|app, query: &SharedString, _, _| app.go(&format!("search/{query}"))))
    }

    /// The same search from the palette.
    fn palette_finder(hand: &Hand) -> PaletteSearch {
        PaletteSearch::results(
            |query, _| Task::ready(Ok(search::groups(query))),
            hand.hear(|app, hit: &SearchHit, _, cx| app.open_found(&hit.kind, &hit.result.id, cx)),
        )
        .least(2)
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &gpui::App) -> Vec<PaletteGroup> {
        let command = |id: &'static str, label: String, icon, keys: &'static str, act: Act| {
            let command = PaletteCommand::new(id, label, act.of(hand)).icon(icon);
            if keys.is_empty() { command } else { command.keys(keys) }
        };
        let (player, settings) = (&self.player, &self.library.settings);
        let playback = self.song().map(|song| {
            let (verb, icon) = match player.playing {
                true => ("Pause", icons::PAUSE),
                false => ("Play", icons::PLAY),
            };
            let shuffle = if player.queue.shuffle() {
                "Play in order"
            } else {
                "Shuffle the queue"
            };
            let repeat = match player.queue.repeat() {
                RepeatMode::Off => "Repeat the queue",
                RepeatMode::All => "Repeat this song",
                RepeatMode::One => "Repeat off",
            };
            let queue = if settings.queue_open {
                "Hide the queue"
            } else {
                "Show the queue"
            };
            let (mute, sound) = match settings.muted {
                true => ("Unmute", icons::VOLUME_2),
                false => ("Mute", icons::VOLUME_X),
            };
            let words = "Show the words of what plays".to_owned();
            let mut commands = vec![
                command("play", format!("{verb} {}", song.title), icon, "space", Act::Play),
                command("next", "Next song".to_owned(), icons::SKIP_FORWARD, "n", Act::Next),
                command(
                    "previous",
                    "Previous song".to_owned(),
                    icons::SKIP_BACK,
                    "p",
                    Act::Previous,
                ),
                command("shuffle", shuffle.to_owned(), icons::SHUFFLE, "s", Act::Shuffle),
                command("repeat", repeat.to_owned(), icons::REPEAT, "r", Act::Repeat),
                command("star", format!("Star {}", song.title), icons::STAR, "*", Act::Star),
                command(
                    "fullscreen",
                    "Full screen".to_owned(),
                    icons::EXPAND,
                    "f",
                    Act::OpenFullscreen,
                ),
                command("lyrics", words, icons::AUDIO_LINES, "l", Act::OpenLyrics),
                command("queue", queue.to_owned(), icons::LIST_MUSIC, "q", Act::Queue),
                command("mute", mute.to_owned(), sound, "m", Act::Mute),
            ];
            if !song.of_radio() {
                let label = format!("Start radio from {}", song.title);
                let start = hand.act(move |app, _, cx| app.start_radio(StationKind::Song, &song.id, cx));
                commands.push(PaletteCommand::new("radio", label, start).icon(icons::RADIO));
            }
            commands
        });
        let new = hand.act(|app, _, _| app.asked = Some(Asked::new_playlist()));
        let new = PaletteCommand::new("new-playlist", "New playlist", new).icon(icons::LIST_PLUS);
        let places = place_commands(places, cx).into_iter().map(|group| group.title("Go to"));
        [PaletteGroup::new("Playback", playback.unwrap_or_default())]
            .into_iter()
            .chain(places)
            .chain([PaletteGroup::new("Playlists", [new])])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    /// The keys the player answers, listed under Playback. A station takes none that go to another
    /// place in it.
    fn keys(&self, hand: &Hand) -> Vec<Shortcut> {
        let radio = self.player.radio.is_some();
        let keys = [
            ("space", "Play or pause", Act::Play, true),
            ("n", "Next song", Act::Next, true),
            ("p", "Previous song", Act::Previous, !radio),
            ("s", "Shuffle", Act::Shuffle, !radio),
            ("r", "Repeat: off, all, one", Act::Repeat, !radio),
            ("left", "Back 5 seconds", Act::Skip(-STEP), !radio),
            ("right", "Ahead 5 seconds", Act::Skip(STEP), !radio),
            ("up", "Louder", Act::Louder, true),
            ("down", "Quieter", Act::Quieter, true),
            ("m", "Mute", Act::Mute, true),
            ("*", "Star what plays", Act::Star, true),
            ("f", "Full screen", Act::Fullscreen, true),
            ("l", "Words of what plays", Act::Lyrics, true),
            ("q", "Show the queue", Act::Queue, true),
            ("v", "Visualizer behind the bar", Act::BarVisualizer, true),
        ];
        keys.into_iter()
            .filter(|(.., on)| *on)
            .map(|(keys, label, act, _)| {
                let shortcut = Shortcut::new(keys, act.of(hand)).label(label).group("Playback");
                match act {
                    Act::Fullscreen | Act::Lyrics => shortcut.in_dialogs(),
                    Act::Skip(_) | Act::Louder | Act::Quieter => shortcut.repeats(),
                    _ => shortcut,
                }
            })
            .collect()
    }

    /// The window is called after what plays, as the web's tab is.
    fn name_window(&mut self, window: &mut Window) {
        let title = match self.song() {
            Some(song) => format!("{} \u{b7} Music", song.title),
            None => "Music".to_owned(),
        };
        if self.titled != title {
            window.set_window_title(&title);
            self.titled = title.into();
        }
    }
}

/// What a key or a command has the player do.
#[derive(Clone, Copy)]
enum Act {
    Play,
    Next,
    Previous,
    Shuffle,
    Repeat,
    Skip(f64),
    Louder,
    Quieter,
    Mute,
    Star,
    Fullscreen,
    OpenFullscreen,
    Lyrics,
    OpenLyrics,
    Queue,
    BarVisualizer,
}

impl Act {
    fn of(self, hand: &Hand) -> impl Fn(&mut Window, &mut gpui::App) + Clone + 'static {
        hand.act(move |app, _, cx| self.run(app, cx))
    }

    fn run(self, app: &mut Music, cx: &mut Context<Music>) {
        let settings = &mut app.library.settings;
        match self {
            Self::Play => app.set_playing(!app.player.playing, cx),
            Self::Next => app.play(cx, |player, library, now| player.next(library, now)),
            Self::Previous => app.play(cx, |player, library, now| player.previous(library, now)),
            Self::Shuffle => app.shuffle(!app.player.queue.shuffle(), cx),
            Self::Repeat => app.play(cx, |player, library, now| {
                player.repeat(library, after(player.queue.repeat()), now);
            }),
            Self::Skip(by) => app.play(cx, |player, library, now| player.seek_by(library, by, now)),
            Self::Louder => (settings.volume, settings.muted) = ((settings.volume + LOUDER).min(1.0), false),
            Self::Quieter => settings.volume = (settings.volume - LOUDER).max(0.0),
            Self::Mute => settings.muted = !settings.muted,
            Self::Star => {
                if let Some(song) = app.song() {
                    app.library.star(FavoriteKind::Song, &song.id, true);
                }
            }
            Self::Fullscreen => app.fullscreen = !app.fullscreen,
            Self::OpenFullscreen => app.fullscreen = true,
            Self::Lyrics => {
                settings.lyrics = !(app.fullscreen && settings.lyrics);
                app.fullscreen = true;
            }
            Self::OpenLyrics => (settings.lyrics, app.fullscreen) = (true, true),
            Self::Queue => settings.queue_open = !settings.queue_open,
            Self::BarVisualizer => settings.bar_visualizer = !settings.bar_visualizer,
        }
    }
}

impl Render for Music {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.name_window(window);
        let hand = Hand::new(cx);
        listen("keys", self.keys(&hand), window, cx);
        let page = Page::of(&self.frame.path);
        let places = self.places(&page, &hand);
        let commands = self.commands(&places, &hand, cx);
        let route = self.frame.path.join("/");

        let content = match pages::draw(self, &page, &hand, window, cx) {
            Some(parts) if page == Page::Downloads => ShellPage::new().fill().children(parts),
            Some(parts) => ShellPage::new().children(parts),
            None => {
                let home = hand.press(|app, _, _| app.go("albums"));
                ShellPage::new().child(NotFound::new("missing", format!("#/{route}")).on_home(home))
            }
        };

        self.carrying &= cx.has_active_drag();
        let (home, account) = (hand.go("albums"), hand.clone());
        let mut rail = Rail::new("rail", "Music", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            // the playlists are there to drop a song on
            .places_shown(self.carrying.then_some(true))
            .foot(move |room, _, _| account_menu(room, "ada", &account));
        if let Some(body) = self.tree(&page, &hand, cx) {
            rail = rail.body(body);
        }
        let finder = Self::palette_finder(&hand);
        let mut shell = Shell::new("music")
            .rail(rail)
            .top(
                TopBar::new("top")
                    .trail(self.trail(&page, &hand))
                    .search(Self::finder(&hand)),
            )
            .route(route)
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms).search(finder));
        if self.library.settings.queue_open {
            shell = shell
                .panel(panel::draw(self, &hand, window, cx))
                .panel_open(true)
                .on_panel_open_change(hand.hear(|app, open: &bool, _, _| app.library.settings.queue_open = *open));
        }
        if let Some(bar) = player_bar::draw(self, &hand) {
            shell = shell.bottom(bar);
        }
        let section = self.frame.settings.clone();
        let carry = cx.listener(|app, event: &DragMoveEvent<DragData>, _, cx| {
            let carrying = rows::song_dragged(event.drag(cx)).is_some();
            if app.carrying != carrying {
                app.carrying = carrying;
                cx.notify();
            }
        });
        div()
            .size_full()
            .on_drag_move(carry)
            .child(shell.child(content))
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(dialogs::draw(self, &hand, cx))
            .children(reset_question(&self.frame, &hand))
    }
}
