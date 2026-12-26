//! How another crate adds features to the core. A plugin contains the features, and an app installs
//! it with [`register_plugins`] after `init`. At this time, the features are languages for the code
//! editor. The editor shows them as [`CodeLanguage::Plugin`] with their name.

use std::rc::Rc;

use gpui::{App, Global};

pub use crate::{CodeTag, CodeToken};

use crate::CodeLanguage;

/// A language that a plugin adds to the code editor.
#[derive(Clone)]
pub struct PluginLanguage {
    /// The name of the language in [`CodeLanguage::Plugin`].
    pub name: &'static str,
    /// The media types for which [`CodeLanguage::for_media_type`] gives this language, in lower
    /// case.
    pub media_types: &'static [&'static str],
    highlight: Rc<dyn Fn(&str) -> Vec<CodeToken>>,
}

impl PluginLanguage {
    /// A new language. `highlight` finds the tokens of a document as byte ranges, in order and
    /// without overlap.
    pub fn new(name: &'static str, highlight: impl Fn(&str) -> Vec<CodeToken> + 'static) -> Self {
        Self {
            name,
            media_types: &[],
            highlight: Rc::new(highlight),
        }
    }

    pub fn media_types(mut self, types: &'static [&'static str]) -> Self {
        self.media_types = types;
        self
    }

    /// The tokens of `text`, in order and without overlap.
    pub fn tokens(&self, text: &str) -> Vec<CodeToken> {
        CodeToken::apart((self.highlight)(text), text)
    }

    /// Whether both are the same installation of a language.
    pub(crate) fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.highlight, &other.highlight)
    }
}

/// The features that a crate adds to the core, under its own name.
#[derive(Clone)]
pub struct SokkelPlugin {
    pub name: &'static str,
    pub languages: Vec<PluginLanguage>,
}

/// The languages installed, each with the plugin it came from.
#[derive(Default)]
struct Installed(Vec<(&'static str, PluginLanguage)>);

impl Global for Installed {}

impl Installed {
    fn install(&mut self, plugin: SokkelPlugin) {
        self.0.retain(|(owner, _)| *owner != plugin.name);
        for language in plugin.languages {
            self.0.retain(|(_, one)| one.name != language.name);
            self.0.push((plugin.name, language));
        }
    }

    fn find(&self, wanted: impl Fn(&PluginLanguage) -> bool) -> Option<&PluginLanguage> {
        self.0.iter().map(|(_, one)| one).find(|one| wanted(one))
    }

    fn written_as(&self, media_type: &str) -> Option<CodeLanguage> {
        let found = self.find(|one| one.media_types.contains(&media_type));
        found.map(|one| CodeLanguage::Plugin(one.name))
    }
}

/// Installs plugins. If a plugin or the name of a language is already installed, the new one
/// replaces it in every open editor. A language that its plugin does not give anymore is removed.
///
/// If the source data of a plugin changes, such as the names on another server, install the plugin
/// again.
pub fn register_plugins(cx: &mut App, plugins: impl IntoIterator<Item = SokkelPlugin>) {
    let installed = cx.default_global::<Installed>();
    for plugin in plugins {
        installed.install(plugin);
    }
    cx.refresh_windows();
}

/// The installed language with that name.
pub fn plugin_language(name: &str, cx: &App) -> Option<PluginLanguage> {
    cx.try_global::<Installed>()?.find(|one| one.name == name).cloned()
}

/// The installed language written as a media type, given in lower case without its parameters.
pub(crate) fn language_written_as(media_type: &str, cx: &App) -> Option<CodeLanguage> {
    cx.try_global::<Installed>()?.written_as(media_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn language(name: &'static str, types: &'static [&'static str]) -> PluginLanguage {
        PluginLanguage::new(name, |_| Vec::new()).media_types(types)
    }

    fn plugin(name: &'static str, languages: Vec<PluginLanguage>) -> SokkelPlugin {
        SokkelPlugin { name, languages }
    }

    #[test]
    fn a_plugin_installed_again_takes_the_place_of_the_one_before() {
        let mut installed = Installed::default();
        installed.install(plugin(
            "tides",
            vec![language("tide", &["text/x-tide"]), language("ebb", &[])],
        ));
        let first = installed.find(|one| one.name == "tide").cloned().unwrap();
        assert_eq!(installed.written_as("text/x-tide"), Some(CodeLanguage::Plugin("tide")));

        installed.install(plugin("tides", vec![language("tide", &[])]));
        assert!(!installed.find(|one| one.name == "tide").unwrap().is(&first));
        assert!(installed.find(|one| one.name == "ebb").is_none());
        assert_eq!(installed.written_as("text/x-tide"), None);
    }

    #[test]
    fn a_language_named_again_goes_to_the_later_plugin() {
        let mut installed = Installed::default();
        installed.install(plugin("tides", vec![language("tide", &[])]));
        installed.install(plugin("harbor", vec![language("tide", &[])]));
        assert_eq!(installed.0.len(), 1);
        assert_eq!(installed.0[0].0, "harbor");
    }
}
