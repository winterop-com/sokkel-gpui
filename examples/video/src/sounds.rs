//! The clips' sound: made off the window's own thread, a few of the latest kept.

use gpui::{Context, Task};
use sokkel_gpui_sound::Sound;
use tidevann_shared::clips::{SOUND_RATE, synthesize};

use crate::app::VideoSite;
use crate::catalog::Video;

/// How many clips stay made: a minute of one is twenty megabytes.
const KEEP: usize = 3;

#[derive(Default)]
pub struct Sounds {
    /// The one asked for last comes last.
    made: Vec<(&'static str, Sound)>,
    making: Vec<(&'static str, Task<()>)>,
}

impl Sounds {
    /// Has a video's sound made unless it is there or on its way.
    pub fn want(&mut self, video: &'static Video, cx: &mut Context<VideoSite>) {
        if let Some(at) = self.made.iter().position(|(id, _)| *id == video.id) {
            let made = self.made.remove(at);
            self.made.push(made);
            return;
        }
        if self.making.iter().any(|(id, _)| *id == video.id) {
            return;
        }
        let made = cx.background_executor().spawn(async move {
            let (left, right) = synthesize(&video.scene());
            Sound::stereo(left, right, SOUND_RATE)
        });
        let task = cx.spawn(async move |app, cx| {
            let sound = made.await;
            app.update(cx, |app, cx| {
                let sounds = &mut app.sounds;
                sounds.making.retain(|(id, _)| *id != video.id);
                sounds.made.push((video.id, sound));
                let over = sounds.made.len().saturating_sub(KEEP);
                sounds.made.drain(..over);
                cx.notify();
            })
            .ok();
        });
        self.making.push((video.id, task));
    }

    /// A video's sound, once it is made.
    pub fn of(&self, video: &Video) -> Option<&Sound> {
        self.made.iter().find(|(id, _)| *id == video.id).map(|(_, sound)| sound)
    }
}
