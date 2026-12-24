//! What the parts for sound and video do in a window when what a hand holds goes away under it.
//! `cargo test -p sokkel-gpui-media --test window -- camera` runs those whose name holds "camera".

use gpui::{
    Entity, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput,
    Point, SharedString, div, point, prelude::*, px,
};
use sokkel_gpui_media::{
    CameraControl, CameraMove, ClipChange, ClipTimeline, ClipTrackKind, MediaSlider, TimelineClip, TimelineTrack,
};
use sokkel_gpui_testkit::{Held, Stage, Test, run, stage};

const TESTS: &[Test] = &[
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
];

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
