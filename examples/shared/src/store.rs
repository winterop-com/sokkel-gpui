//! What an app keeps between starts, as the web keeps it in the browser: the look, the rail and
//! what the app names, in `sokkel-gpui-<app>/settings.json` under the person's config folder. Only
//! [`crate::open`] reads and writes it, so the pictures and the tests never do.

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
        let read = |file: &PathBuf| serde_json::from_slice(&std::fs::read(file).ok()?).ok();
        let kept = file.as_ref().and_then(read);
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

fn write<T: Default + Serialize>(file: &Path, kept: &Kept<T>) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(file, serde_json::to_vec_pretty(kept)?)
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
}
