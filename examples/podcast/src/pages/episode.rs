//! An episode: what it is, its notes with times that seek, its chapters, and its transcript, which
//! follows the player.

use gpui::{AnyElement, App, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ButtonVariant, ControlSize, MarkdownView, MetaLine, PageHeader, Section, col, icons, row, tokens,
};
use sokkel_gpui_media::{
    Artwork, ChapterList, SpeakButton, SpeakPress, SpeakState, TrackProgress, Transcript, format_length,
};

use crate::app::{Hand, Podcast};
use crate::catalog::Episode;
use crate::parts::{ago, episode_download, episode_menu, episode_star, nothing, paragraph, press, spoken, standing};
use crate::script::{Script, script_of};

/// The notes in Markdown: the chapters as times that seek, and where to go next.
fn notes_of(episode: &Episode, script: &Script) -> String {
    let show = episode.of();
    let chapters: String = script
        .chapters
        .iter()
        .map(|chapter| {
            let start = chapter.start;
            format!("- [{}](#t={start}) {}\n", format_length(start), chapter.title)
        })
        .collect();
    let before = show
        .episodes()
        .into_iter()
        .find(|other| other.number + 1 == episode.number);
    let before = match before {
        Some(before) => format!(
            ", or the episode before this one, [{}](#/episode/{}).",
            before.title, before.id
        ),
        None => ".".to_owned(),
    };
    format!(
        "### Chapters\n\n{chapters}\n### In this episode\n\nWith {}, recorded at {}. Each line of the transcript \
         plays from where it is said.\n\nMore from [{}](#/show/{}){before}",
        show.hosts_said(),
        episode.place,
        show.title,
        show.id,
    )
}

/// Moves the episode on to `seconds`, or plays it from there.
fn seeks(episode: &'static Episode, hand: &Hand) -> impl Fn(&f64, &mut Window, &mut App) + 'static {
    hand.hear(move |app, to: &f64, window, cx| {
        app.act(window, cx, |podcasts| match podcasts.current() == Some(&episode.id) {
            true => podcasts.seek(*to),
            false => podcasts.play(&episode.id, Some(*to)),
        });
    })
}

pub fn draw(app: &Podcast, episode: &'static Episode, hand: &Hand, window: &Window, cx: &App) -> Vec<AnyElement> {
    let podcasts = &app.podcasts;
    let id = &episode.id;
    let (Some(stands), Some(script)) = (podcasts.episode(id), script_of(id)) else {
        return vec![nothing(icons::PODCAST, "No episode here", "", None).into_any_element()];
    };
    let t = tokens(window, cx);
    let show = episode.of();
    let here = podcasts.current() == Some(id);
    let playing = here && podcasts.playing;
    let position = match here {
        true => podcasts.position(),
        false if stands.played => 0.0,
        false => stands.position,
    };

    let (label, icon) = match playing {
        true => ("Pause".to_owned(), icons::PAUSE),
        false if position > 0.0 => (format!("Resume at {}", format_length(position)), icons::PLAY),
        false => ("Play".to_owned(), icons::PLAY),
    };
    let play = Button::new("play", label)
        .size(ControlSize::Sm)
        .icon(icon.filled())
        .on_click(press(hand, |podcasts| podcasts.play(id, None)));
    let header = PageHeader::new("header", episode.title)
        .meta(
            MetaLine::new()
                .sm()
                .item(format!("Episode {}", episode.number))
                .item(ago(stands.out_at, podcasts))
                .item(spoken(script.duration))
                .item_if(standing(podcasts, id)),
        )
        .action(play)
        .action(episode_star(app, id, hand).variant(ButtonVariant::Outline))
        .action(div().children(episode_download(app, id, hand)))
        .action(episode_menu(app, episode, false, hand));

    let state = match &app.speaking {
        Some(speaking) if speaking.heard() => SpeakState::Playing,
        Some(_) => SpeakState::Loading,
        None => SpeakState::Idle,
    };
    let speak = SpeakButton::new("speak", state)
        .labeled()
        .speak("Hear the summary")
        .on_press(hand.hear(move |app, press: &SpeakPress, window, cx| match press {
            SpeakPress::Speak => app.speak(episode, window, cx),
            SpeakPress::Stop | SpeakPress::Cancel => app.speaking = None,
        }));
    let summary = row()
        .items_start()
        .gap(px(16.0))
        .child(div().size(px(80.0)).flex_none().child(Artwork::of(show.cover).framed()))
        .child(
            col()
                .min_w_0()
                .items_start()
                .gap(px(8.0))
                .child(paragraph(episode.summary, &t))
                .child(speak),
        );

    let (seek, follow) = (seeks(episode, hand), hand.clone());
    let notes = MarkdownView::new("notes", notes_of(episode, &script)).on_link(move |link, window, cx| {
        if let Some(time) = link.strip_prefix("#t=").and_then(|time| time.parse().ok()) {
            seek(&time, window, cx);
        } else if let Some(path) = link.strip_prefix("#/") {
            follow.go(path)(window, cx);
        } else {
            return false;
        }
        true
    });
    let chapters = ChapterList::new("chapters", script.chapters.clone(), script.duration)
        .position(position)
        .playing(playing)
        .progress(TrackProgress::Left)
        .plain()
        .on_seek(seeks(episode, hand));
    let main = col()
        .min_w_0()
        .gap(t.density("page-gap"))
        .child(summary)
        .child(Section::new("notes-box", "Show notes").child(notes))
        .child(
            Section::new("chapters-box", "Chapters")
                .meta(script.chapters.len().to_string())
                .flush()
                .child(chapters),
        );

    let view = window.viewport_size();
    let transcript = Transcript::new("lines", script.lines.clone())
        .position(position)
        .on_seek(seeks(episode, hand));
    let transcript = Section::new("transcript-box", "Transcript")
        .flush()
        .child(div().h(px(448.0).min(view.height * 0.7)).child(transcript));
    // beside the rest from a laptop's width, and wider on a desktop
    let beside = match view.width {
        width if width >= px(1280.0) => Some(px(512.0)),
        width if width >= px(1024.0) => Some(px(448.0)),
        _ => None,
    };
    let body = match beside {
        Some(width) => row()
            .items_start()
            .child(main.flex_1())
            .child(div().flex_none().w(width).child(transcript)),
        None => col().child(main).child(transcript),
    };
    vec![header.into_any_element(), body.gap(px(32.0)).into_any_element()]
}
