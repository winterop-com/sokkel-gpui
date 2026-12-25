//! A show: what it is, following it, and its episodes, all or some of them.

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Button, ControlSize, MetaLine, PageHeader, Segment, Segmented, Toolbar, col, icons, tokens};
use sokkel_gpui_media::Artwork;

use crate::app::{Asked, Hand, Podcast};
use crate::backend::{Download, EpisodeState};
use crate::catalog::Show;
use crate::parts::{EpisodeList, nothing, paragraph, press, small, wide};

/// Which of a show's episodes are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    All,
    Unplayed,
    Downloaded,
    Starred,
}

impl Shown {
    const ALL: [Self; 4] = [Self::All, Self::Unplayed, Self::Downloaded, Self::Starred];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Unplayed => "Unplayed",
            Self::Downloaded => "Downloaded",
            Self::Starred => "Starred",
        }
    }

    fn has(self, row: &EpisodeState) -> bool {
        match self {
            Self::All => true,
            Self::Unplayed => !row.played,
            Self::Downloaded => row.download == Download::Kept,
            Self::Starred => row.starred,
        }
    }
}

pub fn draw(app: &Podcast, show: &'static Show, hand: &Hand, window: &Window, cx: &App) -> Vec<AnyElement> {
    let t = tokens(window, cx);
    let podcasts = &app.podcasts;
    let followed = podcasts.follows(show.id);
    let shown = if app.shown.0 == show.id {
        app.shown.1
    } else {
        Shown::All
    };
    let show_only = move |shown| move |app: &mut Podcast| app.shown = (show.id.into(), shown);

    let rows = show.episodes().into_iter().filter_map(|episode| {
        let row = podcasts.episode(&episode.id)?;
        row.out.then_some((episode, row))
    });
    let out: Vec<_> = rows.collect();
    let started = out.iter().find(|(_, row)| row.position > 0.0 && !row.played);
    // one started and not finished, else the newest not played
    let next = started.or_else(|| out.iter().find(|(_, row)| !row.played));

    let mut header = PageHeader::new("header", show.title).meta(
        MetaLine::new()
            .sm()
            .item(show.hosts_said())
            .item(show.category.label())
            .item(format!("{} episodes", out.len())),
    );
    if let Some((episode, row)) = next {
        let playing = podcasts.playing && podcasts.current() == Some(&episode.id);
        let (label, icon) = match playing {
            true => ("Pause", icons::PAUSE),
            false if row.position > 0.0 => ("Resume", icons::PLAY),
            false => ("Play latest", icons::PLAY),
        };
        let id = &episode.id;
        let play = Button::new("play", label)
            .size(ControlSize::Sm)
            .icon(icon.filled())
            .on_click(press(hand, |podcasts| podcasts.play(id, None)));
        header = header.action(play);
    }
    let follow = match followed {
        true => small("follow", "Following")
            .icon(icons::CHECK)
            .on_click(hand.press(|app, _, _| app.asked = Some(Asked::Unfollow))),
        false => small("follow", "Follow")
            .icon(icons::PLUS)
            .on_click(press(hand, |podcasts| podcasts.subscribe(show.id))),
    };

    let about = div()
        .flex()
        .map(|about| {
            if wide(window) {
                about.flex_row().items_start()
            } else {
                about.flex_col()
            }
        })
        .gap(px(24.0))
        .child(
            div()
                .size(px(128.0))
                .flex_none()
                .child(Artwork::of(show.cover).framed()),
        )
        .child(
            paragraph(show.about, &t)
                .text_color(t.color("muted-foreground"))
                .min_w_0(),
        );

    let filter = Segmented::new(
        "shown",
        "Show",
        Shown::ALL.map(|one| Segment::new(one.label(), one.label())),
    )
    .value(SharedString::from(shown.label()))
    .on_change(hand.hear(move |app, to: &SharedString, _, _| {
        if let Some(one) = Shown::ALL.into_iter().find(|one| to == one.label()) {
            show_only(one)(app);
        }
    }));
    let unplayed: Vec<_> = out
        .iter()
        .filter(|(_, row)| !row.played)
        .map(|(episode, _)| &episode.id)
        .collect();
    let mark = small("mark-all", "Mark all played")
        .icon(icons::CHECK)
        .disabled(unplayed.is_empty())
        .on_click(press(hand, move |podcasts| {
            for id in &unplayed {
                podcasts.mark_played(id, true);
            }
        }));
    let listed: Vec<_> = out
        .iter()
        .filter(|(_, row)| shown.has(row))
        .map(|(episode, _)| *episode)
        .collect();
    let list = match listed.is_empty() {
        true => nothing(
            icons::FILTER,
            "No episodes here",
            format!(
                "None of the episodes of {} is {}.",
                show.title,
                shown.label().to_lowercase()
            ),
            Some(small("show-all", "Show all").on_click(hand.press(move |app, _, _| show_only(Shown::All)(app)))),
        )
        .into_any_element(),
        false => EpisodeList {
            of_show: true,
            ..EpisodeList::new(listed)
        }
        .draw("episodes", app, hand)
        .into_any_element(),
    };
    let episodes = col()
        .gap(px(12.0))
        .child(Toolbar::new("filters", []).search(filter).end(mark))
        .child(list);
    vec![
        header.action(follow).into_any_element(),
        about.into_any_element(),
        episodes.into_any_element(),
    ]
}
