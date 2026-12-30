//! Saved views (sokkel-ui `SavedViews`): the saved setups of a list, by name. The user picks one to apply its setup.
//! The user can also save the current setup in the chosen view or with a new name.

use std::rc::Rc;

use gpui::{App, ElementId, Entity, KeyDownEvent, SharedString, Window, div, prelude::*, px};

use crate::parts::in_text;
use crate::{
    Align, Button, ConfirmDialog, DialogConfirm, Fielded, InputState, Menu, MenuItem, Place, Popover, Side, TextField,
    icons, phrase, popup_surface, row, tokens, word,
};

/// One setup of a list. `S` is the app's own type for a setup.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedView<S> {
    pub id: SharedString,
    pub name: SharedString,
    pub state: S,
    /// A view of the app itself. The user cannot save into it, rename it or delete it.
    pub locked: bool,
}

impl<S> SavedView<S> {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, state: S) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            state,
            locked: false,
        }
    }

    pub fn locked(mut self) -> Self {
        self.locked = true;
        self
    }
}

type Told<S> = Rc<dyn Fn(&SavedView<S>, &mut Window, &mut App)>;
type Named<T> = Rc<dyn Fn(&T, SharedString, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq)]
enum Asking {
    New,
    Rename,
    Delete,
}

struct State {
    asking: Option<Asking>,
    name: Entity<InputState>,
}

fn ask(state: &Entity<State>, asking: Option<Asking>, name: SharedString, window: &mut Window, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.asking = asking;
        state.name.update(cx, |input, cx| input.set_value(name, window, cx));
        cx.notify();
    });
}

/// The menu of views. The app keeps the views and gets each change of them. While `now` is different from the setup of
/// the chosen view, the menu shows this. It then has actions to reset the setup or to save it.
#[derive(IntoElement)]
pub struct SavedViews<S: Clone + PartialEq + 'static> {
    id: ElementId,
    views: Vec<SavedView<S>>,
    chosen: Option<SharedString>,
    now: S,
    change: Option<Told<S>>,
    save: Option<Told<S>>,
    save_new: Option<Named<S>>,
    rename: Option<Named<SavedView<S>>>,
    delete: Option<Told<S>>,
    default_open: bool,
}

impl<S: Clone + PartialEq + 'static> SavedViews<S> {
    pub fn new(
        id: impl Into<ElementId>,
        views: impl IntoIterator<Item = SavedView<S>>,
        chosen: impl Into<Option<SharedString>>,
        now: S,
    ) -> Self {
        Self {
            id: id.into(),
            views: views.into_iter().collect(),
            chosen: chosen.into(),
            now,
            change: None,
            save: None,
            save_new: None,
            rename: None,
            delete: None,
            default_open: false,
        }
    }

    /// Called with the view that the user picks, or with the chosen one again on Reset. The app must apply the setup of
    /// the view to the list.
    pub fn on_change(mut self, change: impl Fn(&SavedView<S>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Called with the chosen view, which now has the current setup of the list. The app must save it in place of the
    /// old one.
    pub fn on_save(mut self, save: impl Fn(&SavedView<S>, &mut Window, &mut App) + 'static) -> Self {
        self.save = Some(Rc::new(save));
        self
    }

    /// Called with the current setup of the list and the name for the new view.
    pub fn on_save_new(mut self, save: impl Fn(&S, SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.save_new = Some(Rc::new(save));
        self
    }

    pub fn on_rename(mut self, rename: impl Fn(&SavedView<S>, SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.rename = Some(Rc::new(rename));
        self
    }

    pub fn on_delete(mut self, delete: impl Fn(&SavedView<S>, &mut Window, &mut App) + 'static) -> Self {
        self.delete = Some(Rc::new(delete));
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }
}

impl<S: Clone + PartialEq + 'static> RenderOnce for SavedViews<S> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        window.with_id(id, |window| self.draw(window, cx))
    }
}

impl<S: Clone + PartialEq + 'static> SavedViews<S> {
    fn draw(self, window: &mut Window, cx: &mut App) -> gpui::Stateful<gpui::Div> {
        let state = window.use_keyed_state("views", cx, |window, cx| State {
            asking: None,
            name: cx.new(|cx| InputState::new(window, cx)),
        });
        let say = |name: &str| word(cx, &format!("savedViews.{name}"));
        let chosen = self
            .chosen
            .as_ref()
            .and_then(|id| self.views.iter().find(|view| view.id == *id))
            .cloned();
        let own = chosen.clone().filter(|view| !view.locked);
        let changed = chosen.as_ref().is_some_and(|view| view.state != self.now);
        // what a save, a rename and a delete are asked about, and by whom they are heard
        let save = own.clone().zip(self.save.clone()).map(|(view, save)| {
            let view = SavedView {
                state: self.now.clone(),
                ..view
            };
            move |window: &mut Window, cx: &mut App| save(&view, window, cx)
        });
        let new = self.save_new.is_some().then(|| {
            let state = state.clone();
            move |window: &mut Window, cx: &mut App| ask(&state, Some(Asking::New), "".into(), window, cx)
        });

        let mut items = Vec::new();
        if !self.views.is_empty() {
            items.push(MenuItem::label(say("views")));
        }
        for view in &self.views {
            let on = self.chosen.as_ref() == Some(&view.id);
            let (change, picked) = (self.change.clone(), view.clone());
            let row = MenuItem::radio(view.name.clone(), on, move |_, window, cx| {
                if let Some(change) = &change {
                    change(&picked, window, cx);
                }
            });
            items.push(row.closes());
        }
        let mut acts: Vec<MenuItem> = Vec::new();
        if let Some(save) = save.clone() {
            let row = MenuItem::action(say("save"), move |_, window, cx| save(window, cx))
                .icon(icons::SAVE)
                .disabled(!changed);
            acts.push(row.into());
        }
        if let Some(new) = new.clone() {
            acts.push(
                MenuItem::action(say("saveNew"), move |_, window, cx| new(window, cx))
                    .icon(icons::PLUS)
                    .into(),
            );
        }
        if let Some((view, _)) = own.as_ref().zip(self.rename.as_ref()) {
            let (state, name) = (state.clone(), view.name.clone());
            let row = MenuItem::action(say("rename"), move |_, window, cx| {
                ask(&state, Some(Asking::Rename), name.clone(), window, cx)
            });
            acts.push(row.icon(icons::PENCIL).into());
        }
        if own.is_some() && self.delete.is_some() {
            let state = state.clone();
            let row = MenuItem::action(say("delete"), move |_, window, cx| {
                ask(&state, Some(Asking::Delete), "".into(), window, cx)
            });
            acts.push(row.icon(icons::TRASH_2).destructive().into());
        }
        if !items.is_empty() && !acts.is_empty() {
            items.push(MenuItem::Separator);
        }
        items.append(&mut acts);

        let label = chosen.as_ref().map_or_else(|| say("none"), |view| view.name.clone());
        let mark = changed.then(|| say("changed"));
        let muted = tokens(window, cx).color("muted-foreground");
        let menu = Menu::new("menu", items)
            .min_width(px(256.0))
            .max_width(px(256.0))
            .default_open(self.default_open)
            .trigger(move |menu, _, cx| {
                Button::new("views", label)
                    .outline()
                    .icon(icons::BOOKMARK)
                    .icon_ink(muted)
                    .note(mark)
                    .chevron()
                    .menu(menu.is_open(cx))
                    .on_click(menu.toggles())
            });

        let asking = state.read(cx).asking;
        let naming = asking.filter(|asking| *asking != Asking::Delete);
        let (hides, names) = (state.clone(), state.clone());
        let taken: Vec<String> = self
            .views
            .iter()
            .filter(|view| naming == Some(Asking::New) || Some(&view.id) != self.chosen.as_ref())
            .map(|view| view.name.trim().to_lowercase())
            .collect();
        let (now, save_new, rename) = (self.now.clone(), self.save_new.clone(), self.rename.clone());
        let renamed = own.clone();
        let keep = Rc::new(
            move |name: SharedString, window: &mut Window, cx: &mut App| match naming {
                Some(Asking::New) => {
                    if let Some(save) = &save_new {
                        save(&now, name, window, cx);
                    }
                }
                _ => {
                    if let Some((view, rename)) = renamed.as_ref().zip(rename.as_ref()) {
                        rename(view, name, window, cx);
                    }
                }
            },
        );
        let trigger = Popover::new("naming")
            .place(Place::new(Side::Bottom, Align::Start).gap(px(4.0)))
            .open(naming.is_some())
            .on_open_change(move |open, window, cx| {
                if !open {
                    ask(&hides, None, "".into(), window, cx);
                }
            })
            .trigger(move |_, _, _| menu)
            .content(move |_, _, window, cx| {
                let t = tokens(window, cx);
                let input = names.read(cx).name.clone();
                window.use_keyed_state("opened", cx, |window, cx| {
                    let input = input.clone();
                    window.defer(cx, move |window, cx| {
                        input.update(cx, |input, cx| {
                            input.focus(window, cx);
                            input.select_all(window, cx);
                        })
                    });
                });
                let name = SharedString::from(input.read(cx).value().trim().to_owned());
                let known = taken.contains(&name.to_lowercase());
                let wrong = (known && !name.is_empty()).then(|| word(cx, "savedViews.nameTaken"));
                let shut = known || name.is_empty();
                let submit = {
                    let names = names.clone();
                    Rc::new(move |window: &mut Window, cx: &mut App| {
                        if !shut {
                            keep(name.clone(), window, cx);
                            ask(&names, None, "".into(), window, cx);
                        }
                    })
                };
                let (press, cancel) = (submit.clone(), names.clone());
                let done = if naming == Some(Asking::Rename) {
                    "savedViews.renameDone"
                } else {
                    "savedViews.create"
                };
                popup_surface(&t)
                    .w(px(288.0))
                    .p(px(16.0))
                    .gap(px(12.0))
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "enter" && in_text(window) {
                            cx.stop_propagation();
                            submit(window, cx);
                        }
                    })
                    .child(TextField::new(&input, word(cx, "savedViews.name")).error(wrong))
                    .child(
                        row()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                Button::new("cancel", word(cx, "savedViews.cancel"))
                                    .ghost()
                                    .on_click(move |_, window, cx| ask(&cancel, None, "".into(), window, cx)),
                            )
                            .child(
                                Button::new("done", word(cx, done))
                                    .disabled(shut)
                                    .on_click(move |_, window, cx| press(window, cx)),
                            ),
                    )
            });

        let back = chosen.clone().zip(self.change.clone()).filter(|_| changed);
        let reset = back.map(|(view, change)| {
            Button::new("reset", say("reset"))
                .ghost()
                .ink(muted)
                .on_click(move |_, window, cx| change(&view, window, cx))
        });
        let keeps = Button::new("save", say(if save.is_some() { "save" } else { "saveNew" })).secondary();
        let locked = chosen.as_ref().is_some_and(|view| view.locked);
        let keeps = match (save, new.filter(|_| locked)) {
            (Some(save), _) => Some(keeps.on_click(move |_, window, cx| save(window, cx))),
            (None, Some(new)) => Some(keeps.on_click(move |_, window, cx| new(window, cx))),
            (None, None) => None,
        };
        let confirm = own.zip(self.delete).filter(|_| asking == Some(Asking::Delete));
        let confirm = confirm.map(|(view, delete)| {
            let (done, close) = (state.clone(), state.clone());
            let question = phrase(cx, "savedViews.deleteQuestion", &[("name", view.name.clone().into())]);
            let act = DialogConfirm::new(say("delete"), move |_, window, cx| {
                ask(&done, None, "".into(), window, cx);
                delete(&view, window, cx);
            });
            ConfirmDialog::new("delete", question, act.destructive())
                .detail(say("deleteDetail"))
                .cancel_label(say("cancel"))
                .on_close(move |_, window, cx| ask(&close, None, "".into(), window, cx))
        });
        row()
            .id(self.id)
            .min_w_0()
            .flex_wrap()
            .gap(px(8.0))
            .child(div().min_w_0().child(trigger))
            .children(reset)
            .children(keeps.filter(|_| changed))
            .children(confirm)
    }
}
