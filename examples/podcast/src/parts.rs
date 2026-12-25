//! What several pages draw: an episode's row with its star, its download and its menu, a list of
//! episodes, and shows as a grid of covers.

use gpui::{App, ClickEvent, Div, IntoElement, Pixels, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::dates::short_day;
use sokkel_gpui::numbers::to_fixed;
use sokkel_gpui::{
    Align, Button, ButtonVariant, ControlSize, DownloadButton, DownloadProgress, DownloadState, DragData, Empty, Icon,
    IconButton, Menu, MenuItem, Moved, StarButton, TextExt, TextRole, Tokens, icons, row,
};
use sokkel_gpui_media::{Artwork, MediaCard, MediaGrid, Track, TrackList, TrackProgress, format_length};

use crate::app::{Hand, Podcast};
use crate::backend::{DAY, Download, size_of};
use crate::catalog::{Episode, Show, episode_by_id};
use crate::js::round;
use crate::script::length_of;
use crate::state::{Podcasts, Where};

/// Where a row has room for its star and its download beside the menu.
const WIDE: Pixels = px(640.0);

const MENU_WIDTH: Pixels = px(208.0);

/// What an episode's row is dragged as, onto the queue, Starred or Downloads in the rail.
pub const EPISODE: &str = "episode";

/// The episode a drag holds, if it holds one.
pub fn episode_dragged(drag: &DragData) -> Option<&SharedString> {
    (drag.kind == EPISODE).then_some(&drag.id)
}

/// Has the podcasts do something.
pub fn act(hand: &Hand, act: impl Fn(&mut Podcasts) + 'static) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
    hand.act(move |app, window, cx| app.act(window, cx, &act))
}

/// The same from a press.
pub fn press(
    hand: &Hand,
    does: impl Fn(&mut Podcasts) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let does = act(hand, does);
    move |_, window, cx| does(window, cx)
}

/// Goes to an address from a press.
pub fn goes(hand: &Hand, path: impl Into<String>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let go = hand.go(path);
    move |_, window, cx| go(window, cx)
}

/// Whether the window is wider than a phone.
pub fn wide(window: &Window) -> bool {
    window.viewport_size().width >= WIDE
}

/// When something came out: today, yesterday, days or weeks ago, or its date.
pub fn ago(at: i64, podcasts: &Podcasts) -> String {
    match (podcasts.now - at).div_euclid(DAY) {
        ..=0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        days @ 2..14 => format!("{days} days ago"),
        days @ 14..60 => format!("{} weeks ago", days / 7),
        _ => short_day(podcasts.zone.day_at(at), "en"),
    }
}

/// A length of time in words: "45 sec", "12 min", "3 h 20 min".
pub fn spoken(seconds: f64) -> String {
    if seconds < 60.0 {
        return format!("{} sec", round(seconds));
    }
    let minutes = round(seconds / 60.0) as i64;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

pub fn megabytes(size: f64) -> String {
    format!("{} MB", to_fixed(size, 1))
}

/// So many episodes, in words.
pub fn episodes_word(count: usize) -> String {
    format!("{count} {}", if count == 1 { "episode" } else { "episodes" })
}

/// Where the listener stands with an episode: played, how long is left, or new.
pub fn standing(podcasts: &Podcasts, id: &str) -> Option<String> {
    let row = podcasts.episode(id)?;
    if row.played {
        Some("Played".to_owned())
    } else if row.position > 0.0 {
        Some(format!("{} left", format_length(length_of(id) - row.position)))
    } else {
        row.inbox.then(|| "New".to_owned())
    }
}

/// Words that are read, their lines further apart than a label's, and no longer than the eye
/// follows.
pub fn paragraph(words: &'static str, t: &Tokens) -> Div {
    let size = t.role(TextRole::Sm).size;
    div()
        .text_role(t, TextRole::Sm)
        .line_height(px((size * 1.625).round()))
        .max_w(px(65.0 * 0.54 * size))
        .child(words)
}

/// A small outlined button of a page's header, or of what a page with nothing in it says.
pub fn small(id: &'static str, label: impl Into<SharedString>) -> Button {
    Button::new(id, label).size(ControlSize::Sm).outline()
}

/// What an episode offers: the queue, played, New, its page and its show; with `all` its star and
/// its download too, for a row on a phone that has room for neither.
fn episode_items(app: &Podcast, episode: &'static Episode, all: bool, hand: &Hand) -> Vec<MenuItem> {
    let id = &episode.id;
    let Some(row) = app.podcasts.episode(id) else {
        return Vec::new();
    };
    let item = |label: &'static str, icon: Icon, does: fn(&mut Podcasts, &SharedString)| -> MenuItem {
        let act = press(hand, move |podcasts| does(podcasts, &episode.id));
        MenuItem::action(label, act).icon(icon).into()
    };
    let mut items = vec![
        item("Play next", icons::LIST_START, |podcasts, id| {
            podcasts.queue_add(id, Where::Next)
        }),
        match app.podcasts.player.queue.contains(id) {
            true => item("Remove from queue", icons::LIST_X, |podcasts, id| {
                podcasts.queue_remove(id)
            }),
            false => item("Add to queue", icons::LIST_END, |podcasts, id| {
                podcasts.queue_add(id, Where::End);
            }),
        },
        MenuItem::Separator,
        match row.played {
            true => item("Mark unplayed", icons::ROTATE_CCW, |podcasts, id| {
                podcasts.mark_played(id, false);
            }),
            false => item("Mark played", icons::CHECK, |podcasts, id| {
                podcasts.mark_played(id, true)
            }),
        },
    ];
    if row.inbox {
        items.push(item("Archive", icons::ARCHIVE, |podcasts, id| podcasts.archive(id)));
    }
    if all {
        items.push(match row.starred {
            true => item("Unstar", icons::STAR_OFF, |podcasts, id| podcasts.star(id, false)),
            false => item("Star", icons::STAR, |podcasts, id| podcasts.star(id, true)),
        });
        let remove = |label| item(label, icons::TRASH_2, |podcasts, id| podcasts.remove_download(id));
        items.push(match row.download {
            Download::Idle => item("Download", icons::DOWNLOAD, |podcasts, id| podcasts.download(id)),
            Download::Running => remove("Cancel the download"),
            Download::Kept => remove("Remove the download"),
        });
    }
    let to = |label: &'static str, icon: Icon, path: String| -> MenuItem {
        MenuItem::action(label, goes(hand, path)).icon(icon).into()
    };
    items.extend([
        MenuItem::Separator,
        to("Episode details", icons::INFO, format!("episode/{id}")),
        to("Go to show", icons::PODCAST, format!("show/{}", episode.show)),
    ]);
    items
}

/// An episode's menu behind a button of three dots.
pub fn episode_menu(app: &Podcast, episode: &'static Episode, all: bool, hand: &Hand) -> impl IntoElement + use<> {
    let label = format!("More: {}", episode.title);
    Menu::new("more", episode_items(app, episode, all, hand))
        .align(Align::End)
        .min_width(MENU_WIDTH)
        .trigger(move |menu, _, cx| {
            IconButton::new("more", icons::ELLIPSIS, label)
                .tooltip("More")
                .size(ControlSize::Sm)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

/// An episode's star.
pub fn episode_star(app: &Podcast, id: &SharedString, hand: &Hand) -> StarButton {
    let of = id.clone();
    let star = hand.hear(move |app: &mut Podcast, on: &bool, window, cx| {
        app.act(window, cx, |podcasts| podcasts.star(&of, *on));
    });
    let starred = app.podcasts.episode(id).is_some_and(|row| row.starred);
    StarButton::new("star", starred).words("Star", "Unstar").on_change(star)
}

/// An episode's download, kept or on its way, as an icon.
pub fn episode_download(app: &Podcast, id: &SharedString, hand: &Hand) -> Option<DownloadButton> {
    let row = app.podcasts.episode(id)?;
    let state = match row.download {
        Download::Idle => DownloadState::Idle,
        Download::Running => DownloadState::Running(DownloadProgress::Share(row.progress as f32)),
        Download::Kept => DownloadState::Kept,
    };
    let does = |act: fn(&mut Podcasts, &str)| {
        let id = id.clone();
        press(hand, move |podcasts| act(podcasts, &id))
    };
    let button = DownloadButton::new("download", state)
        .compact()
        .variant(ButtonVariant::Ghost)
        .size(ControlSize::Sm)
        .kept_detail(Some(format!("{} on this device", megabytes(size_of(id))).into()))
        .on_download(does(Podcasts::download))
        .on_cancel(does(Podcasts::remove_download))
        .on_remove(does(Podcasts::remove_download));
    Some(button)
}

/// A control before a row's own, such as taking it out of the queue.
#[derive(Clone, Copy)]
pub enum Extra {
    Archive,
    Unqueue,
}

impl Extra {
    fn button(self, episode: &'static Episode, hand: &Hand) -> IconButton {
        let (icon, label, does): (_, _, fn(&mut Podcasts, &str)) = match self {
            Self::Archive => (icons::ARCHIVE, format!("Archive {}", episode.title), Podcasts::archive),
            Self::Unqueue => (
                icons::LIST_X,
                format!("Remove {} from the queue", episode.title),
                Podcasts::queue_remove,
            ),
        };
        IconButton::new("extra", icon, label).on_click(press(hand, move |podcasts| does(podcasts, &episode.id)))
    }
}

/// The controls at the end of an episode's row: its star, its download and its menu. On a phone the
/// first two are in the menu, but for a download on its way, which shows how far it is.
fn episode_actions(
    app: &Podcast,
    id: &SharedString,
    extra: Option<Extra>,
    wide: bool,
    hand: &Hand,
) -> Option<impl IntoElement + use<>> {
    let episode = episode_by_id(id)?;
    let running = app.podcasts.episode(id)?.download == Download::Running;
    let actions = row()
        .id(id.clone())
        .gap(px(2.0))
        .children(extra.filter(|_| wide).map(|extra| extra.button(episode, hand)))
        .children(wide.then(|| episode_star(app, id, hand)))
        .children((wide || running).then(|| episode_download(app, id, hand)).flatten())
        .child(episode_menu(app, episode, !wide, hand));
    Some(actions)
}

fn track(podcasts: &Podcasts, episode: &Episode, of_show: bool) -> Track {
    let show = episode.of();
    let first = match of_show {
        true => format!("Episode {}", episode.number),
        false => show.title.to_owned(),
    };
    let came = podcasts.episode(&episode.id).map(|row| ago(row.out_at, podcasts));
    let facts: Vec<String> = [Some(first), came, standing(podcasts, &episode.id)]
        .into_iter()
        .flatten()
        .collect();
    Track::new(episode.id.clone(), episode.title, length_of(&episode.id))
        .subtitle(facts.join(" \u{b7} "))
        .artwork(Artwork::of(show.cover))
}

/// Episodes as a list: a press plays one, or pauses the one playing.
pub struct EpisodeList {
    pub episodes: Vec<&'static Episode>,
    /// The page is their show's: a row says its number, and a press opens the episode's page while
    /// its cover plays it.
    pub of_show: bool,
    /// Inside a section's box rather than on the page.
    pub plain: bool,
    pub extra: Option<Extra>,
    /// Rows are put in order, as the queue's.
    pub sorts: bool,
}

impl EpisodeList {
    pub fn new(episodes: Vec<&'static Episode>) -> Self {
        Self {
            episodes,
            of_show: false,
            plain: false,
            extra: None,
            sorts: false,
        }
    }

    pub fn plain(episodes: Vec<&'static Episode>) -> Self {
        Self {
            plain: true,
            ..Self::new(episodes)
        }
    }

    pub fn draw(self, id: &'static str, app: &Podcast, hand: &Hand) -> TrackList {
        let podcasts = &app.podcasts;
        let tracks: Vec<Track> = self
            .episodes
            .iter()
            .map(|episode| track(podcasts, episode, self.of_show))
            .collect();
        let (extra, actions) = (self.extra, hand.clone());
        let list = TrackList::new(id, tracks)
            .current(podcasts.current().cloned())
            .playing(podcasts.playing)
            .progress(TrackProgress::Bar, podcasts.position())
            .drag(EPISODE)
            .on_play(hand.hear(|app, id: &SharedString, window, cx| {
                app.act(window, cx, |podcasts| podcasts.play(id, None));
            }))
            .actions(move |track, window, cx| {
                let wide = wide(window);
                let found = actions.read(cx, |app| episode_actions(app, &track.id, extra, wide, &actions));
                div().children(found.flatten())
            });
        let list = if self.plain { list.plain() } else { list };
        let list = match self.of_show {
            true => list.on_open(hand.hear(|app, id: &SharedString, _, _| {
                use tidevann_shared::Demo as _;
                app.go(&format!("episode/{id}"));
            })),
            false => list,
        };
        match self.sorts {
            true => list.on_move(hand.hear(|app, moved: &Moved, window, cx| {
                app.act(window, cx, |podcasts| podcasts.queue_move(moved.from, moved.to));
            })),
            false => list,
        }
    }
}

/// Follows a show, or leaves it.
fn turns_following(
    show: &'static str,
    followed: bool,
    hand: &Hand,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    press(hand, move |podcasts| match followed {
        true => podcasts.unsubscribe(show),
        false => podcasts.subscribe(show),
    })
}

fn show_card(app: &Podcast, show: &'static Show, hand: &Hand) -> MediaCard {
    let podcasts = &app.podcasts;
    let followed = podcasts.follows(show.id);
    let rows = || {
        let of_show = show.episodes().into_iter();
        of_show.filter_map(|episode| podcasts.episode(&episode.id))
    };
    let fresh = rows().filter(|row| row.inbox).count();
    let playing = podcasts.current().and_then(|id| episode_by_id(id));
    let card = MediaCard::new(show.id, show.title)
        .subtitle(show.hosts_listed())
        .cover(Artwork::of(show.cover))
        .playing(podcasts.playing && playing.is_some_and(|episode| episode.show == show.id))
        .on_open(goes(hand, format!("show/{}", show.id)))
        .menu([
            MenuItem::action(
                if followed { "Unfollow" } else { "Follow" },
                turns_following(show.id, followed, hand),
            )
            .into(),
            MenuItem::action("Open show", goes(hand, format!("show/{}", show.id))).into(),
        ]);
    let card = match fresh {
        0 => card,
        fresh => card.badge(format!("{fresh} new")),
    };
    // the newest first already, so the first of those out at the same time stays
    let latest = rows()
        .filter(|row| row.out)
        .reduce(|latest, row| if row.out_at > latest.out_at { row } else { latest });
    match latest {
        Some(latest) => {
            let id = latest.id.clone();
            card.on_play(press(hand, move |podcasts| podcasts.play(&id, None)))
        }
        None => card,
    }
}

/// Shows as a grid of covers, each opening its page, with its latest episode a press away.
pub fn show_grid(
    app: &Podcast,
    shows: impl IntoIterator<Item = &'static Show>,
    label: &'static str,
    hand: &Hand,
) -> MediaGrid {
    let cards: Vec<_> = shows.into_iter().map(|show| show_card(app, show, hand)).collect();
    MediaGrid::new("shows", cards).label(label)
}

/// What a page or a section with nothing in it says, and what fills it.
pub fn nothing(icon: Icon, title: &'static str, says: impl Into<SharedString>, way_out: Option<Button>) -> Empty {
    let empty = Empty::new("nothing", title).icon(icon).description(says);
    match way_out {
        Some(button) => empty.action(button),
        None => empty,
    }
}
