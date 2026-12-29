//! Files that a user gives to a part: chosen, dropped on it or pasted into it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, AppContext as _, ClipboardEntry, ClipboardItem, DragMoveEvent, ExternalPaths, Hsla, Image, ImageSource,
    InteractiveElement, PathPromptOptions, PlatformInput, SharedString, Task, Window,
};

use crate::numbers::{file_size_in, sized};
use crate::{Icon, Tokens, icons};

/// Hears the files that are dropped on an element, also when the last input was a key.
pub(crate) fn dropped_on<E: InteractiveElement>(
    el: E,
    hear: impl Fn(Vec<BroughtFile>, &mut Window, &mut App) + 'static,
) -> E {
    el.can_drop(|dragged, _, _| dragged.is::<ExternalPaths>())
        .on_drag_move(|event: &DragMoveEvent<ExternalPaths>, window, cx| {
            // after a key nothing is under the pointer for gpui, until the mouse moves in the window.
            // A drag from another program is no such move for it, so it gets one
            if window.last_input_was_keyboard() {
                let moved = PlatformInput::MouseMove(event.event.clone());
                window.defer(cx, move |window, cx| {
                    window.dispatch_event(moved, cx);
                });
            }
        })
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            let files = paths.paths().iter().map(|path| BroughtFile::read(path)).collect();
            hear(files, window, cx);
        })
}

/// One file from the user. A pasted picture without a file, such as a screenshot, has its bytes and
/// no path.
#[derive(Clone, Debug, PartialEq)]
pub struct BroughtFile {
    pub name: SharedString,
    /// The size in bytes.
    pub size: u64,
    pub path: Option<PathBuf>,
    pub pasted: Option<Arc<Image>>,
}

impl BroughtFile {
    pub fn read(path: &Path) -> Self {
        let name = path.file_name().unwrap_or(path.as_os_str());
        Self {
            name: name.to_string_lossy().into_owned().into(),
            size: std::fs::metadata(path).map_or(0, |about| about.len()),
            path: Some(path.to_owned()),
            pasted: None,
        }
    }

    pub fn pasted(image: &Image) -> Self {
        Self {
            name: format!("image.{}", image.format().extension()).into(),
            size: image.bytes().len() as u64,
            path: None,
            pasted: Some(Arc::new(image.clone())),
        }
    }

    /// The image of the file, when it is a picture.
    pub fn picture(&self) -> Option<ImageSource> {
        if let Some(image) = &self.pasted {
            return Some(image.clone().into());
        }
        let path = self.path.clone()?;
        type_of(&self.name)?.starts_with("image/").then(|| path.into())
    }

    /// The kind of the file, from the end of its name, and its size: "PNG, 24 KB". The size has a decimal point. For the
    /// decimal mark of a locale, use [`BroughtFile::detail_in`].
    pub fn detail(&self) -> String {
        self.with_kind(format_size(self.size))
    }

    /// [`BroughtFile::detail`] with the decimal mark of `locale`: "PNG, 2,4 MB" in nb-NO.
    pub fn detail_in(&self, locale: &str) -> String {
        self.with_kind(file_size_in(self.size, locale))
    }

    fn with_kind(&self, size: String) -> String {
        match extension(&self.name) {
            Some(kind) => format!("{}, {size}", kind.to_uppercase()),
            None => size,
        }
    }
}

/// The kind of a file, which sets its look. In addition to documents, it has the kinds of the
/// assets of a project, such as those of a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    Folder,
    Image,
    Table,
    Json,
    Text,
    Code,
    Pdf,
    Archive,
    Material,
    Audio,
    Script,
    Scene,
    /// A saved object that the user can place again.
    Prefab,
    Sky,
    Other,
}

impl FileKind {
    /// The kind of a file, from the extension of its name.
    pub fn of(name: &str) -> Self {
        match extension(name).unwrap_or_default().to_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => Self::Image,
            "csv" | "tsv" => Self::Table,
            "json" => Self::Json,
            "txt" | "md" | "log" => Self::Text,
            "rs" | "ts" | "tsx" | "js" | "py" | "sql" | "toml" | "yaml" | "yml" | "sh" => Self::Code,
            "pdf" => Self::Pdf,
            "zip" | "gz" | "tar" | "tgz" | "zst" => Self::Archive,
            _ => Self::Other,
        }
    }

    fn look(self) -> (&'static str, Icon, &'static str) {
        match self {
            Self::Folder => ("folder", icons::FOLDER, "kind-blue-ink"),
            Self::Image => ("image", icons::FILE_IMAGE, "kind-pink-ink"),
            Self::Table => ("table", icons::FILE_SPREADSHEET, "kind-green-ink"),
            Self::Json => ("json", icons::FILE_BRACES, "kind-violet-ink"),
            Self::Text => ("text", icons::FILE_TEXT, "muted-foreground"),
            Self::Code => ("code", icons::FILE_CODE, "kind-teal-ink"),
            Self::Pdf => ("pdf", icons::FILE_TEXT, "critical-ink"),
            Self::Archive => ("archive", icons::FILE_ARCHIVE, "warning-ink"),
            Self::Material => ("material", icons::BLEND, "kind-violet-ink"),
            Self::Audio => ("audio", icons::FILE_MUSIC, "kind-jade-ink"),
            Self::Script => ("script", icons::FILE_TERMINAL, "kind-teal-ink"),
            Self::Scene => ("scene", icons::BOXES, "primary-ink"),
            Self::Prefab => ("prefab", icons::PACKAGE, "warning-ink"),
            Self::Sky => ("sky", icons::CLOUD_SUN, "info-ink"),
            Self::Other => ("other", icons::FILE, "muted-foreground"),
        }
    }

    /// Its name in a word's id, such as `assetGrid.kinds.folder`.
    pub(crate) fn key(self) -> &'static str {
        self.look().0
    }

    pub fn icon(self) -> Icon {
        self.look().1
    }

    /// The color of its icon.
    pub fn ink(self, t: &Tokens) -> Hsla {
        t.color(self.look().2)
    }
}

/// A size in words for a reader: "812 B", "14 KB", "3.1 MB". The next unit starts where the number
/// would round to 1000.
///
/// It always has a decimal point. On the screen of an app, use [`crate::numbers::file_size`], which has the decimal
/// mark of the app's locale.
pub fn format_size(bytes: u64) -> String {
    let (number, unit) = sized(bytes);
    format!("{number} {unit}")
}

fn extension(name: &str) -> Option<&str> {
    let (stem, end) = name.rsplit_once('.')?;
    (!stem.is_empty() && !end.is_empty()).then_some(end)
}

/// A file's type by the end of its name.
fn type_of(name: &str) -> Option<&'static str> {
    Some(match extension(name)?.to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "avif" => "image/avif",
        "heic" => "image/heic",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "md" => "text/markdown",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "json" => "application/json",
        "yaml" | "yml" => "application/yaml",
        "xml" => "application/xml",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        _ => return None,
    })
}

/// Whether `accept` permits a file with this name. An entry is an extension (`.csv`), a type
/// (`application/pdf`) or a family (`image/*`). An empty list permits every file.
pub fn accepts(name: &str, accept: &[SharedString]) -> bool {
    let (name, kind) = (name.to_lowercase(), type_of(name));
    accept.is_empty()
        || accept.iter().any(|taken| {
            let taken = taken.trim().to_lowercase();
            match taken.strip_suffix('*') {
                Some("" | "*/") => true,
                _ if taken.starts_with('.') => name.ends_with(&taken),
                Some(family) => kind.is_some_and(|kind| kind.starts_with(family)),
                None => kind == Some(taken.as_str()),
            }
        })
}

/// Splits `files` into the files that `accept` permits and the others.
pub fn sort_files(files: Vec<BroughtFile>, accept: &[SharedString]) -> (Vec<BroughtFile>, Vec<BroughtFile>) {
    files.into_iter().partition(|file| accepts(&file.name, accept))
}

/// The files in a paste, and the text with them.
pub fn pasted_files(item: &ClipboardItem) -> (Vec<BroughtFile>, Option<String>) {
    let mut files = Vec::new();
    let mut text = String::new();
    for entry in item.entries() {
        match entry {
            ClipboardEntry::ExternalPaths(paths) => {
                files.extend(paths.paths().iter().map(|path| BroughtFile::read(path)));
            }
            ClipboardEntry::Image(image) => files.push(BroughtFile::pasted(image)),
            ClipboardEntry::String(words) => text.push_str(&words.text),
        }
    }
    (files, Some(text).filter(|text| !text.is_empty()))
}

/// Opens the file picker of the system. `then` is called with the files, or with the reason why no
/// picker opened, as on a Linux desktop without a portal. If the user cancels the picker, `then` is
/// not called.
pub fn pick_files(
    many: bool,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(Result<Vec<BroughtFile>, SharedString>, &mut Window, &mut App) + 'static,
) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: many,
        prompt: None,
    });
    window
        .spawn(cx, async move |cx| {
            let brought = match picked.await {
                Ok(Ok(Some(paths))) => Ok(paths.iter().map(|path| BroughtFile::read(path)).collect()),
                Ok(Err(problem)) => Err(problem.to_string().into()),
                _ => return,
            };
            cx.update(|window, cx| then(brought, window, cx)).ok();
        })
        .detach();
}

/// Asks the user for a place, with the home folder and `name` as the suggestion, and writes `bytes`
/// there. The result is the path, or `None` when the user cancels.
pub fn save_file(name: &str, bytes: Vec<u8>, cx: &App) -> Task<gpui::Result<Option<PathBuf>>> {
    let home = std::env::home_dir().unwrap_or_default();
    let asked = cx.prompt_for_new_path(&home, Some(name));
    cx.background_spawn(async move {
        let Some(path) = asked.await?? else {
            return Ok(None);
        };
        std::fs::write(&path, bytes)?;
        Ok(Some(path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_taken_by_its_ending_its_type_or_its_family() {
        let accept = |list: &[&'static str]| list.iter().map(|part| SharedString::from(*part)).collect::<Vec<_>>();
        assert!(accepts("anything", &[]));
        assert!(accepts("Report.CSV", &accept(&[".csv"])));
        assert!(accepts("scan.pdf", &accept(&[".csv", "application/pdf"])));
        assert!(accepts("site.jpeg", &accept(&["image/*"])));
        assert!(!accepts("notes.txt", &accept(&["image/*", ".csv"])));
        assert!(!accepts("Makefile", &accept(&["text/*"])));
        assert!(accepts("Makefile", &accept(&["*/*"])));
    }

    #[test]
    fn sizes_are_said_in_the_largest_whole_unit() {
        assert_eq!(format_size(812), "812 B");
        assert_eq!(format_size(24_310), "24 KB");
        assert_eq!(format_size(3_100_000), "3.1 MB");
        // as sokkel-ui's formatSize rounds them
        assert_eq!(format_size(999_999), "1.0 MB");
        assert_eq!(format_size(9_960_000), "10 MB");
    }

    #[test]
    fn a_pasted_screenshot_is_a_file_with_a_name() {
        let shot = Image::from_bytes(gpui::ImageFormat::Png, vec![0; 2000]);
        let (files, text) = pasted_files(&ClipboardItem::new_image(&shot));
        assert_eq!(files[0].name, "image.png");
        assert_eq!(files[0].detail(), "PNG, 2.0 KB");
        assert_eq!(files[0].detail_in("nb-NO"), "PNG, 2,0 KB");
        assert!(files[0].picture().is_some() && text.is_none());
    }
}
