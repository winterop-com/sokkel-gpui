//! The values that parts keep between runs of the app, each under its own name. gpui does not keep
//! values. Thus the app calls [`set_memory`] with the values that it read at its start, and with a
//! function that writes a change.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, Global, SharedString};

type Save = Rc<dyn Fn(&str, &str, &mut App)>;

#[derive(Default)]
struct Memory {
    kept: HashMap<String, SharedString>,
    save: Option<Save>,
}

impl Global for Memory {}

/// Gives the parts their values from the last run. The function is called with the name and value
/// of each change, and the app writes them to a file. Without this call, the parts keep the values
/// only while the app runs.
pub fn set_memory(
    cx: &mut App,
    kept: impl IntoIterator<Item = (String, String)>,
    save: impl Fn(&str, &str, &mut App) + 'static,
) {
    let memory = Memory {
        kept: kept.into_iter().map(|(name, value)| (name, value.into())).collect(),
        save: Some(Rc::new(save)),
    };
    cx.set_global(memory);
    cx.refresh_windows();
}

/// The value under a name.
pub fn kept(name: &str, cx: &App) -> Option<SharedString> {
    cx.try_global::<Memory>()?.kept.get(name).cloned()
}

/// Keeps a value under a name. Every window that draws the value updates.
pub fn keep(name: &str, value: impl Into<SharedString>, cx: &mut App) {
    let value = value.into();
    let memory = cx.default_global::<Memory>();
    if memory.kept.get(name) == Some(&value) {
        return;
    }
    memory.kept.insert(name.to_owned(), value.clone());
    let save = memory.save.clone();
    if let Some(save) = save {
        save(name, &value, cx);
    }
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn a_change_is_kept_and_handed_to_the_app_once(cx: &mut TestAppContext) {
        let wrote = Rc::new(RefCell::new(Vec::new()));
        let heard = wrote.clone();
        cx.update(|cx| {
            keep("early", "1", cx);
            assert_eq!(kept("early", cx).as_deref(), Some("1"));
            let before = [("dock-layout.editor".to_owned(), "a".to_owned())];
            set_memory(cx, before, move |name, value, _| {
                heard.borrow_mut().push(format!("{name}={value}"))
            });
            assert_eq!(kept("dock-layout.editor", cx).as_deref(), Some("a"));
            keep("dock-layout.editor", "a", cx);
            keep("dock-layout.editor", "b", cx);
            assert_eq!(kept("dock-layout.editor", cx).as_deref(), Some("b"));
        });
        assert_eq!(*wrote.borrow(), ["dock-layout.editor=b"]);
    }
}
