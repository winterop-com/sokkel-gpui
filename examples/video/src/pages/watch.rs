//! One video playing: the player, its channel and actions, what it is about, what people say, and
//! what plays next beside it.

use std::time::Duration;

use gpui::{AnyElement, Context, Div, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    CaptionTrack, ChipBar, CommentComposer, CommentThread, ControlSize, DownloadButton, DownloadProgress,
    DownloadState, IconButton, MenuItem, MetaLine, PaletteCommand, PaletteGroup, PersonAvatar, RelativeTime, Select,
    SelectOption, Shortcut, ShowMore, SwitchField, TextExt as _, TextRole, ThreadComment, Toast, Toolbar, ToolbarItem,
    ToolbarTitle, col, icons, listen, tokens,
};
use sokkel_gpui_media::{
    MediaActions, MediaRating, UpNext, VideoChange, VideoPicture, VideoPlayer, VideoQuality, VideoStats,
    VideoStatsOverlay, VideoStatsTone, WatchLayout,
};
use tidevann_shared::Demo as _;

use crate::app::{Hand, VideoSite, say};
use crate::catalog::{Person, VIEWER, Video};
use crate::clips::{Frame, Rendition, bandwidth_at, cue_at};
use crate::data::{Comment, ENGLISH, Playlist};
use crate::dialogs::Sharing;
use crate::format::{bitrate_of, bytes_of, days_ago, plural, short, views_of};
use crate::next;
use crate::parts::{Stands, listed};

/// How long Up next counts before it plays the next video by itself.
const COUNTDOWN: Duration = Duration::from_secs(8);

/// The window from which Auto plays 480p in place of 360p.
const WIDE: f32 = 700.0;

/// What the list beside the player is narrowed to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Channel,
    Topic,
    Unwatched,
}

impl Filter {
    const ALL: [Self; 4] = [Self::All, Self::Channel, Self::Topic, Self::Unwatched];

    fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Channel => "channel",
            Self::Topic => "topic",
            Self::Unwatched => "unwatched",
        }
    }
}

pub fn draw(
    app: &mut VideoSite,
    video: &'static Video,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<VideoSite>,
) -> AnyElement {
    app.keep_playing(cx);
    let wide = window.viewport_size().width >= px(WIDE);
    let auto = if wide { Rendition::P480 } else { Rendition::P360 };
    let rendition = app.prefs.quality.unwrap_or(auto);
    let position = app.playing.as_ref().map_or(0.0, |playing| playing.position);
    let last = video.duration - 1.0 / crate::clips::FPS;
    let frame = Frame::at(video, rendition, position.min(last));
    app.screen.ask(video, frame, window, cx);
    listen("watch", keys(video, hand), window, cx);
    let t = tokens(window, cx);
    let (rating, likes) = (app.keeps.rating(video), video.likes);
    let actions = MediaActions::new("actions", actions(app, video, rendition, hand))
        .rating(rating.map(|like| if like { MediaRating::Like } else { MediaRating::Dislike }))
        .likes(f64::from(likes + u32::from(rating == Some(true))))
        .on_rating(hand.hear(move |app, rating: &Option<MediaRating>, _, _| {
            app.keeps.rate(video, rating.map(|rating| rating == MediaRating::Like));
        }))
        .menu([MenuItem::check(
            "Stats",
            app.prefs.stats,
            hand.press(|app, _, _| app.prefs.stats = !app.prefs.stats),
        )
        .icon(icons::ACTIVITY)]);
    let channel = video.channel();
    let channel = app
        .channel(channel, hand)
        .followers(f64::from(app.keeps.followers(channel)))
        .actions(actions);
    let facts = MetaLine::new()
        .sm()
        .strong()
        .item(views_of(app.keeps.views(video)))
        .item(days_ago(video.days))
        .item(video.topic.word());
    let under = col()
        .w_full()
        .gap(px(16.0))
        .child(div().text_role(&t, TextRole::PageTitle).child(video.title))
        .child(channel)
        .child(ShowMore::new("about", video.description).well().head(facts))
        .child(comments(app, video, hand));
    WatchLayout::new("watch", player(app, video, auto, hand))
        .theater(app.prefs.theater)
        .under(under)
        .aside(aside(app, video, hand))
        .into_any_element()
}

fn player(app: &VideoSite, video: &'static Video, auto: Rendition, hand: &Hand) -> AnyElement {
    let Some(playing) = &app.playing else {
        return gpui::Empty.into_any_element();
    };
    let picture = match app.screen.picture(video) {
        Some(picture) => gpui::ImageSource::Render(picture),
        None => app.stills.of(video),
    };
    let sizes = Rendition::ALL
        .map(|one| VideoQuality::new(one.key(), one.label()).detail(SharedString::from(bitrate_of(one.bitrate()))));
    let by_itself = VideoQuality::new("auto", "Auto").detail(SharedString::from(auto.label()));
    let sizes = [by_itself].into_iter().chain(sizes);
    let theater = app.prefs.theater;
    let theater = IconButton::new("theater", icons::RECTANGLE_HORIZONTAL, theater_words(theater))
        .on_picture()
        .pressed(theater)
        .on_click(hand.press(|app, _, _| app.prefs.theater = !app.prefs.theater));
    let cover = playing.ended.then(|| app.next_video()).flatten().map(|next| {
        UpNext::new("next", next.title)
            .subtitle(SharedString::from(next.channel().name))
            .cover(app.still(next))
            .countdown(app.prefs.autoplay.then_some(COUNTDOWN))
            .on_play(hand.act(|app, _, _| app.play_next()))
            .on_cancel(
                SharedString::from("Stay here"),
                hand.act(|app, _, _| {
                    if let Some(playing) = &mut app.playing {
                        playing.ended = false;
                    }
                }),
            )
    });
    let rendition = app.prefs.quality.unwrap_or(auto);
    let stats = app.prefs.stats.then(|| stats(app, video, rendition, hand));
    let cue = cue_at(video, playing.position).filter(|_| app.prefs.captions.on);
    VideoPlayer::new("player", VideoPicture::new("picture", picture))
        .title(video.title)
        .playing(playing.on)
        .started(playing.started)
        .position(playing.position, video.duration)
        .loaded([(0.0, video.duration)])
        .volume(app.volume)
        .muted(app.muted)
        .rate(playing.rate)
        .qualities(sizes, app.prefs.quality.map_or("auto", Rendition::key))
        .captions(
            [CaptionTrack::new("English").language(ENGLISH)],
            app.prefs.captions.choice(),
            app.prefs.captions.style(),
        )
        .cue(cue.map(SharedString::from))
        .overlay::<VideoStatsOverlay>(stats)
        .cover::<UpNext>(cover)
        .actions(theater)
        .fullscreen(playing.fullscreen)
        .keys(false)
        .on_change(hand.hear(|app, change: &VideoChange, _, cx| app.answer(change, cx)))
        .into_any_element()
}

fn theater_words(on: bool) -> &'static str {
    if on { "Leave theater mode" } else { "Theater mode" }
}

fn stats(app: &VideoSite, video: &Video, rendition: Rendition, hand: &Hand) -> VideoStatsOverlay {
    let position = app.playing.as_ref().map_or(0.0, |playing| playing.position);
    let (due, dropped) = (app.screen.due, app.screen.dropped);
    let ahead = video.duration - position;
    // a drop or two at the start is no trouble, nor one in a hundred after it
    let smooth = ahead > 1.0 && f64::from(dropped) <= (f64::from(due) * 0.01).max(2.0);
    let (headline, tone) = match smooth {
        true => ("Playing smoothly", VideoStatsTone::Good),
        false => ("Filling the buffer", VideoStatsTone::Warning),
    };
    let reading = VideoStats {
        resolution: Some(rendition.size()),
        bitrate: Some(f64::from(rendition.bitrate())),
        bandwidth: Some(bandwidth_at(position)),
        buffer_ahead: ahead,
        dropped_frames: Some(dropped.into()),
        total_frames: Some(due.into()),
        level: Some(rendition.level()),
    };
    let auto = if app.prefs.quality.is_none() { ", Auto" } else { "" };
    VideoStatsOverlay::new("stats", reading)
        .headline(headline, tone)
        .fact("Quality", format!("{}{auto}", rendition.label()))
        .fact("Picture", "Painted as it plays")
        .fact("Clip size", bytes_of(rendition.bytes(video)))
        .on_close(hand.act(|app, _, _| app.prefs.stats = false))
}

fn actions(app: &VideoSite, video: &'static Video, rendition: Rendition, hand: &Hand) -> [ToolbarItem; 3] {
    let kept = app.keeps.downloads.get(video.id);
    let share = app.fetching.get(video.id).map(|fetch| fetch.share);
    let saved = app.keeps.playlists.rows().iter().any(|list| list.holds(video));
    let (state, words) = match (kept, share) {
        (Some(_), _) => (DownloadState::Kept, "Downloaded".to_owned()),
        (None, Some(share)) => (
            DownloadState::Running(DownloadProgress::Share(share)),
            format!("Downloading {:.0}%", share * 100.0),
        ),
        (None, None) => (DownloadState::Idle, "Download".to_owned()),
    };
    let detail = kept.map(|kept| {
        let (bytes, label) = (bytes_of(kept.bytes), kept.rendition.label());
        SharedString::from(format!("On this device, {bytes}, {label}"))
    });
    let is_kept = kept.is_some();
    let start = hand.act(move |app, window, cx| app.download(video, rendition, window, cx));
    let folded = hand.act(move |app, window, cx| match is_kept {
        true => app.go("downloads"),
        false => app.download(video, rendition, window, cx),
    });
    let hand = hand.clone();
    [
        ToolbarItem::new("share", "Share", hand.act(move |app, _, _| app.share_now(video))).icon(icons::SHARE_2),
        ToolbarItem::new(
            "save",
            if saved { "Saved" } else { "Save" },
            hand.act(move |app, _, _| app.saving = Some(video)),
        )
        .icon(if saved {
            icons::BOOKMARK.filled()
        } else {
            icons::BOOKMARK
        })
        .pressed(saved),
        ToolbarItem::new("download", words, folded)
            .icon(icons::DOWNLOAD)
            .drawn(move |_, _| {
                let start = start.clone();
                DownloadButton::new("download", state)
                    .size(ControlSize::Sm)
                    .kept_detail(detail.clone())
                    .on_download(move |_, window, cx| start(window, cx))
                    .on_cancel(hand.press(move |app, window, cx| app.cancel_download(video, window, cx)))
                    .on_remove(hand.press(move |app, window, cx| app.remove_download(video, window, cx)))
            }),
    ]
}

impl VideoSite {
    /// Opens Share for what plays, which may start where it is now.
    fn share_now(&mut self, video: &'static Video) {
        let at = self.playing.as_ref().map(|playing| playing.position);
        self.sharing = Some(Sharing::of(video, at));
    }
}

fn keys(video: &'static Video, hand: &Hand) -> Vec<Shortcut> {
    let key = |keys: &str, label: String, act: fn(&mut VideoSite, &mut Context<VideoSite>)| {
        let act = hand.act(move |app, _, cx| act(app, cx));
        Shortcut::new(keys, act).label(label).group("Video")
    };
    let named = [
        key("k", "Play or pause".into(), |app, cx| app.toggle_play(cx)),
        key("space", "Play or pause".into(), |app, cx| app.toggle_play(cx)),
        key("j", "Back 10 seconds".into(), |app, _| app.seek_by(-10.0)).repeats(),
        key("l", "Forward 10 seconds".into(), |app, _| app.seek_by(10.0)).repeats(),
        key("left", "Back 5 seconds".into(), |app, _| app.seek_by(-5.0)).repeats(),
        key("right", "Forward 5 seconds".into(), |app, _| app.seek_by(5.0)).repeats(),
        key("m", "Mute".into(), |app, _| app.muted = !app.muted),
        key("f", "Full screen".into(), |app, _| {
            if let Some(playing) = &mut app.playing {
                playing.fullscreen = !playing.fullscreen;
            }
        }),
        key("c", "Captions on or off".into(), |app, _| {
            app.prefs.captions.on = !app.prefs.captions.on;
        }),
        key("t", "Theater mode".into(), |app, _| {
            app.prefs.theater = !app.prefs.theater;
        }),
        key("i", "Stats".into(), |app, _| app.prefs.stats = !app.prefs.stats),
        key("shift-n", "Next video".into(), |app, _| app.play_next()),
    ];
    let tenths = (0..10).map(|tenth| {
        let to = video.duration * f64::from(tenth) / 10.0;
        Shortcut::new(&tenth.to_string(), hand.act(move |app, _, _| app.seek(to)))
            .label(format!("Go to {}%", tenth * 10))
            .group("Video")
    });
    named.into_iter().chain(tenths).collect()
}

/// What the palette can do with the video that plays.
pub fn commands(app: &VideoSite, video: &'static Video, hand: &Hand) -> PaletteGroup {
    let stats = if app.prefs.stats {
        "Hide the stats"
    } else {
        "Show the stats"
    };
    let theater = theater_words(app.prefs.theater);
    PaletteGroup::new(
        "This video",
        [
            PaletteCommand::new(
                "watch-theater",
                theater,
                hand.act(|app, _, _| app.prefs.theater = !app.prefs.theater),
            )
            .icon(icons::RECTANGLE_HORIZONTAL)
            .keys("t"),
            PaletteCommand::new(
                "watch-stats",
                stats,
                hand.act(|app, _, _| app.prefs.stats = !app.prefs.stats),
            )
            .icon(icons::ACTIVITY)
            .keys("i"),
            PaletteCommand::new(
                "watch-captions",
                "Captions on or off",
                hand.act(|app, _, _| app.prefs.captions.on = !app.prefs.captions.on),
            )
            .icon(icons::CAPTIONS)
            .keys("c"),
            PaletteCommand::new(
                "watch-share",
                "Share this video",
                hand.act(move |app, _, _| app.share_now(video)),
            )
            .icon(icons::SHARE_2),
            PaletteCommand::new(
                "watch-save",
                "Save this video",
                hand.act(move |app, _, _| app.saving = Some(video)),
            )
            .icon(icons::BOOKMARK),
        ],
    )
}

/// What plays next, with Autoplay and chips that narrow it, or the playlist that plays.
fn aside(app: &VideoSite, video: &'static Video, hand: &Hand) -> Div {
    let autoplay = SwitchField::new("autoplay", "Autoplay")
        .explain("Plays what is next when this video ends")
        .checked(app.prefs.autoplay)
        .on_change(hand.hear(|app, on: &bool, _, _| app.prefs.autoplay = *on));
    let head = |title: &str| {
        Toolbar::new("next-bar", [])
            .child(ToolbarTitle::new(title.to_owned()).level(2))
            .end(autoplay)
    };
    let list = app.playing.as_ref().and_then(|playing| playing.list.as_ref());
    let aside = col().w_full().gap(px(12.0));
    if let Some(list) = list.and_then(|id| app.keeps.playlists.get(id)) {
        return aside.children(playlist(app, list, video, head(&list.name), hand));
    }
    let chosen = app.open.filter;
    let channel = video.channel();
    let chips = Filter::ALL.map(|filter| {
        let word = match filter {
            Filter::All => "All".to_owned(),
            Filter::Channel => format!("From {}", channel.name),
            Filter::Topic => video.topic.word().to_owned(),
            Filter::Unwatched => "Not watched".to_owned(),
        };
        (filter.key(), word)
    });
    let chips = ChipBar::new("narrow", "Narrow what plays next", chips, chosen.key()).on_change(hand.hear(
        |app, to: &SharedString, _, _| {
            let filter = Filter::ALL.into_iter().find(|filter| *to == filter.key());
            app.open.filter = filter.unwrap_or_default();
        },
    ));
    let shown = next::up_next(video).into_iter().filter(|one| match chosen {
        Filter::All => true,
        Filter::Channel => one.channel().id == channel.id,
        Filter::Topic => one.topic == video.topic,
        Filter::Unwatched => !app.keeps.seen(one).is_some_and(|row| row.finished),
    });
    let cards = shown.map(|one| {
        let stands = Stands {
            beside: true,
            ..Stands::default()
        };
        app.card(one, stands, hand)
    });
    aside
        .child(head("Up next"))
        .child(chips)
        .child(listed("next-cards", cards.collect::<Vec<_>>()))
}

fn playlist(app: &VideoSite, list: &Playlist, video: &Video, head: Toolbar, hand: &Hand) -> [AnyElement; 2] {
    let videos = list.shown();
    let at = videos.iter().position(|one| one.id == video.id);
    let place = format!("{} of {}", at.map_or(0, |at| at + 1), videos.len());
    let cards = videos.into_iter().map(|one| {
        let stands = Stands {
            beside: true,
            list: Some(&list.id),
            playing: one.id == video.id,
            ..Stands::default()
        };
        app.card(one, stands, hand)
    });
    let head = col()
        .w_full()
        .gap(px(4.0))
        .child(head)
        .child(MetaLine::new().item("Playlist").item(place));
    [
        head.into_any_element(),
        listed("next-cards", cards.collect::<Vec<_>>()).into_any_element(),
    ]
}

/// A comment as the thread draws it, the answers to it under it, oldest first.
fn thread_of(comment: &Comment, all: &[&Comment], owner: Person) -> ThreadComment {
    let mut replies: Vec<_> = all
        .iter()
        .filter(|one| one.parent.as_deref() == Some(&comment.id))
        .collect();
    replies.sort_by_key(|one| one.at);
    let time = SharedString::from(format!("time-{}", comment.id));
    ThreadComment::new(comment.id.clone(), comment.author.name(), comment.text.clone())
        .color(comment.author.color())
        .time(RelativeTime::new(time, comment.at))
        .likes((comment.likes > 0).then(|| short(comment.likes).into()))
        .liked(comment.liked)
        .disliked(comment.disliked)
        .pinned(comment.pinned)
        .creator(comment.author == owner)
        .reactions(comment.reactions.iter().cloned())
        .replies(replies.into_iter().map(|reply| thread_of(reply, all, owner)))
}

/// The comments of a video that answer none, in the order the viewer asked for.
pub fn top_of<'a>(here: &[&'a Comment], newest: bool) -> Vec<&'a Comment> {
    use std::cmp::Reverse;
    let mut top: Vec<_> = here.iter().copied().filter(|one| one.parent.is_none()).collect();
    match newest {
        true => top.sort_by_key(|one| Reverse(one.at)),
        false => top.sort_by_key(|one| Reverse((one.pinned, one.likes, one.at))),
    }
    top
}

fn comments(app: &VideoSite, video: &'static Video, hand: &Hand) -> impl IntoElement + use<> {
    let here = app.keeps.comments_on(video);
    let owner = video.channel().owner;
    let top = top_of(&here, app.open.newest);
    let threads: Vec<_> = top.into_iter().map(|one| thread_of(one, &here, owner)).collect();
    let order = Select::new(
        "comment-order",
        "Sort by",
        [("top", "Top comments"), ("new", "Newest first")]
            .map(|(value, label)| SelectOption::new(value, label).icon(icons::SLIDERS_HORIZONTAL)),
    )
    .quiet()
    .size(ControlSize::Sm)
    .value(SharedString::from(if app.open.newest { "new" } else { "top" }))
    .on_change(hand.hear(|app, to: &SharedString, _, _| app.open.newest = to == "new"));
    let bar = Toolbar::new("comment-bar", [])
        .child(ToolbarTitle::new(plural(here.len(), "comment")))
        .end(order);
    let me = PersonAvatar::new(VIEWER.name()).color(VIEWER.color());
    let composer = CommentComposer::new("composer", me).on_submit(hand.hear(move |app, text: &SharedString, _, cx| {
        app.keeps.say(video, None, text, sokkel_gpui::now(cx));
    }));
    let reply = {
        let hand = hand.clone();
        move |id: &SharedString, text: &SharedString, window: &mut Window, cx: &mut gpui::App| {
            let (id, text) = (id.clone(), text.clone());
            hand.act(move |app, _, cx| app.keeps.say(video, Some(&id), &text, sokkel_gpui::now(cx)))(window, cx);
        }
    };
    let react = {
        let hand = hand.clone();
        move |id: &SharedString, emoji: &str, name: &str, window: &mut Window, cx: &mut gpui::App| {
            let (id, emoji, name) = (id.clone(), emoji.to_owned(), name.to_owned());
            hand.act(move |app, _, _| app.keeps.react(&id, &emoji, &name))(window, cx);
        }
    };
    let thread = CommentThread::new("thread", threads)
        .viewer(VIEWER.name(), VIEWER.color())
        .pinned_by(owner.name())
        .on_like(hand.hear(|app, id: &SharedString, _, _| app.keeps.like_comment(id)))
        .on_dislike(hand.hear(|app, id: &SharedString, _, _| app.keeps.dislike_comment(id)))
        .on_reply(reply)
        .on_reaction(react)
        .menu(menu(hand));
    col()
        .id("comments")
        .role(gpui::Role::Region)
        .aria_label("Comments")
        .w_full()
        .gap(px(16.0))
        .child(bar)
        .child(composer)
        .child(thread)
}

/// Delete for the viewer's own comments, Report for the rest.
fn menu(hand: &Hand) -> impl Fn(&SharedString, &gpui::App) -> Vec<MenuItem> + 'static {
    let hand = hand.clone();
    move |id, cx| {
        let author = hand.read(cx, |app| app.keeps.comments.get(id).map(|row| row.author));
        let id = id.clone();
        let entry = if author.flatten() == Some(VIEWER) {
            let delete = hand.press(move |app, window, cx| {
                app.keeps.unsay(&id);
                say("Comment deleted", window, cx);
            });
            MenuItem::action("Delete", delete).icon(icons::TRASH_2).destructive()
        } else {
            let again = hand.clone();
            let report = hand.press(move |app, window, cx| {
                app.keeps.comments.update(&id, |row| row.reported = true).ok();
                let id = id.clone();
                let undo = again.press(move |app, _, _| {
                    app.keeps.comments.update(&id, |row| row.reported = false).ok();
                });
                Toast::new("Reported, and hidden for you")
                    .action("Undo", undo)
                    .show(window, cx);
            });
            MenuItem::action("Report", report).icon(icons::FLAG)
        };
        vec![entry.into()]
    }
}
