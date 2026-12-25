//! The files brought to the chat, read as the web's reads them: a text file's text, a small
//! picture as a picture, any other by its name and size.

use std::path::Path;
use std::sync::Arc;

use gpui::{AppContext as _, Context, Image, ImageSource, SharedString, Window};
use sokkel_gpui::files::BroughtFile;
use sokkel_gpui::{AttachmentFile, ComposerAttachment, FileKind, numbers::locale_number};

use crate::app::Models;
use crate::data::format::bytes;
use crate::data::model::{Attachment, AttachmentKind};

/// What the composer takes.
pub const TAKES: [&str; 11] = [
    ".txt", ".md", ".csv", ".json", ".yaml", ".yml", ".log", ".py", ".ts", ".sql", "image/*",
];

/// The endings read as text.
const TEXTS: [&str; 13] = [
    "csv", "json", "yaml", "yml", "md", "log", "txt", "py", "ts", "tsx", "js", "sql", "toml",
];

/// The largest picture kept as one, in bytes.
const PICTURE: u64 = 400_000;

/// How much of a text the model reads, in characters.
const TEXT: usize = 200_000;

/// A file in the composer: on its way until it is read.
#[derive(Clone)]
pub struct File {
    pub id: SharedString,
    pub name: SharedString,
    pub size: u64,
    pub read: Option<Read>,
}

/// A file as it was read, and its picture where it was pasted and no file holds it.
#[derive(Clone)]
pub struct Read {
    pub attachment: Attachment,
    pub pasted: Option<Arc<Image>>,
}

fn ending(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Reads a file as the chat keeps it. `id` names it in its message.
fn read(id: &str, file: &BroughtFile) -> Read {
    let kind = ending(&file.name);
    let picture = FileKind::of(&file.name) == FileKind::Image || file.pasted.is_some();
    let known = TEXTS.iter().any(|text| kind.eq_ignore_ascii_case(text));
    let text = match file.path.as_deref() {
        Some(path) if known && !picture => read_text(path),
        _ => None,
    };
    let shout = kind.to_uppercase();
    let detail = match &text {
        Some(text) => {
            let lines = text.split('\n').filter(|line| !line.trim().is_empty()).count();
            format!("{shout}, {} lines", locale_number(lines as f64))
        }
        None => format!("{shout}, {}", bytes(file.size as f64)),
    };
    let small = picture && file.size < PICTURE;
    let place = file.path.as_deref().filter(|_| small);
    Read {
        attachment: Attachment {
            id: id.to_owned(),
            name: file.name.to_string(),
            kind: if picture {
                AttachmentKind::Image
            } else {
                AttachmentKind::File
            },
            size: file.size as f64,
            detail,
            text: text.map(|text| text.chars().take(TEXT).collect()),
            url: place.map(|path| path.to_string_lossy().into_owned()),
        },
        pasted: file.pasted.clone().filter(|_| small),
    }
}

fn read_text(path: &Path) -> Option<String> {
    let read = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&read).into_owned())
}

impl Read {
    fn picture(&self) -> Option<ImageSource> {
        picture(&self.attachment, self.pasted.as_ref())
    }
}

/// The picture of an attachment that has one: in its file, or as it was pasted.
pub fn picture(attachment: &Attachment, pasted: Option<&Arc<Image>>) -> Option<ImageSource> {
    let path = attachment.url.as_ref().map(|path| Path::new(path).to_path_buf());
    pasted
        .cloned()
        .map(ImageSource::from)
        .or_else(|| path.map(ImageSource::from))
}

impl File {
    /// As the composer shows it.
    pub fn shown(&self) -> ComposerAttachment {
        let shown = ComposerAttachment::new(self.id.clone(), self.name.clone());
        let Some(read) = &self.read else {
            return shown.detail(bytes(self.size as f64)).uploading(None);
        };
        let shown = shown.detail(read.attachment.detail.clone());
        match read.picture() {
            Some(picture) => shown.image(picture),
            None => shown,
        }
    }
}

/// An attachment as its message shows it.
pub fn sent(attachment: &Attachment, pasted: Option<&Arc<Image>>) -> AttachmentFile {
    let shown = AttachmentFile::new(attachment.id.clone(), attachment.name.clone()).detail(attachment.detail.clone());
    match picture(attachment, pasted) {
        Some(picture) => shown.image(picture),
        None => shown,
    }
}

impl Models {
    /// Puts files in the composer and reads them, each shown at once and ready once it is read.
    pub fn attach(&mut self, brought: &[BroughtFile], _: &mut Window, cx: &mut Context<Self>) {
        for file in brought.iter().cloned() {
            let id: SharedString = self.engine.new_id("up").into();
            self.chat.files.push(File {
                id: id.clone(),
                name: file.name.clone(),
                size: file.size,
                read: None,
            });
            let named = id.clone();
            let reading = cx.background_spawn(async move { read(&named, &file) });
            cx.spawn(async move |app, cx| {
                let read = reading.await;
                let told = app.update(cx, |app, cx| {
                    // it may be gone from the composer by now
                    if let Some(file) = app.chat.files.iter_mut().find(|file| file.id == id) {
                        file.read = Some(read);
                        cx.notify();
                    }
                });
                told.ok();
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_kept_by_what_it_is() {
        let brought = |name: &str, size| BroughtFile {
            name: name.to_owned().into(),
            size,
            path: Some(Path::new("/nowhere").join(name)),
            pasted: None,
        };
        let picture = read("up-1", &brought("harbor.PNG", 12_000)).attachment;
        assert_eq!(picture.kind, AttachmentKind::Image);
        assert_eq!(picture.detail, "PNG, 12 KB");
        assert!(picture.url.is_some());
        let large = read("up-2", &brought("harbor.png", 900_000)).attachment;
        assert_eq!(large.url, None, "a large picture is its name and size");
        let other = read("up-3", &brought("notes.zip", 2_500_000)).attachment;
        assert_eq!(
            (other.kind, other.detail.as_str()),
            (AttachmentKind::File, "ZIP, 2.5 MB")
        );
    }
}
