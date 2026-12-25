//! The app around its pages: the rail of places, the search, the palette, the player's keys, the
//! player along the foot and the questions over the page.

use gpui::{Context, IntoElement, Render, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    ConfirmDialog, Crumb, DialogClose, DialogConfirm, DragData, Empty, Icon, PaletteCommand, PaletteFilter,
    PaletteGroup, Rail, RailEntry, RailGroup, Search, SearchGroup, SearchHit, SearchResult, Shell, ShellPage, Shortcut,
    TopBar, icons, listen, place_commands,
};
use sokkel_gpui_media::{Artwork, SleepTimer, chapter_starts, next_chapter_start, previous_chapter_start};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Asked, Hand, Podcast};
use crate::backend::{Download, EpisodeState};
use crate::catalog::{Episode, SHOWS, Show, episode_by_id, episodes, show_by_id};
use crate::discover::find;
use crate::pages::{self, Page};
use crate::parts::{act, episode_dragged, goes, press, small};
use crate::player_bar::RATES;
use crate::state::{Podcasts, Where};
use crate::{player_bar, settings};

/// The minutes of sleep the palette offers.
const SLEEPS: [u32; 3] = [15, 30, 60];

/// Takes the rows of the episodes a place `wants` as they are dropped on it.
fn takes(
    entry: RailEntry,
    podcasts: &Podcasts,
    wants: impl Fn(&EpisodeState) -> bool,
    take: fn(&mut Podcasts, &SharedString),
    hand: &Hand,
) -> RailEntry {
    let wanted: Vec<_> = podcasts
        .episodes
        .iter()
        .filter(|row| wants(row))
        .map(|row| row.id.clone())
        .collect();
    let drop = hand.hear(move |app: &mut Podcast, drag: &DragData, window, cx| {
        if let Some(id) = episode_dragged(drag) {
            app.act(window, cx, |podcasts| take(podcasts, id));
        }
    });
    entry.on_drop(
        move |drag| episode_dragged(drag).is_some_and(|id| wanted.contains(id)),
        drop,
    )
}

impl Podcast {
    fn places(&self, page: &Page, hand: &Hand) -> [RailGroup; 3] {
        let podcasts = &self.podcasts;
        let count = |wants: fn(&EpisodeState) -> bool| podcasts.episodes.iter().filter(|row| wants(row)).count();
        let entry = |id: &'static str, label: &'static str, icon: Icon, active: bool| {
            RailEntry::new(id, label)
                .icon(icon)
                .active(active)
                .on_go(goes(hand, id))
        };
        let followed = podcasts.shows.iter().filter(|show| show.subscribed).count();
        let in_shows = matches!(page, Page::Shows | Page::Show(_) | Page::Episode(_));
        let queue =
            entry("queue", "Queue", icons::LIST_ORDERED, *page == Page::Queue).count(podcasts.player.queue.len());
        let starred = entry("starred", "Starred", icons::STAR, *page == Page::Starred).count(count(|row| row.starred));
        let downloads = entry("downloads", "Downloads", icons::DOWNLOAD, *page == Page::Downloads)
            .count(count(|row| row.download != Download::Idle));
        [
            RailGroup::new(
                "listen",
                [
                    entry("home", "Listen now", icons::HOUSE, *page == Page::Home),
                    entry("inbox", "New", icons::INBOX, *page == Page::Inbox).count(count(|row| row.inbox)),
                    takes(
                        queue,
                        podcasts,
                        |row| podcasts.current() != Some(&row.id) && !podcasts.player.queue.contains(&row.id),
                        |podcasts, id| podcasts.queue_add(id, Where::End),
                        hand,
                    ),
                    entry("discover", "Discover", icons::COMPASS, *page == Page::Discover),
                ],
            ),
            RailGroup::new(
                "library",
                [
                    entry("shows", "Shows", icons::PODCAST, in_shows).count(followed),
                    takes(
                        starred,
                        podcasts,
                        |row| !row.starred,
                        |podcasts, id| podcasts.star(id, true),
                        hand,
                    ),
                    takes(
                        downloads,
                        podcasts,
                        |row| row.download == Download::Idle,
                        |podcasts, id| podcasts.download(id),
                        hand,
                    ),
                ],
            )
            .title("Library"),
            RailGroup::new(
                "you",
                [
                    entry("stats", "Stats", icons::CHART_NO_AXES_COLUMN, *page == Page::Stats),
                    entry("settings", "Settings", icons::SETTINGS, false),
                ],
            )
            .title("You"),
        ]
    }

    fn trail(page: &Page, hand: &Hand) -> Vec<Crumb> {
        let link = |label: &'static str, path: String| Crumb::new(label).on_click(goes(hand, path));
        let mut trail = vec![link("Podcasts", "home".to_owned())];
        if matches!(page, Page::Show(_) | Page::Episode(_)) {
            trail.push(link("Shows", "shows".to_owned()));
        }
        if let Page::Episode(id) = page
            && let Some(episode) = episode_by_id(id)
        {
            let show = episode.of();
            trail.push(link(show.title, format!("show/{}", show.id)));
        }
        trail.push(Crumb::new(page.title()));
        trail
    }

    fn finder(hand: &Hand) -> Search {
        let asks = hand.clone();
        let show = |show: &&'static Show| {
            let cover = show.cover;
            SearchResult::new(show.id, show.title)
                .detail(SharedString::from(show.blurb))
                .artwork(move |_, _| Artwork::of(cover))
        };
        let episode = |episode: &&'static Episode| {
            let show = episode.of();
            SearchResult::new(episode.id.clone(), episode.title)
                .detail(SharedString::from(show.title))
                .artwork(move |_, _| Artwork::of(show.cover))
        };
        let search = move |query: &SharedString, cx: &mut gpui::App| {
            let found = asks.read(cx, |app| find(query, |id| app.podcasts.is_out(id)));
            let (shows, episodes) = found.unwrap_or_default();
            Task::ready(Ok(vec![
                SearchGroup::new("show", "Shows", shows.iter().take(4).map(show)).total(shows.len()),
                SearchGroup::new("episode", "Episodes", episodes.iter().take(6).map(episode)).total(episodes.len()),
            ]))
        };
        Search::new("search", search)
            .placeholder("Search podcasts")
            .on_open(hand.hear(|app, hit: &SearchHit, _, _| {
                app.go(&format!("{}/{}", hit.kind, hit.result.id));
            }))
            .on_see_all(hand.hear(|app, query: &SharedString, _, _| app.discover("all", query)))
    }

    /// What the player answers from the palette.
    fn player_commands(&self, hand: &Hand) -> Vec<PaletteCommand> {
        let podcasts = &self.podcasts;
        let (Some(current), Some(script)) = (podcasts.current().and_then(|id| episode_by_id(id)), podcasts.script())
        else {
            return Vec::new();
        };
        let (verb, icon) = match podcasts.playing {
            true => ("Pause", icons::PAUSE),
            false => ("Play", icons::PLAY),
        };
        let (starts, position) = (chapter_starts(&script.chapters), podcasts.position());
        let skip = podcasts.prefs.skip;
        let back = previous_chapter_start(&starts, position);
        let mut commands = vec![
            PaletteCommand::new(
                "toggle",
                verb,
                act(hand, |podcasts| podcasts.set_playing(!podcasts.playing)),
            )
            .icon(icon)
            .detail(current.title)
            .keys("space"),
            PaletteCommand::new("back", format!("Back {skip} seconds"), act(hand, skips(-1.0)))
                .icon(icons::ROTATE_CCW)
                .keys("left"),
            PaletteCommand::new("forward", format!("Forward {skip} seconds"), act(hand, skips(1.0)))
                .icon(icons::ROTATE_CW)
                .keys("right"),
            PaletteCommand::new(
                "previous-chapter",
                "Previous chapter",
                act(hand, move |podcasts| podcasts.seek(back)),
            )
            .icon(icons::SKIP_BACK),
        ];
        if let Some(next) = next_chapter_start(&starts, position) {
            let seek = act(hand, move |podcasts| podcasts.seek(next));
            commands.push(PaletteCommand::new("next-chapter", "Next chapter", seek).icon(icons::SKIP_FORWARD));
        }
        if let Some(next) = podcasts.player.queue.first().and_then(|id| episode_by_id(id)) {
            let play = act(hand, |podcasts| {
                podcasts.play_next();
            });
            commands.push(
                PaletteCommand::new("next", "Play the next in the queue", play)
                    .icon(icons::SKIP_FORWARD)
                    .detail(next.title)
                    .keys("n"),
            );
        }
        let open = hand.go(format!("episode/{}", current.id));
        commands.push(
            PaletteCommand::new("now-playing", "Open what plays", open)
                .icon(icons::FILE_TEXT)
                .detail(current.title)
                .keywords(["transcript", "chapters", "notes"]),
        );
        commands.extend(RATES.map(|rate| {
            let set = act(hand, move |podcasts| podcasts.set_rate(rate));
            PaletteCommand::new(format!("rate-{rate}"), format!("Speed {rate}x"), set).keywords(["speed", "rate"])
        }));
        commands.extend(SLEEPS.map(|minutes| {
            let set = act(hand, move |podcasts| {
                podcasts.set_sleep(Some(SleepTimer::Minutes(minutes)))
            });
            PaletteCommand::new(format!("sleep-{minutes}"), format!("Sleep in {minutes} minutes"), set)
                .icon(icons::MOON)
                .keywords(["sleep", "timer"])
        }));
        if podcasts.sleep().timer().is_some() {
            let off = act(hand, |podcasts| podcasts.set_sleep(None));
            commands.push(PaletteCommand::new("sleep-off", "Turn the sleep timer off", off).icon(icons::MOON));
        }
        commands
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &gpui::App) -> Vec<PaletteGroup> {
        let check = hand.act(|app, window, cx| {
            app.go("inbox");
            app.act(window, cx, |podcasts| podcasts.check_for_new(false));
        });
        let check = PaletteCommand::new("check", "Check for new episodes", check).icon(icons::REFRESH_CW);
        let shows = SHOWS.iter().map(|show| {
            let about = format!("{} \u{b7} {}", show.hosts_listed(), show.category.label());
            PaletteCommand::new(
                format!("show-{}", show.id),
                show.title,
                hand.go(format!("show/{}", show.id)),
            )
            .detail(about)
            .artwork(move |_, _| Artwork::of(show.cover))
            .keywords([show.blurb].into_iter().chain(show.host_names()))
        });
        let out = episodes().iter().filter(|episode| self.podcasts.is_out(&episode.id));
        let episodes = out.map(|episode| {
            let show = episode.of();
            let id = &episode.id;
            PaletteCommand::new(format!("episode-{id}"), episode.title, hand.go(format!("episode/{id}")))
                .detail(show.title)
                .artwork(move |_, _| Artwork::of(show.cover))
                .keywords([episode.summary, episode.place])
        });
        [
            PaletteGroup::new("Player", self.player_commands(hand)).rank(1),
            PaletteGroup::new("Podcasts", [check]).rank(2),
        ]
        .into_iter()
        .chain(place_commands(places, cx).into_iter().map(|group| group.title("Go to")))
        .chain([
            PaletteGroup::new("Shows", shows).rank(4),
            PaletteGroup::new("Episodes", episodes).rank(5),
        ])
        .chain(demo_commands(hand, cx))
        .collect()
    }

    /// The keys the player answers.
    fn keys(&self, hand: &Hand) -> Vec<Shortcut> {
        let skip = self.podcasts.prefs.skip;
        let star = |podcasts: &mut Podcasts| {
            if let Some(id) = podcasts.current().cloned() {
                let starred = podcasts.episode(&id).is_some_and(|row| row.starred);
                podcasts.star(&id, !starred);
            }
        };
        let next = |podcasts: &mut Podcasts| {
            podcasts.play_next();
        };
        [
            Shortcut::new("space", act(hand, |podcasts| podcasts.set_playing(!podcasts.playing)))
                .label("Play or pause"),
            Shortcut::new("left", act(hand, skips(-1.0))).label(format!("Back {skip} seconds")),
            Shortcut::new("right", act(hand, skips(1.0))).label(format!("Forward {skip} seconds")),
            Shortcut::new("n", act(hand, next)).label("Play the next in the queue"),
            Shortcut::new("s", act(hand, star)).label("Star what plays"),
            Shortcut::new("f", hand.act(|app, _, _| app.fullscreen = !app.fullscreen))
                .label("Open or close the player")
                .in_dialogs(),
        ]
        .map(|key| key.group("Player"))
        .into()
    }

    /// The question over the page, while one stands.
    fn question(&self, page: &Page, hand: &Hand) -> Option<ConfirmDialog> {
        let podcasts = &self.podcasts;
        let confirm = |label: &'static str, does: fn(&mut Podcasts)| {
            let act = hand.press(move |app, window, cx| {
                app.asked = None;
                app.act(window, cx, does);
            });
            DialogConfirm::new(label, act).destructive()
        };
        let (question, detail, confirm) = match self.asked? {
            Asked::ClearQueue => (
                "Clear the queue?".to_owned(),
                format!(
                    "{} episodes leave the queue. They stay in their shows, and nothing is marked played.",
                    podcasts.player.queue.len()
                ),
                confirm("Clear", |podcasts| podcasts.player.queue.clear()),
            ),
            Asked::Unfollow => {
                let Page::Show(id) = page else { return None };
                let show = show_by_id(id)?;
                let leave = hand.press(|app, window, cx| {
                    app.asked = None;
                    app.act(window, cx, |podcasts| podcasts.unsubscribe(show.id));
                });
                (
                    format!("Unfollow {}?", show.title),
                    "Its episodes leave New and new ones stop coming. What is downloaded, starred or queued stays."
                        .to_owned(),
                    DialogConfirm::new("Unfollow", leave).destructive(),
                )
            }
            Asked::RemoveDownloads => {
                let (count, size) = pages::kept(podcasts);
                (
                    "Remove every download?".to_owned(),
                    format!(
                        "{count} episodes, {size}, leave this device, and downloads under way stop. The episodes stay in \
                         their shows."
                    ),
                    confirm("Remove all", Podcasts::remove_all_downloads),
                )
            }
            Asked::ClearStats => (
                "Clear the stats?".to_owned(),
                "The time listened and the episodes finished are forgotten. Where you are in each episode is kept."
                    .to_owned(),
                DialogConfirm::new("Clear", press(hand, Podcasts::clear_stats))
                    .destructive()
                    .busy(podcasts.clearing_stats())
                    .busy_label("Clearing"),
            ),
        };
        let dialog = ConfirmDialog::new("question", question, confirm)
            .detail(detail)
            .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None));
        Some(dialog)
    }
}

/// Moves the playhead one skip, forward or back.
fn skips(way: f64) -> impl Fn(&mut Podcasts) + 'static {
    move |podcasts| podcasts.skip(way * f64::from(podcasts.prefs.skip))
}

/// What an address says that leads nowhere: a show or an episode not in the catalog, or a mistyped
/// one.
fn gone(what: &str, hand: &Hand) -> Empty {
    Empty::new("gone", format!("No {what} here"))
        .description("The address is wrong, or it is no longer listed.")
        .action(small("home", "Listen now").on_click(goes(hand, "home")))
}

impl Render for Podcast {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.catch_up(cx);
        self.read_query(window, cx);
        let page = Page::of(&self.frame.path);
        self.leave_summary(&page);
        let hand = Hand::new(cx);
        listen("keys", self.keys(&hand), window, cx);
        let places = self.places(&page, &hand);
        let commands = self.commands(&places, &hand, cx);

        let content = match pages::draw(self, &page, &hand, window, cx) {
            Ok(parts) => ShellPage::new().children(parts),
            Err(what) => ShellPage::new().child(gone(what, &hand)),
        };
        // typing in Discover's field changes the address, not the page
        let route = match page {
            Page::Discover => "discover".to_owned(),
            _ => self.frame.path.join("/"),
        };
        let account = hand.clone();
        let rail = Rail::new("rail", "Podcasts", places)
            .mark(MARK.size(px(16.0)))
            .on_home(goes(&hand, "home"))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account));
        let mut shell = Shell::new("podcast")
            .rail(rail)
            .top(
                TopBar::new("top")
                    .trail(Self::trail(&page, &hand))
                    .search(Self::finder(&hand)),
            )
            .route(route)
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms))
            .phone_tabs(5);
        if let Some(bar) = player_bar::draw(self, &page, &hand, window) {
            shell = shell.bottom(bar);
        }
        let section = self.frame.settings.clone();
        div()
            .size_full()
            .child(shell.child(content))
            .children(section.map(|section| settings::draw(self, section, &hand, cx)))
            .children(self.question(&page, &hand))
            .children(reset_question(&self.frame, &hand))
    }
}
