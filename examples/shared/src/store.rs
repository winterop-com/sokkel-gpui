//! What an app keeps between starts, as the web keeps it in the browser: the look, the rail and
//! what the app names, in `sokkel-gpui-<app>/settings.json` under the person's config folder. Only
//! [`crate::open`] reads and writes it, so the pictures and the tests never do.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use gpui::App;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sokkel_gpui::Appearance;

use crate::Demo;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Kept<T: Default> {
    pub look: Appearance,
    pub rail_collapsed: bool,
    #[serde(flatten)]
    pub own: T,
}

pub(crate) struct Store<T: Default> {
    file: Option<PathBuf>,
    /// As it stands in the file; none where there is none, or it does not read.
    kept: Option<Kept<T>>,
}

impl<T: Clone + Default + PartialEq + Serialize + DeserializeOwned> Store<T> {
    pub fn open(app: &str) -> Self {
        Self::at(folder().map(|folder| folder.join(format!("sokkel-gpui-{app}/settings.json"))))
    }

    fn at(file: Option<PathBuf>) -> Self {
        let kept = file.as_deref().and_then(read);
        Self { file, kept }
    }

    pub fn kept(&self) -> Option<Kept<T>> {
        self.kept.clone()
    }

    pub fn keep<V: Demo<Kept = T>>(&mut self, app: &V, cx: &App) {
        self.save(Kept {
            look: sokkel_gpui::appearance(cx).clone(),
            rail_collapsed: app.frame().rail_collapsed,
            own: app.kept(),
        });
    }

    /// Writes what changed. A folder that refuses leaves the app working, its settings good until
    /// it closes.
    fn save(&mut self, stands: Kept<T>) {
        if self.kept.as_ref() == Some(&stands) {
            return;
        }
        if let Some(file) = &self.file
            && let Err(why) = write(file, &stands)
        {
            eprintln!("The settings are not kept in {}: {why}", file.display());
        }
        self.kept = Some(stands);
    }
}

/// What stands in the file. A file that is there and does not read gets the ending `.bad`, so
/// that the next save does not write over it.
fn read<T: Default + DeserializeOwned>(file: &Path) -> Option<Kept<T>> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return None,
        Err(why) => {
            eprintln!("The settings in {} do not read: {why}", file.display());
            return None;
        }
    };
    let why = match serde_json::from_slice(&bytes) {
        Ok(kept) => return Some(kept),
        Err(why) => why,
    };
    let bad = beside(file, "bad");
    match std::fs::rename(file, &bad) {
        Ok(()) => eprintln!(
            "The settings in {} do not read ({why}). The file is now {}.",
            file.display(),
            bad.display()
        ),
        Err(stays) => eprintln!(
            "The settings in {} do not read ({why}). The file stays: {stays}",
            file.display()
        ),
    }
    None
}

/// The file's own name with an ending after it, in the same folder.
fn beside(file: &Path, ending: &str) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(ending);
    file.with_file_name(name)
}

/// Writes a new file beside the old one and then gives it the old one's name. A stop in the
/// middle leaves the old settings whole.
fn write<T: Default + Serialize>(file: &Path, kept: &Kept<T>) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = beside(file, "new");
    let written = (|| {
        let mut to = std::fs::File::create(&new)?;
        to.write_all(&serde_json::to_vec_pretty(kept)?)?;
        to.sync_all()?;
        std::fs::rename(&new, file)
    })();
    if written.is_err() {
        std::fs::remove_file(&new).ok();
    }
    written
}

fn folder() -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).filter(|at| !at.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        Some(from("HOME")?.join("Library/Application Support"))
    } else if cfg!(windows) {
        from("APPDATA")
    } else {
        from("XDG_CONFIG_HOME").or_else(|| Some(from("HOME")?.join(".config")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Own {
        list: String,
        count: usize,
    }

    #[test]
    fn what_is_kept_reads_back_and_what_is_missing_is_as_it_starts() {
        let folder = std::env::temp_dir().join(format!("tidevann-shared-{}", std::process::id()));
        let file = folder.join("app/settings.json");
        let mut store = Store::<Own>::at(Some(file.clone()));
        assert_eq!(store.kept(), None);
        let kept = Kept {
            rail_collapsed: true,
            own: Own {
                list: "inbox".to_owned(),
                count: 2,
            },
            ..Default::default()
        };
        store.save(kept.clone());
        assert_eq!(Store::at(Some(file.clone())).kept(), Some(kept));

        std::fs::write(&file, r#"{"list": "today"}"#).unwrap();
        let old = Store::<Own>::at(Some(file.clone())).kept().unwrap();
        assert_eq!(
            (old.own.list.as_str(), old.own.count, old.rail_collapsed),
            ("today", 0, false)
        );
        std::fs::write(&file, "nothing that reads").unwrap();
        assert_eq!(Store::<Own>::at(Some(file)).kept(), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn own(list: &str) -> Kept<Own> {
        Kept {
            own: Own {
                list: list.to_owned(),
                count: 1,
            },
            ..Default::default()
        }
    }

    #[test]
    fn a_save_does_not_write_over_the_bytes_of_the_old_file() {
        let folder = std::env::temp_dir().join(format!("tidevann-shared-save-{}", std::process::id()));
        let file = folder.join("app/settings.json");
        let mut store = Store::<Own>::at(Some(file.clone()));
        store.save(own("inbox"));
        let before = std::fs::read(&file).unwrap();
        // a second name for the old file shows what becomes of its bytes
        let twin = folder.join("app/twin.json");
        std::fs::hard_link(&file, &twin).unwrap();
        store.save(own("today"));
        assert_eq!(std::fs::read(&twin).unwrap(), before);
        assert_eq!(Store::<Own>::at(Some(file.clone())).kept(), Some(own("today")));
        std::fs::remove_file(&twin).unwrap();
        let left: Vec<_> = std::fs::read_dir(folder.join("app"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["settings.json"]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_that_does_not_read_stays_beside_the_new_one() {
        let folder = std::env::temp_dir().join(format!("tidevann-shared-bad-{}", std::process::id()));
        let file = folder.join("app/settings.json");
        std::fs::create_dir_all(folder.join("app")).unwrap();
        let bad = r#"{"list": "today", "count": "many"}"#;
        std::fs::write(&file, bad).unwrap();
        let mut store = Store::<Own>::at(Some(file.clone()));
        assert_eq!(store.kept(), None);
        store.save(own("inbox"));
        assert_eq!(
            std::fs::read_to_string(folder.join("app/settings.json.bad")).unwrap(),
            bad
        );
        assert_eq!(Store::<Own>::at(Some(file)).kept(), Some(own("inbox")));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
