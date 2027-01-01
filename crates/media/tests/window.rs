//! What the parts for sound and video do in a window when what a hand holds goes away under it.
//! `cargo test -p sokkel-gpui-media --test window -- camera` runs those whose name holds "camera".

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Entity, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput,
    Point, RenderImage, SharedString, div, point, prelude::*, px,
};
use image::{Frame, RgbaImage};
use sokkel_gpui::{Appearance, Button, IconButton, MenuItem, Motion, Moved, ToolbarItem, col, icons, set_appearance};
use sokkel_gpui_media::{
    AudioChange, AudioPlayer, Camera as Feed, CameraControl, CameraMove, CameraState, CameraWall, CaptionChoice,
    CaptionStyle, CaptionTrack, ClipChange, ClipTimeline, ClipTrackKind, MediaActions, MediaBar, MediaCard,
    MediaChange, MediaGrid, MediaRating, MediaSlider, SoundEffect, SoundVisualizer, TimelineClip, TimelineTrack, Track,
    TrackList, Transcript, TranscriptLine, UpNext, VideoChange, VideoPicture, VideoPlayer, VideoQuality,
    VideoSoundTrack,
};
use sokkel_gpui_testkit::{Held, Stage, Test, run, stage};

const TESTS: &[Test] = &[
    ("a_player_in_a_tile_has_no_controls", a_player_in_a_tile_has_no_controls),
    (
        "camera_stops_when_shut_or_taken_away",
        camera_stops_when_shut_or_taken_away,
    ),
    (
        "camera_zoom_held_by_a_key_stops_as_the_focus_goes",
        camera_zoom_stops_as_the_focus_goes,
    ),
    (
        "a_scrub_ends_when_the_length_is_gone",
        a_scrub_ends_when_the_length_is_gone,
    ),
    (
        "a_clip_moved_faster_than_a_frame_lands",
        a_clip_moved_faster_than_a_frame_lands,
    ),
    ("up_next_plays_once_its_countdown_is_out", up_next_plays_once),
    ("a_rating_pressed_again_is_taken_back", a_rating_is_taken_back),
    ("actions_fold_into_more_and_back", actions_fold_into_more),
    ("a_row_of_videos_is_as_tall_as_its_titles", a_row_of_videos_fits),
    ("a_cards_menu_does_not_open_the_card", a_cards_menu_stays),
    ("a_transcript_line_seeks_to_its_start", a_transcript_line_seeks),
    ("a_players_words_lead_to_what_plays", a_players_words_lead_on),
    ("a_video_is_played_by_presses_and_keys", a_video_is_played),
    ("a_louder_video_is_not_muted", a_louder_video_is_not_muted),
    ("a_videos_controls_rest_while_it_plays", a_videos_controls_rest),
    ("a_video_fills_its_box", a_video_fills),
    ("a_video_in_full_screen_stays_in_its_place", a_video_stays_in_place),
    ("a_videos_sound_track_is_chosen", a_sound_track_is_chosen),
    ("a_video_steps_through_a_list", a_video_steps),
    (
        "a_players_steps_leave_the_chapters_at_their_ends",
        steps_leave_the_chapters,
    ),
    ("a_videos_controls_stay_inside_it", a_videos_controls_fit),
    (
        "a_video_keeps_its_keys_in_and_out_of_full_screen",
        a_video_keeps_its_keys,
    ),
    #[cfg(target_os = "macos")]
    (
        "a_decoders_frame_is_drawn_as_an_image_is",
        surface::is_drawn_as_an_image_is,
    ),
    ("sound_pictures_keep_their_own_trails", sound_pictures_keep_their_trails),
    ("a_long_list_draws_what_is_in_view", a_long_list_draws_what_is_in_view),
    ("a_recording_is_played_by_presses_and_keys", a_recording_is_played),
    ("a_recording_is_sought_by_a_drag", a_recording_is_sought_by_a_drag),
    (
        "a_recording_of_no_length_has_no_seek",
        a_recording_of_no_length_has_no_seek,
    ),
    (
        "a_recording_keeps_its_slider_past_an_hour",
        a_recording_keeps_its_slider,
    ),
    ("a_recording_fits_a_phone", a_recording_fits_a_phone),
    ("two_recordings_are_apart", two_recordings_are_apart),
    #[cfg(target_os = "macos")]
    ("a_frame_that_cannot_be_drawn_is_refused", surface::is_refused),
];

#[cfg(target_os = "macos")]
#[path = "window/surface.rs"]
mod surface;

fn main() {
    run(TESTS);
}

#[derive(Clone, Copy, PartialEq)]
enum Standing {
    There,
    Shut,
    Reason,
    Gone,
}

struct Camera {
    stands: Standing,
    told: Vec<String>,
}

fn camera(stands: Standing) -> (Stage, Entity<Held<Camera>>) {
    let told = Vec::new();
    stage(Camera { stands, told }, |camera, _, cx| {
        let moved = cx.listener(|view, way: &Option<CameraMove>, _, cx| {
            view.state.told.push(match way {
                Some(way) => format!("pan {}", way.pan),
                None => "stop".into(),
            });
            cx.notify();
        });
        let zoomed = cx.listener(|view, by: &i8, _, cx| {
            view.state.told.push(format!("zoom {by}"));
            cx.notify();
        });
        let away = (camera.stands == Standing::Reason).then(|| SharedString::from("The camera is away"));
        let control = CameraControl::new("camera")
            .disabled(camera.stands == Standing::Shut)
            .reason(away)
            .on_move(moved)
            .on_zoom(zoomed);
        div().children((camera.stands != Standing::Gone).then_some(control))
    })
}

fn stand<S>(stage: &mut Stage, view: &Entity<Held<S>>, change: impl FnOnce(&mut S)) {
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            change(&mut view.state);
            cx.notify();
        })
    });
}

fn camera_stops_when_shut_or_taken_away() {
    for next in [Standing::Shut, Standing::Reason, Standing::Gone] {
        let (mut stage, view) = camera(Standing::There);
        let at = stage.find("Pan right").center();
        stage.drag_and_hold(at, at);
        stand(&mut stage, &view, |camera| camera.stands = next);
        let told = stage.update(|_, cx| view.read(cx).state.told.clone());
        assert_eq!(told, ["pan 1", "stop"]);
    }
}

fn camera_zoom_stops_as_the_focus_goes() {
    let (mut stage, view) = camera(Standing::There);
    stage.keys("tab tab");
    stage.update(|window, cx| {
        let keystroke = Keystroke::parse("enter").expect("a key");
        let down = KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        };
        window.dispatch_event(PlatformInput::KeyDown(down), cx);
    });
    stage.update(|window, cx| window.blur(cx));
    let told = stage.update(|_, cx| view.read(cx).state.told.clone());
    assert_eq!(told, ["zoom 1", "zoom 0"]);
}

struct Sound {
    length: f64,
    there: bool,
    scrubs: Vec<Option<f64>>,
}

fn a_scrub_ends_when_the_length_is_gone() {
    let ends: [fn(&mut Sound); 3] = [
        |sound| sound.length = 0.0,
        |sound| sound.length = f64::NAN,
        |sound| sound.there = false,
    ];
    for end in ends {
        let sound = Sound {
            length: 100.0,
            there: true,
            scrubs: Vec::new(),
        };
        let (mut stage, view) = stage(sound, |sound, _, cx| {
            let scrubbed = cx.listener(|view, at: &Option<f64>, _, cx| {
                view.state.scrubs.push(*at);
                cx.notify();
            });
            let slider = MediaSlider::new("position", "Position")
                .max(sound.length)
                .on_change(|_, _, _| {})
                .on_scrub(scrubbed);
            div().flex().children(sound.there.then_some(slider))
        });
        let at = stage.find("Position").center();
        stage.drag_and_hold(at, at + point(px(40.0), px(0.0)));
        stand(&mut stage, &view, end);
        let scrubs = stage.update(|_, cx| view.read(cx).state.scrubs.clone());
        assert!(scrubs[0].is_some());
        assert_eq!(scrubs.iter().filter(|at| at.is_none()).count(), 1);
        assert_eq!(scrubs.last(), Some(&None));
    }
}

fn a_clip_moved_faster_than_a_frame_lands() {
    let (mut stage, view) = stage(Vec::<ClipChange>::new(), |_, _, cx| {
        let changed = cx.listener(|view, changes: &[ClipChange], _, _| view.state.extend_from_slice(changes));
        let tracks = [TimelineTrack::new("v", "Picture", ClipTrackKind::Video)];
        let clips = [TimelineClip::new("a", "v", 0.0, 4.0, "Dawn")];
        let timeline = ClipTimeline::new("edit", tracks, clips).duration(30.0);
        div().size_full().child(timeline.snap(false).on_clips_change(changed))
    });
    let from = stage.find("Dawn, 00:00:00:00 to 00:00:04:00").center();
    let to: Point<Pixels> = from + point(px(100.0), px(0.0));
    let button = MouseButton::Left;
    stage.move_to(from);
    // no frame is drawn between these
    stage.update(|window, cx| {
        let down = MouseDownEvent {
            button,
            position: from,
            click_count: 1,
            ..Default::default()
        };
        let carried = MouseMoveEvent {
            position: to,
            pressed_button: Some(button),
            ..Default::default()
        };
        let up = MouseUpEvent {
            button,
            position: to,
            click_count: 1,
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        window.dispatch_event(PlatformInput::MouseMove(carried), cx);
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
    });
    let changes = stage.update(|_, cx| view.read(cx).state.clone());
    assert_eq!(changes.len(), 1);
    let heard = stage.heard();
    assert!(
        heard.len() == 1 && heard[0].starts_with("Dawn moved to 00:00:"),
        "{heard:?}"
    );
    assert!(changes[0].start.is_some_and(|start| start > 1.0));
}

struct Next {
    title: &'static str,
    paused: bool,
    played: usize,
}

fn up_next_plays_once() {
    let next = Next {
        title: "Low Tide",
        paused: false,
        played: 0,
    };
    let (mut stage, view) = stage(next, |next, _, cx| {
        let view = cx.entity();
        UpNext::new("next", next.title)
            .countdown(Duration::from_secs(3))
            .paused(next.paused)
            .on_play(move |_, cx| view.update(cx, |view, _| view.state.played += 1))
    });
    let played = |stage: &mut Stage| stage.update(|_, cx| view.read(cx).state.played);
    stage.advance(Duration::from_secs(2));
    stand(&mut stage, &view, |next| next.paused = true);
    stage.advance(Duration::from_secs(9));
    assert_eq!(played(&mut stage), 0);
    stand(&mut stage, &view, |next| next.paused = false);
    stage.advance(Duration::from_millis(1100));
    stage.advance(Duration::from_secs(5));
    assert_eq!(played(&mut stage), 1);
    // another title counts from the start
    stand(&mut stage, &view, |next| next.title = "Nightly Export");
    stage.advance(Duration::from_secs(2));
    assert_eq!(played(&mut stage), 1);
    stage.advance(Duration::from_millis(1100));
    assert_eq!(played(&mut stage), 2);
}

fn a_rating_is_taken_back() {
    let (mut stage, view) = stage(None::<MediaRating>, |rating, _, cx| {
        let rated = cx.listener(|view, rating: &Option<MediaRating>, _, cx| {
            view.state = *rating;
            cx.notify();
        });
        MediaActions::new("actions", []).rating(*rating).on_rating(rated)
    });
    let rating = |stage: &mut Stage| stage.update(|_, cx| view.read(cx).state);
    for (press, then) in [
        ("Like", Some(MediaRating::Like)),
        ("Dislike", Some(MediaRating::Dislike)),
        ("Dislike", None),
    ] {
        stage.click(press);
        assert_eq!(rating(&mut stage), then);
    }
}

fn actions_fold_into_more() {
    let (mut stage, view) = stage(640.0, |width: &f32, _, _| {
        let action = |name: &'static str| ToolbarItem::new(name, name, |_, _| {});
        let actions = MediaActions::new("actions", ["Share", "Save", "Download"].map(action))
            .likes(4120.0)
            .menu([MenuItem::check("Stats", false, |_, _, _| {})])
            .on_rating(|_, _, _| {});
        div().w(px(*width)).child(actions)
    });
    stage.settle();
    assert!(stage.has("Download") && stage.has("Like: 4.1K"));
    stand(&mut stage, &view, |width| *width = 260.0);
    stage.settle();
    assert!(stage.has("Share") && !stage.has("Download"));
    stage.click("More");
    assert!(stage.has("Download") && stage.has("Stats"));
}

fn a_transcript_line_seeks() {
    let (mut stage, view) = stage(None::<f64>, |sought, _, cx| {
        let seek = cx.listener(|view, to: &f64, _, cx| {
            view.state = Some(*to);
            cx.notify();
        });
        let lines = [(0.0, "Welcome back."), (6.5, "The tide is out.")];
        let lines = lines.map(|(start, text)| TranscriptLine::new(start, text));
        let words = Transcript::new("said", lines)
            .position(sought.unwrap_or(0.0))
            .on_seek(seek);
        div().size(px(320.0)).child(words)
    });
    stage.click("Play from 0:06: The tide is out.");
    assert_eq!(stage.update(|_, cx| view.read(cx).state), Some(6.5));
}

fn a_players_words_lead_on() {
    let (mut stage, view) = stage((false, Vec::<&str>::new()), |state, _, cx| {
        let go = |to: &'static str| {
            let view = cx.weak_entity();
            move |_: &mut gpui::Window, cx: &mut gpui::App| {
                view.update(cx, |held, _| held.state.1.push(to)).unwrap();
            }
        };
        let lines = [TranscriptLine::new(0.0, "Low water is at seven.")];
        let bar = MediaBar::new("player", "Two harbors")
            .on_title(go("episode"))
            .subtitle("Low Tide Hours")
            .on_subtitle(go("show"))
            .lyrics(move |_, _| Transcript::new("lines", lines.clone()).on_seek(|_, _, _| {}))
            .lyrics_name("Transcript")
            .fullscreen(state.0)
            .on_change(cx.listener(|held, change: &MediaChange, _, cx| {
                if let MediaChange::Fullscreen(open) = change {
                    held.state.0 = *open;
                    cx.notify();
                }
            }));
        div().size_full().child(bar)
    });
    stage.click("Two harbors");
    stage.click("Low Tide Hours");
    assert_eq!(stage.update(|_, cx| view.read(cx).state.1.clone()), ["episode", "show"]);
    stand(&mut stage, &view, |state| state.0 = true);
    stage.click("Transcript");
    assert!(stage.has("Play from 0:00: Low water is at seven."));
}

/// A player that does as it is asked, and what it was asked.
#[derive(Default)]
struct Played {
    playing: bool,
    at: f64,
    asked: Vec<VideoChange>,
}

fn played() -> (Stage, Entity<Held<Played>>) {
    stage(Played::default(), |played: &Played, _, cx| {
        let change = cx.listener(|view: &mut Held<Played>, change: &VideoChange, _, cx| {
            match change {
                VideoChange::Playing(playing) => view.state.playing = *playing,
                VideoChange::Seek(at) => view.state.at = *at,
                _ => {}
            }
            view.state.asked.push(change.clone());
            cx.notify();
        });
        let picture = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(16, 9))]));
        let player = VideoPlayer::new("video", VideoPicture::new("frame", picture))
            .title("Harbor quay")
            .started(true)
            .playing(played.playing)
            .position(played.at, 60.0)
            .on_change(change);
        div().w(px(640.0)).child(player)
    })
}

fn a_video_fills() {
    let (mut stage, view) = stage((false, false), |&(fills, open), _, cx| {
        let picture = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(16, 9))]));
        let player = VideoPlayer::new("video", VideoPicture::new("frame", picture))
            .started(true)
            .fullscreen(open)
            .on_change(cx.listener(|view, change: &VideoChange, _, cx| {
                if let VideoChange::Fullscreen(open) = change {
                    view.state.1 = *open;
                    cx.notify();
                }
            }));
        let player = if fills { player.fill() } else { player };
        div().w(px(480.0)).h(px(460.0)).child(player)
    });
    // sixteen by nine: 270 tall
    assert!(stage.find("Fullscreen").bottom() < px(270.0));
    stand(&mut stage, &view, |state| state.0 = true);
    let foot = stage.find("Fullscreen").bottom();
    assert!(foot > px(430.0) && foot < px(460.0), "at the foot of the box: {foot:?}");
    // it fills its box and is still not in full screen, until someone asks for it
    stage.click("Fullscreen");
    assert!(stage.has("Exit fullscreen") && !stage.has("Fullscreen"));
    stage.click("Exit fullscreen");
    assert_eq!(stage.find("Fullscreen").bottom(), foot);
}

fn film() -> VideoPlayer {
    let picture = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(16, 9))]));
    VideoPlayer::new("video", VideoPicture::new("frame", picture))
        .title("Harbor quay")
        .started(true)
        .position(10.0, 60.0)
}

fn a_video_stays_in_place() {
    let (mut stage, view) =
        stage((false, 0), |&(open, _): &(bool, usize), _, cx| {
            let player = film().fill().fullscreen(open).in_place().on_change(cx.listener(
                |view, change: &VideoChange, _, cx| {
                    match change {
                        VideoChange::Fullscreen(open) => view.state.0 = *open,
                        VideoChange::Playing(_) => view.state.1 += 1,
                        _ => {}
                    }
                    cx.notify();
                },
            ));
            col()
                .w(px(480.0))
                .child(div().h(px(300.0)).child(player))
                .child(Button::new("beside", "Beside").on_click(cx.listener(|view, _, _, cx| {
                    view.state.1 += 100;
                    cx.notify();
                })))
        });
    let state = |stage: &mut Stage| {
        stage.settle();
        stage.update(|_, cx| view.read(cx).state)
    };
    stage.press_at(point(px(240.0), px(100.0)), 1);
    assert_eq!(state(&mut stage), (false, 1));
    let foot = stage.find("Fullscreen");
    let mut played = 1;
    for (key, open) in [("f", true), ("escape", false), ("f", true), ("f", false), ("f", true)] {
        stage.keys(key);
        assert_eq!(state(&mut stage), (open, played), "{key}");
        let name = if open { "Exit fullscreen" } else { "Fullscreen" };
        assert_eq!(stage.find(name), foot, "the player does not move after {key}");
        stage.keys("space");
        played += 1;
        assert_eq!(state(&mut stage), (open, played), "space after {key}");
    }
    // nothing is over the rest of the app
    stage.click("Beside");
    assert_eq!(state(&mut stage), (true, played + 100));
    stage.click("Exit fullscreen");
    assert_eq!(state(&mut stage), (false, played + 100));
}

fn a_sound_track_is_chosen() {
    let (mut stage, view) = stage((640.0, "en".to_string()), |state: &(f32, String), _, cx| {
        let tracks = [
            VideoSoundTrack::new("en", "English").detail(SharedString::from("5.1")),
            VideoSoundTrack::new("nb", "Norwegian"),
        ];
        let player =
            film()
                .sound_tracks(tracks, state.1.clone())
                .on_change(cx.listener(|view, change: &VideoChange, _, cx| {
                    if let VideoChange::SoundTrack(track) = change {
                        view.state.1 = track.to_string();
                        cx.notify();
                    }
                }));
        div().w(px(state.0)).child(player)
    });
    stage.click("Sound track: English");
    stage.click("Norwegian");
    stage.settle();
    assert!(stage.has("Sound track: Norwegian"), "{:?}", stage.names());
    // in a narrow player it is under More
    stand(&mut stage, &view, |state| state.0 = 360.0);
    assert!(!stage.has("Sound track: Norwegian"));
    stage.click("More");
    stage.click("English");
    stage.settle();
    assert_eq!(stage.update(|_, cx| view.read(cx).state.1.clone()), "en");
}

fn a_video_steps() {
    let (mut stage, view) = stage((640.0, 1, false), |&(width, at, live): &(f32, usize, bool), _, cx| {
        let to = |at: usize| {
            let goes = cx.listener(move |view, _: &(), _, cx| {
                view.state.1 = at;
                cx.notify();
            });
            move |window: &mut gpui::Window, cx: &mut gpui::App| goes(&(), window, cx)
        };
        let player = film()
            .when(at > 0, |player| player.on_previous(to(at - 1)))
            .when(at < 2, |player| player.on_next(to(at + 1)));
        div()
            .w(px(width))
            .child(player.when(live, |player: VideoPlayer| player.live()))
    });
    let at = |stage: &mut Stage, view: &Entity<Held<(f32, usize, bool)>>| stage.update(|_, cx| view.read(cx).state.1);
    stage.click("Next");
    assert_eq!(at(&mut stage, &view), 2);
    // there is no video after the last one
    stage.click("Next");
    assert_eq!(at(&mut stage, &view), 2);
    stage.click("Previous");
    stage.click("Previous");
    assert_eq!(at(&mut stage, &view), 0);
    for width in [240.0, 280.0, 300.0, 360.0, 460.0] {
        stand(&mut stage, &view, |state| state.0 = width);
        assert_eq!(stage.has("Back 10 seconds"), width >= 288.0, "{width}");
        let (previous, next) = (stage.find("Previous"), stage.find("Next"));
        assert!(
            previous.left() >= px(0.0) && next.right() <= px(width),
            "{width}: {next:?}"
        );
        assert!(stage.find("Play").left() >= previous.right(), "{width}");
    }
    stand(&mut stage, &view, |state| state.2 = true);
    assert!(stage.has("Previous") && stage.has("Next"));
    assert!(!stage.has("Forward 10 seconds"));
}

/// The seconds, whether the app has items around this one, and what was asked.
type Chapters = (f64, bool, Vec<MediaChange>);

fn steps_leave_the_chapters() {
    let (mut stage, view) = stage((40.0, true, Vec::new()), |state: &Chapters, _, cx| {
        let hear = cx.listener(|view, change: &MediaChange, _, _| view.state.2.push(*change));
        let bar = MediaBar::new("player", "Two harbors")
            .position(state.0, 90.0)
            .chapters([0.0, 30.0, 60.0])
            .steps(state.1, state.1)
            .on_change(hear);
        div().size_full().child(bar)
    });
    let mut press = |at: f64, items: bool, name: &str| {
        stand(&mut stage, &view, |state| *state = (at, items, Vec::new()));
        assert!(stage.has(name), "{at}: {:?}", stage.names());
        stage.click(name);
        stage.update(|_, cx| view.read(cx).state.2.first().copied())
    };
    // between chapters, the items around this one play no part
    assert_eq!(press(40.0, true, "Next chapter"), Some(MediaChange::Seek(60.0)));
    assert_eq!(press(40.0, true, "Previous chapter"), Some(MediaChange::Seek(30.0)));
    assert_eq!(press(10.0, true, "Previous chapter"), Some(MediaChange::Seek(0.0)));
    // at the ends, the buttons go to them
    assert_eq!(press(70.0, true, "Next"), Some(MediaChange::Next));
    assert_eq!(press(1.0, true, "Previous"), Some(MediaChange::Previous));
    // without them, the chapters are all there is
    assert_eq!(press(70.0, false, "Next chapter"), None);
    assert_eq!(press(1.0, false, "Previous chapter"), Some(MediaChange::Seek(0.0)));
}

fn a_videos_controls_fit() {
    let (mut stage, view) = stage(320.0, |width: &f32, _, _| {
        let sizes = [VideoQuality::new("auto", "Auto"), VideoQuality::new("720", "720p")];
        let tracks = [
            VideoSoundTrack::new("en", "English"),
            VideoSoundTrack::new("nb", "Norwegian"),
        ];
        let theater = IconButton::new("theater", icons::RECTANGLE_HORIZONTAL, "Theater mode").on_picture();
        let captions = [CaptionTrack::new("English").language("en")];
        let player = film()
            .rate(1.25)
            .qualities(sizes, "auto")
            .sound_tracks(tracks, "en")
            .captions(captions, CaptionChoice::default(), CaptionStyle::default())
            .actions(theater);
        div().w(px(*width)).child(player)
    });
    for width in (320..=600).step_by(20) {
        let width = width as f32;
        stand(&mut stage, &view, |state| *state = width);
        let (back, last) = (stage.find("Back 10 seconds"), stage.find("Fullscreen"));
        assert!(back.left() >= px(0.0), "{width}: {back:?}");
        assert!(last.right() <= px(width), "{width}: {last:?}");
        let mute = stage.find("Mute");
        let forward = stage.find("Forward 10 seconds");
        let below = mute.top() >= forward.bottom() - px(8.0);
        assert!(
            below || mute.left() >= forward.right(),
            "{width}: no button lies over another"
        );
    }
}

fn a_video_keeps_its_keys() {
    for fills in [false, true] {
        let (mut stage, view) = stage((false, 0), move |&(open, _): &(bool, usize), _, cx| {
            let picture = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(16, 9))]));
            let player = VideoPlayer::new("video", VideoPicture::new("frame", picture))
                .started(true)
                .fullscreen(open)
                .on_change(cx.listener(|view, change: &VideoChange, _, cx| {
                    match change {
                        VideoChange::Fullscreen(open) => view.state.0 = *open,
                        VideoChange::Playing(_) => view.state.1 += 1,
                        _ => {}
                    }
                    cx.notify();
                }));
            let player = if fills { player.fill() } else { player };
            div().w(px(480.0)).h(px(460.0)).child(player)
        });
        let state = |stage: &mut Stage| {
            stage.settle();
            stage.update(|_, cx| view.read(cx).state)
        };
        // a press on the picture gives the player the keyboard; it also plays
        stage.press_at(point(px(240.0), px(100.0)), 1);
        assert_eq!(state(&mut stage), (false, 1));
        let mut played = 1;
        for turn in 0..3 {
            for (key, open) in [("f", true), ("f", false), ("f", true), ("escape", false)] {
                stage.keys(key);
                assert_eq!(state(&mut stage), (open, played), "{key}, turn {turn}, fills {fills}");
                stage.keys("space");
                played += 1;
                assert_eq!(
                    state(&mut stage),
                    (open, played),
                    "space after {key}, turn {turn}, fills {fills}"
                );
            }
        }
        // by the button, and by the app itself
        for name in ["Fullscreen", "Exit fullscreen"] {
            stage.click(name);
            state(&mut stage);
            stage.keys("k");
            played += 1;
            assert_eq!(state(&mut stage).1, played, "k after {name}, fills {fills}");
        }
        for open in [true, false] {
            stand(&mut stage, &view, |state| state.0 = open);
            stage.keys("k");
            played += 1;
            assert_eq!(state(&mut stage), (open, played), "the app set {open}, fills {fills}");
        }
    }
}

fn a_video_is_played() {
    let (mut stage, view) = played();
    let asked = |stage: &mut Stage| {
        stage.settle();
        stage.update(|_, cx| view.update(cx, |view, _| std::mem::take(&mut view.state.asked)))
    };
    let middle = point(px(320.0), px(120.0));
    stage.press_at(middle, 1);
    assert_eq!(asked(&mut stage), [VideoChange::Playing(true)]);
    // a press between the buttons is not one on the picture
    stage.press_at(point(px(200.0), px(338.0)), 1);
    assert_eq!(asked(&mut stage), []);
    stage.press_at(middle, 1);
    asked(&mut stage);
    for (key, change) in [
        ("right", VideoChange::Seek(5.0)),
        ("left", VideoChange::Seek(0.0)),
        ("space", VideoChange::Playing(true)),
        ("m", VideoChange::Muted(true)),
        ("f", VideoChange::Fullscreen(true)),
        ("escape", VideoChange::Fullscreen(false)),
    ] {
        stage.keys(key);
        assert_eq!(asked(&mut stage), [change], "after {key}");
    }
    stage.press_at(middle, 2);
    assert!(asked(&mut stage).contains(&VideoChange::Fullscreen(true)));
}

/// The arrows make a muted video sound again, as the slider does.
fn a_louder_video_is_not_muted() {
    let asked = |volume: f32, key: &'static str| {
        let (mut stage, view) = stage(Played::default(), move |_, _, cx| {
            let picture = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(16, 9))]));
            let player = VideoPlayer::new("video", VideoPicture::new("frame", picture))
                .started(true)
                .volume(volume)
                .muted(true)
                .on_change(cx.listener(|view: &mut Held<Played>, change: &VideoChange, _, _| {
                    view.state.asked.push(change.clone())
                }));
            div().w(px(640.0)).child(player)
        });
        stage.press_at(point(px(320.0), px(120.0)), 1);
        stage.settle();
        stage.update(|_, cx| view.update(cx, |view, _| view.state.asked.clear()));
        stage.keys(key);
        stage.update(|_, cx| view.read(cx).state.asked.clone())
    };
    assert_eq!(asked(0.5, "up"), [VideoChange::Volume(0.6), VideoChange::Muted(false)]);
    assert_eq!(
        asked(0.0, "down"),
        [VideoChange::Volume(0.0)],
        "there is nothing to hear"
    );
}

/// A tile of a wall says what it shows itself.
fn a_player_in_a_tile_has_no_controls() {
    let (mut stage, _) = stage(Played::default(), |_, _, _| {
        let feed = |id: &'static str| {
            let picture = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(16, 9))]));
            VideoPlayer::new(id, VideoPicture::new("frame", picture))
                .title("Harbor quay")
                .live()
                .started(true)
                .playing(true)
        };
        let tile = Feed::new("quay", "Harbor quay", CameraState::Live).picture(feed("tile"));
        div()
            .w(px(640.0))
            .child(div().h(px(400.0)).child(CameraWall::new("wall", [tile])))
            .child(feed("alone"))
            .child(feed("without").controls(false))
    });
    let full: Vec<_> = stage
        .names()
        .into_iter()
        .filter(|(name, _)| name == "Fullscreen")
        .collect();
    assert_eq!(full.len(), 1);
    assert!(full[0].1.top() > px(400.0));
}

fn a_videos_controls_rest() {
    let (mut stage, _) = played();
    stage.press_at(point(px(320.0), px(120.0)), 1);
    stage.advance(Duration::from_secs(3));
    let resting = stage.image();
    stage.move_to(point(px(300.0), px(100.0)));
    stage.advance(Duration::from_secs(1));
    assert!(stage.image() != resting, "a move brings them back");
    stage.advance(Duration::from_secs(3));
    assert!(stage.image() == resting, "they rest again");
}

fn a_row_of_videos_fits() {
    // four in two columns, the first of them under this title
    let second_row = |first: &'static str, lines: usize| {
        let (mut stage, _) = stage((), move |_, _, _| {
            let cards = [first, "Two", "Three", "Four"].map(|title| {
                MediaCard::new(title, title)
                    .wide()
                    .title_lines(lines)
                    .on_open(|_, _, _| {})
            });
            div().w(px(520.0)).child(MediaGrid::new("videos", cards).wide())
        });
        stage.find("Three").top()
    };
    // a picture of 250 by 140.625, its words and the space under them
    let short = second_row("One", 2);
    assert!((short - px(140.625 + 10.0 + 40.0 + 24.0)).abs() < px(1.0));
    let title = "Harbor gate, the week the storm took the outer pier";
    assert!((second_row(title, 2) - short - px(20.0)).abs() < px(1.0));
    // held to one line, it is cut short instead
    assert!((second_row(title, 1) - short).abs() < px(1.0));
}

fn a_cards_menu_stays() {
    let (mut stage, told) = stage(Vec::new(), |_: &Vec<&'static str>, _, cx| {
        let tell = |what: &'static str| {
            cx.listener(move |view: &mut Held<Vec<&'static str>>, _, _, cx| {
                view.state.push(what);
                cx.notify();
            })
        };
        let share = MenuItem::action("Share", tell("share"));
        let card = MediaCard::new("gate", "Harbor gate").on_open(tell("open"));
        div().w(px(300.0)).child(card.menu([share.into()]))
    });
    stage.click("More actions: Harbor gate");
    stage.click("Share");
    stage.press_at(point(px(40.0), px(40.0)), 1);
    assert_eq!(stage.update(|_, cx| told.read(cx).state.clone()), ["share", "open"]);
}

fn a_long_list_draws_what_is_in_view() {
    let order: Vec<usize> = (0..400).collect();
    let (mut stage, view) = stage(order, |order, _, cx| {
        let moved = cx.listener(|view: &mut Held<Vec<usize>>, moved: &Moved, _, cx| {
            let track = view.state.remove(moved.from);
            view.state.insert(moved.to, track);
            cx.notify();
        });
        let track = |nth: &usize| Track::new(format!("t{nth}"), format!("Track {nth}"), 60.0);
        let tracks: Vec<Track> = order.iter().map(track).collect();
        let list = TrackList::new("queue", tracks).on_play(|_, _, _| {}).on_move(moved);
        div()
            .id("page")
            .w(px(400.0))
            .h(px(300.0))
            .overflow_y_scroll()
            .child(list)
    });
    let order = |stage: &mut Stage| -> Vec<usize> { stage.update(|_, cx| view.read(cx).state.clone()) };
    assert!(stage.has("Move Track 0") && !stage.has("Move Track 200"));
    // past two rows, by the pointer
    let (from, to) = (stage.find("Move Track 0").center(), stage.find("Move Track 2").center());
    stage.drag(from, to + point(px(0.0), px(4.0)));
    assert_eq!(order(&mut stage)[..4], [1, 2, 0, 3]);
    // and out of view by the keys, which keep the focus
    stage.click("Move Track 1");
    for _ in 0..30 {
        stage.keys("down");
    }
    assert_eq!(order(&mut stage)[30], 1);
    assert!(stage.has("Move Track 1") && !stage.has("Move Track 20"));
}

/// The picture of a sound at rest stays empty while the one beside it plays.
fn sound_pictures_keep_their_trails() {
    let (mut stage, view) = stage(0.0_f32, |level, _, _| {
        let half = |id: &'static str, level: f32| {
            let picture = SoundVisualizer::new().id(id).levels(vec![level; 8]).bands(8);
            div().h(px(200.0)).w_full().child(picture.effect(SoundEffect::Trails))
        };
        col().size_full().child(half("plays", *level)).child(half("rests", 0.0))
    });
    stage.update(|_, cx| {
        let look = Appearance {
            motion: Motion::On,
            ..Appearance::default()
        };
        set_appearance(look, cx);
    });
    stage.settle();
    let parts = |stage: &mut Stage| {
        let image = stage.image();
        let (width, height) = image.dimensions();
        let scale = height / 500;
        let part = |from: u32, to: u32| -> Vec<_> {
            (from * scale..(to * scale).min(height))
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .map(|(x, y)| *image.get_pixel(x, y))
                .collect()
        };
        (part(0, 195), part(205, 395))
    };
    let before = parts(&mut stage);
    for level in [1.0, 0.9, 0.8] {
        stage.update(|_, cx| {
            view.update(cx, |held, cx| {
                held.state = level;
                cx.notify();
            });
        });
        stage.advance(Duration::from_millis(40));
    }
    let after = parts(&mut stage);
    assert!(before.0 != after.0, "the one that plays draws");
    assert!(before.1 == after.1, "the one at rest does not");
}

struct Recording {
    playing: bool,
    at: f64,
    length: f64,
    wave: bool,
    told: Vec<AudioChange>,
}

/// A recording as an app holds it, 300 wide, in its card when it has a waveform.
fn recording(length: f64, wave: bool) -> (Stage, Entity<Held<Recording>>) {
    let state = Recording {
        playing: false,
        at: 10.0,
        length,
        wave,
        told: Vec::new(),
    };
    stage(state, |recording, _, cx| {
        let hear = cx.listener(|view, change: &AudioChange, _, cx| {
            match *change {
                AudioChange::Playing(playing) => view.state.playing = playing,
                AudioChange::Seek(to) => view.state.at = to,
            }
            view.state.told.push(*change);
            cx.notify();
        });
        let player = AudioPlayer::new("note", "standup-note.m4a")
            .playing(recording.playing)
            .position(recording.at, recording.length)
            .on_change(hear);
        let player = match recording.wave {
            true => player.waveform([0.2, 0.9, 0.4]).card(),
            false => player,
        };
        div().w(px(300.0)).child(player)
    })
}

fn told(stage: &mut Stage, view: &Entity<Held<Recording>>) -> Vec<AudioChange> {
    stage.update(|_, cx| view.update(cx, |view, _| std::mem::take(&mut view.state.told)))
}

fn a_recording_is_played() {
    for wave in [false, true] {
        let (mut stage, view) = recording(100.0, wave);
        assert!(stage.has("standup-note.m4a"));
        stage.click("Play");
        assert!(stage.has("Pause") && !stage.has("Play"));
        stage.click("Pause");
        assert!(stage.has("Play"));
        let pressed = [AudioChange::Playing(true), AudioChange::Playing(false)];
        assert_eq!(told(&mut stage, &view), pressed);

        // the focus is on the button that was pressed, and it stays there as its name changes
        stage.keys("space enter");
        assert_eq!(told(&mut stage, &view), pressed);
        stage.keys("tab right pageup left home end");
        let to = [15.0, 45.0, 40.0, 0.0, 100.0].map(AudioChange::Seek);
        assert_eq!(told(&mut stage, &view), to);
        stage.keys("shift-tab space");
        assert_eq!(told(&mut stage, &view), [AudioChange::Playing(true)]);
    }
}

fn a_recording_is_sought_by_a_drag() {
    for wave in [false, true] {
        let (mut stage, view) = recording(100.0, wave);
        let track = stage.find("Seek");
        let from = track.center();
        stage.drag_and_hold(from, from + point(track.size.width / 4.0, px(0.0)));
        assert_eq!(
            told(&mut stage, &view),
            [],
            "the sound moves when the pointer is let go"
        );
        stage.let_go();
        let sought = told(&mut stage, &view);
        let [AudioChange::Seek(to)] = sought[..] else {
            panic!("one seek, not {sought:?}");
        };
        assert!((74.0..78.0).contains(&to), "{to}");
    }
}

fn a_recording_of_no_length_has_no_seek() {
    for wave in [false, true] {
        for length in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let (mut stage, view) = recording(length, wave);
            stage.click("Seek");
            stage.keys("tab tab right");
            assert_eq!(told(&mut stage, &view), []);
            stage.click("Play");
            assert_eq!(told(&mut stage, &view), [AudioChange::Playing(true)]);
            // the length comes with the sound
            stand(&mut stage, &view, |recording| recording.length = 50.0);
            stage.keys("tab end");
            assert_eq!(told(&mut stage, &view), [AudioChange::Seek(50.0)]);
        }
    }
}

fn a_recording_keeps_its_slider() {
    for wave in [false, true] {
        let (mut stage, view) = recording(5025.0, wave);
        let track = stage.find("Seek");
        assert!(track.size.width > px(60.0), "{track:?}");
        stand(&mut stage, &view, |recording| recording.at = 4000.0);
        assert_eq!(stage.find("Seek"), track);
        let inside = stage.find("standup-note.m4a");
        assert!(track.right() + px(68.0) < inside.right() + px(1.0));
    }
}

fn a_recording_fits_a_phone() {
    let view = |_: &mut gpui::Window, cx: &mut gpui::App| -> gpui::AnyView { cx.new(|_| Phone).into() };
    let mut stage = Stage::new((320.0, 200.0), true, Appearance::default(), view);
    let (play, track) = (stage.find("Play"), stage.find("Seek"));
    // the button is 44, and its name is found inside its edge
    assert!(play.size.width >= px(42.0) && play.size.height >= px(42.0), "{play:?}");
    assert!(track.left() > play.right() && track.size.width > px(40.0), "{track:?}");
    assert!(track.right() < px(320.0));
    stage.tap("Play");
    assert!(stage.has("Pause"));
}

struct Phone;

impl gpui::Render for Phone {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let playing = window.use_state(cx, |_, _| false);
        let on = *playing.read(cx);
        AudioPlayer::new("meeting", "harbor-meeting.m4a")
            .position(4000.0, 5025.0)
            .playing(on)
            .card()
            .on_change(move |change, _, cx| {
                if let AudioChange::Playing(on) = *change {
                    playing.update(cx, |playing, cx| {
                        *playing = on;
                        cx.notify();
                    });
                }
            })
    }
}

fn two_recordings_are_apart() {
    let (mut stage, view) = stage(Vec::new(), |_: &Vec<(usize, AudioChange)>, _, cx| {
        let one = |nth: usize, name: &'static str| {
            let hear = cx.listener(move |view, change: &AudioChange, _, _| view.state.push((nth, *change)));
            AudioPlayer::new(("note", nth), name)
                .position(0.0, 100.0)
                .on_change(hear)
        };
        col().child(one(0, "first.m4a")).child(one(1, "second.m4a"))
    });
    stage.keys("tab enter tab end tab enter tab right");
    let told = stage.update(|_, cx| view.read(cx).state.clone());
    let play = AudioChange::Playing(true);
    let expected = [
        (0, play),
        (0, AudioChange::Seek(100.0)),
        (1, play),
        (1, AudioChange::Seek(5.0)),
    ];
    assert_eq!(told, expected);
}
