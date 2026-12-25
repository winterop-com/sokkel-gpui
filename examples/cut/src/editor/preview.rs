//! The edit's picture at the playhead, painted straight from the scenes, the bar to scrub it by,
//! and the transport.

use std::sync::Arc;

use gpui::{Context, ObjectFit, RenderImage, Role, Task, Window, div, img, prelude::*, px};
use sokkel_gpui::{
    ButtonVariant, Chip, ControlSize, Icon, IconButton, MediaSlider, TextExt as _, TextRole, col, icons, row, tokens,
};
use tidevann_shared::clips::canvas::as_picture;

use crate::app::{Cut, Hand};
use crate::model::{Edit, FRAME, timecode};
use crate::playback::Playback;
use crate::render::{Shown, shown};

/// How large the preview is painted, in pixels, and half of it for a light one.
const FULL: (u32, u32) = (960, 540);
const LIGHT: (u32, u32) = (480, 270);

/// What a picture was painted of: the frame and its size.
type Of = (Shown, (u32, u32));

/// The picture shown and the one being painted. One is painted at a time: when it is done the next
/// is that of the playhead then, so play drops pictures on a slow machine and never falls behind.
#[derive(Default)]
pub struct Preview {
    picture: Option<(Of, Arc<RenderImage>)>,
    painting: Option<Task<()>>,
}

impl Preview {
    fn want(&mut self, of: Of, window: &mut Window, cx: &mut Context<Cut>) {
        let same = self.picture.as_ref().is_some_and(|(shown, _)| *shown == of);
        if same || self.painting.is_some() {
            return;
        }
        let painted = cx.background_spawn(async move {
            let picture = as_picture(of.0.paint(of.1));
            (of, picture)
        });
        self.painting = Some(cx.spawn_in(window, async move |app, cx| {
            let painted = painted.await;
            app.update_in(cx, |app, window, cx| {
                let Some(editor) = &mut app.editor else { return };
                editor.preview.painting = None;
                if let Some((_, old)) = editor.preview.picture.replace(painted) {
                    cx.drop_image(old, Some(window));
                }
                cx.notify();
            })
            .ok();
        }));
    }
}

fn transport(
    id: &'static str,
    icon: Icon,
    label: &'static str,
    hand: &Hand,
    act: fn(&mut Cut, &mut Context<Cut>),
) -> IconButton {
    IconButton::new(id, icon, label)
        .size(ControlSize::Sm)
        .on_click(hand.press(move |app, _, cx| act(app, cx)))
}

pub fn draw(
    app: &mut Cut,
    edit: &Edit,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Cut>,
) -> Option<impl IntoElement + use<>> {
    let t = tokens(window, cx);
    let light = app.prefs.light_preview;
    let editor = app.editor.as_mut()?;
    let (playhead, length) = (editor.playback.playhead, edit.length());
    let size = if light { LIGHT } else { FULL };
    editor.preview.want((shown(edit, playhead), size), window, cx);

    let at = playhead.min(length);
    let picture = editor.preview.picture.as_ref().map(|(_, picture)| picture.clone());
    let screen = div()
        .id("screen")
        .role(Role::Image)
        .aria_label(format!("The edit at {}", timecode(at)))
        .absolute()
        .inset(px(8.0))
        .children(picture.map(|picture| {
            // absolute, or its own shape decides its height
            let fit = img(picture).object_fit(ObjectFit::Contain);
            fit.absolute().inset_0().size_full()
        }));

    let seek = hand.hear(|app, to: &f64, _, cx| app.play(cx, |playback, clock| playback.seek(*to, clock)));
    let scrub = hand.hear(|app, to: &Option<f64>, _, cx| {
        if let Some(to) = to {
            app.play(cx, |playback, clock| playback.seek(*to, clock));
        }
    });
    let bar = MediaSlider::new("playhead", "Playhead")
        .value(at)
        .max(length.max(FRAME))
        .steps(FRAME, 1.0)
        .written(move |to| format!("{} of {}", timecode(to), timecode(length)))
        .on_change(seek)
        .on_scrub(scrub);

    let playing = editor.playback.playing();
    let (icon, name) = if playing {
        (icons::PAUSE, "Pause")
    } else {
        (icons::PLAY, "Play")
    };
    let play = IconButton::new("play", icon.filled(), name)
        .variant(ButtonVariant::Default)
        .size(ControlSize::Lg)
        .on_click(hand.press(|app, _, cx| app.play(cx, Playback::toggle)));
    let buttons = row()
        .flex_1()
        .justify_center()
        .gap(px(4.0))
        .child(transport(
            "start",
            icons::CHEVRON_FIRST,
            "To the start",
            hand,
            super::to_start,
        ))
        .child(transport("back", icons::STEP_BACK, "A frame back", hand, |app, cx| {
            super::step(app, -1.0, cx);
        }))
        .child(play)
        .child(transport("on", icons::STEP_FORWARD, "A frame on", hand, |app, cx| {
            super::step(app, 1.0, cx);
        }))
        .child(transport("end", icons::CHEVRON_LAST, "To the end", hand, super::to_end));
    let muted = editor.muted;
    let (icon, name) = if muted {
        (icons::VOLUME_X, "Unmute")
    } else {
        (icons::VOLUME_2, "Mute")
    };
    let mute = IconButton::new("mute", icon, name)
        .size(ControlSize::Sm)
        .ink(t.color("muted-foreground"))
        .on_click(hand.press(move |app, _, _| {
            if let Some(editor) = &mut app.editor {
                editor.muted = !muted;
            }
        }));
    let time = row().flex_none().code_role(&t, TextRole::Sm).child(timecode(at)).child(
        div()
            .text_color(t.color("muted-foreground"))
            .child(format!("\u{a0}/ {}", timecode(length))),
    );
    let controls = row()
        .flex_wrap()
        .gap_x(px(12.0))
        .gap_y(px(4.0))
        .child(time)
        .child(buttons)
        .children(editor.playback.speed().map(|speed| Chip::new("speed", speed)))
        .child(mute);
    Some(
        col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .bg(t.color("terminal"))
                    .child(screen),
            )
            .child(
                col()
                    .flex_none()
                    .gap(px(4.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(t.color("border"))
                    .child(bar)
                    .child(controls),
            ),
    )
}
