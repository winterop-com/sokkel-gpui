//! What the console keeps between starts, as the web keeps it in the browser: the person's
//! settings, their look and the door's username, in a file under their config folder. Only
//! [`crate::Console::new`] reads and writes it, so the pictures and the tests never do.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sokkel_gpui::Appearance;

use crate::model::Prefs;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Kept {
    pub prefs: Prefs,
    pub look: Appearance,
    pub rail_collapsed: bool,
    pub user: Option<String>,
    pub brand_width: Option<f32>,
}

fn file() -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).filter(|at| !at.is_empty()).map(PathBuf::from);
    let folder = if cfg!(target_os = "macos") {
        from("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        from("APPDATA")?
    } else {
        from("XDG_CONFIG_HOME").or_else(|| Some(from("HOME")?.join(".config")))?
    };
    Some(folder.join("sokkel-gpui-runs/settings.json"))
}

impl Kept {
    /// What the last start left; none at the first, or where it does not read.
    pub fn load() -> Option<Self> {
        serde_json::from_slice(&std::fs::read(file()?).ok()?).ok()
    }

    /// Keeps it. A folder that refuses leaves the console working, its settings good until it closes.
    pub fn save(&self) {
        let Some(file) = file() else { return };
        let (Some(folder), Ok(text)) = (file.parent(), serde_json::to_vec_pretty(self)) else {
            return;
        };
        let kept = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, text));
        if let Err(why) = kept {
            eprintln!("The settings are not kept in {}: {why}", file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Kept;
    use crate::model::{DEFAULT_PREFS, Person};

    #[test]
    fn what_is_kept_reads_back_and_what_is_missing_is_as_it_starts() {
        let mut kept = Kept {
            brand_width: Some(480.0),
            ..Default::default()
        };
        kept.prefs.user = Some(Person::Grace);
        let text = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<Kept>(&text).unwrap(), kept);
        let old: Kept = serde_json::from_str(r#"{"prefs": {"wrapLog": false}}"#).unwrap();
        assert!(!old.prefs.wrap_log);
        assert_eq!(old.prefs.user, DEFAULT_PREFS.user);
    }
}
