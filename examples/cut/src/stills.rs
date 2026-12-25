//! What the pages show of the bin that does not move: a source's picture at one second, and how
//! loud a sound is along its length. Each is made off the main thread once a page asks for it, and
//! the pictures are kept until there are more than a page shows.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{AppContext as _, Context, RenderImage, Window};
use tidevann_shared::clips::canvas::as_picture;

use crate::app::Cut;
use crate::media::Source;

/// How large a still is painted, in pixels.
pub const SIZE: (u32, u32) = (320, 180);

/// How many pictures are kept, a quarter of a megabyte each.
const KEPT: usize = 48;

/// A source by its id, and a second of it by its bits.
type Key = (&'static str, u64);

#[derive(Default)]
pub struct Stills {
    /// Each with the drawing it was last asked for in.
    kept: HashMap<Key, (u64, Arc<RenderImage>)>,
    painting: HashSet<Key>,
    drawing: u64,
    /// None while they are made.
    levels: HashMap<&'static str, Option<Arc<[f32]>>>,
}

impl Stills {
    /// The page is drawn again: only what it asks for now has to stay.
    pub fn begin(&mut self) {
        self.drawing += 1;
    }

    /// A source's picture at second `t`; none until it is painted.
    pub fn picture(
        &mut self,
        source: &'static Source,
        t: f64,
        window: &mut Window,
        cx: &mut Context<Cut>,
    ) -> Option<Arc<RenderImage>> {
        let key = (source.id, t.to_bits());
        if let Some((asked, picture)) = self.kept.get_mut(&key) {
            *asked = self.drawing;
            return Some(picture.clone());
        }
        if self.painting.insert(key) {
            let painted = cx.background_spawn(async move { as_picture(source.paint(t, SIZE)) });
            cx.spawn_in(window, async move |app, cx| {
                let picture = painted.await;
                app.update_in(cx, |app, window, cx| {
                    app.stills.keep(key, picture, window, cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        None
    }

    fn keep(&mut self, key: Key, picture: Arc<RenderImage>, window: &mut Window, cx: &mut Context<Cut>) {
        self.painting.remove(&key);
        self.kept.insert(key, (self.drawing, picture));
        while self.kept.len() > KEPT {
            let oldest = self.kept.iter().min_by_key(|(_, kept)| kept.0);
            // what the page shows stays, however much it is
            let oldest = oldest.filter(|(_, kept)| kept.0 < self.drawing).map(|(key, _)| *key);
            let Some((_, old)) = oldest.and_then(|key| self.kept.remove(&key)) else {
                return;
            };
            cx.drop_image(old, Some(window));
        }
    }

    /// How loud a sound is in each eighth of a second; none until it is made.
    pub fn levels(&mut self, source: &'static Source, cx: &mut Context<Cut>) -> Option<Arc<[f32]>> {
        if let Some(levels) = self.levels.get(source.id) {
            return levels.clone();
        }
        self.levels.insert(source.id, None);
        let made = cx.background_spawn(async move { source.levels() });
        cx.spawn(async move |app, cx| {
            let levels = made.await.into_iter().map(|level| level as f32).collect();
            app.update(cx, |app, cx| {
                app.stills.levels.insert(source.id, Some(levels));
                cx.notify();
            })
            .ok();
        })
        .detach();
        None
    }
}
