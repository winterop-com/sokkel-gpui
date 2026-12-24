//! A letter's files: the pictures drawn for the demo, and saving and opening the rest.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Context, ImageSource, RenderImage, Window};
use image::{Frame, imageops};
use sokkel_gpui::{FileKind, Toast, ToastKind};
use tidevann_shared::clips::{SceneSpec, paint};

use crate::app::Mail;
use crate::model::{Held, MailFile, Scene};

const PHOTO: (u32, u32) = (1200, 800);

/// Draws a scene as a still photo, once.
fn photo(scene: Scene) -> Arc<RenderImage> {
    thread_local! {
        static DRAWN: RefCell<HashMap<Scene, Arc<RenderImage>>> = RefCell::default();
    }
    if let Some(drawn) = DRAWN.with_borrow(|drawn| drawn.get(&scene).cloned()) {
        return drawn;
    }
    let (wide, high) = PHOTO;
    // drawn taller and its top cut off, where a clip writes its running time
    let tall = (f64::from(high) / 0.9).round() as u32;
    let spec = SceneSpec {
        kind: scene.kind.into(),
        hue: scene.hue.into(),
        accent: scene.accent.into(),
        seed: scene.seed,
        title: String::new(),
        channel: String::new(),
        duration: 1.0,
    };
    let drawn = paint(&spec, 1.5 + f64::from(scene.seed % 7), (wide, tall), false);
    let mut drawn = imageops::crop_imm(&drawn, 0, tall - high, wide, high).to_image();
    // gpui takes blue first
    drawn.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
    let drawn = Arc::new(RenderImage::new(vec![Frame::new(drawn)]));
    DRAWN.with_borrow_mut(|all| all.insert(scene, drawn.clone()));
    drawn
}

/// An image file's picture: its scene drawn, or the file on the disk.
pub fn picture(file: &MailFile) -> Option<ImageSource> {
    match &file.held {
        _ if file.kind() != FileKind::Image => None,
        Held::Scene(scene) => Some(photo(*scene).into()),
        Held::File(path) => Some(path.clone().into()),
        Held::Text(_) => None,
    }
}

impl Mail {
    fn lost(&self, file: &MailFile, window: &mut Window, cx: &mut Context<Self>) {
        Toast::new(format!("{} is not on the disk any more", file.name)).show(window, cx);
    }

    /// Opens a file that is not text in the app the system has for it.
    pub fn open_file(&mut self, file: &MailFile, window: &mut Window, cx: &mut Context<Self>) {
        match &file.held {
            Held::File(path) if path.exists() => cx.open_with_system(path),
            _ => self.lost(file, window, cx),
        }
    }

    /// Asks where to, and saves a file there.
    pub fn save_file(&mut self, file: &MailFile, window: &mut Window, cx: &mut Context<Self>) {
        enum Bytes {
            Text(String),
            Of(PathBuf),
        }
        let bytes = match &file.held {
            Held::Text(text) => Bytes::Text(text.clone()),
            Held::File(path) if path.exists() => Bytes::Of(path.clone()),
            _ => return self.lost(file, window, cx),
        };
        let home = std::env::home_dir().unwrap_or_default();
        let asked = cx.prompt_for_new_path(&home, Some(&file.name));
        cx.spawn_in(window, async move |app, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let saved = match bytes {
                Bytes::Text(text) => std::fs::write(&path, text),
                Bytes::Of(from) => std::fs::copy(from, &path).map(|_| ()),
            };
            app.update_in(cx, |_, window, cx| match saved {
                Ok(()) => {
                    Toast::new("Saved")
                        .description(path.display().to_string())
                        .show(window, cx);
                }
                Err(why) => {
                    Toast::new("Not saved")
                        .kind(ToastKind::Error)
                        .description(why.to_string())
                        .show(window, cx);
                }
            })
            .ok();
        })
        .detach();
    }
}
