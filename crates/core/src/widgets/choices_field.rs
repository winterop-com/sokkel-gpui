//! A field for more than one option from a list with a search. Each chosen option is a chip in the field (after
//! sokkel-ui's `AsyncSelect` with `multiple`, which has no spec).

use std::rc::Rc;

use gpui::{App, ElementId, KeyDownEvent, Role, SharedString, Task, Window, div, prelude::*, px};

use super::{field::halo, search_list::Make};
use crate::{
    Align, Chip, Field, Fielded, IssueTone, PaintExt, Place, Popover, SearchList, SearchSource, SelectOption, Side,
    focus, icons, parts::keep_focus, phrase, popup_surface, probe, row, tokens, word,
};

type Change = Rc<dyn Fn(&[SelectOption], &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ChoicesField {
    field: Field,
    source: SearchSource<SelectOption>,
    value: Rc<Vec<SelectOption>>,
    placeholder: Option<SharedString>,
    least: usize,
    read_only: bool,
    change: Option<Change>,
    make: Option<Make<SelectOption>>,
}

impl Fielded for ChoicesField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl ChoicesField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, source: SearchSource<SelectOption>) -> Self {
        Self {
            field: Field::new(id, label),
            source,
            value: Rc::default(),
            placeholder: None,
            least: 0,
            read_only: false,
            change: None,
            make: None,
        }
    }

    /// The chosen options, with all of their data, because the list from the app possibly does not contain them now.
    pub fn value(mut self, options: impl IntoIterator<Item = SelectOption>) -> Self {
        self.value = Rc::new(options.into_iter().collect());
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The minimum number of characters before the field asks the app.
    pub fn least(mut self, characters: usize) -> Self {
        self.least = characters;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Called with the options when the user selects or clears one, or removes its chip.
    pub fn on_change(mut self, change: impl Fn(&[SelectOption], &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Adds a row that creates an option from the typed text, if no option has that name. The new option is then
    /// chosen.
    pub fn on_create(
        mut self,
        make: impl Fn(&SharedString, &mut App) -> Task<gpui::Result<SelectOption>> + 'static,
    ) -> Self {
        self.make = Some(Rc::new(make));
        self
    }
}

impl RenderOnce for ChoicesField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (field, value) = (self.field, self.value);
        let id = field.id.clone();
        let takes = !field.shut() && !self.read_only && self.change.is_some();
        // an option made meanwhile joins those chosen by then
        let now = window.use_keyed_state((id.clone(), "chosen"), cx, |_, _| Rc::<Vec<SelectOption>>::default());
        now.update(cx, |now, _| now.clone_from(&value));
        let turn = {
            let change = self.change;
            Rc::new(move |option: &SelectOption, window: &mut Window, cx: &mut App| {
                let Some(change) = &change else { return };
                let value: Rc<Vec<SelectOption>> = now.read(cx).clone();
                let mut next: Vec<_> = value.iter().filter(|one| one.value != option.value).cloned().collect();
                if next.len() == value.len() {
                    next.push(option.clone());
                }
                change(&next, window, cx);
            })
        };
        let handle = focus((id.clone(), "control"), window, cx).handle;
        let within = focus((id.clone(), "frame"), window, cx).handle;
        keep_focus((id.clone(), "kept"), &within, &handle, window, cx);
        let focused = handle.is_focused(window);
        let (critical, warned) = (
            field.tone() == Some(IssueTone::Critical),
            field.tone() == Some(IssueTone::Warning),
        );
        let look = t.paint(&format!(
            "tags-field.base.{}.frame",
            match (field.shut(), focused, critical) {
                (true, ..) => "disabled",
                (_, true, _) => "focus",
                (_, _, true) => "refused",
                _ => "rest",
            }
        ));
        let chips = value.iter().map(|option| {
            let (turn, own, option) = (turn.clone(), handle.clone(), option.clone());
            let chip = Chip::new((id.clone(), format!("chip-{}", option.value)), option.label.clone());
            chip.when(takes, |chip| {
                chip.remove_label(phrase(
                    cx,
                    "asyncSelect.remove",
                    &[("label", option.label.clone().into())],
                ))
                .on_remove(move |_, window, cx| {
                    cx.stop_propagation();
                    turn(&option, window, cx);
                    window.focus(&own, cx);
                })
            })
        });
        let chips: Vec<_> = chips.collect();
        let placeholder = self.placeholder.unwrap_or_else(|| word(cx, "asyncSelect.placeholder"));
        let words = value.is_empty().then(|| {
            div()
                .truncate()
                .text_color(t.color("muted-foreground"))
                .child(placeholder)
        });
        let name = value.iter().map(|option| option.label.to_string()).collect::<Vec<_>>();
        let frame = field
            .control(false, &t)
            .id((id.clone(), "box"))
            .role(Role::ComboBox)
            .aria_label(field.label.clone())
            .aria_value(name.join(", "))
            .h_auto()
            .min_h(t.target(t.density("control")))
            .flex_wrap()
            .gap(px(4.0))
            .pl(px(if value.is_empty() { 10.0 } else { 6.0 }))
            .pr(field.end_pad(px(8.0)))
            .py(px(4.0))
            .when(!warned || focused, |f| f.paint(look))
            .when_some(look.ring, |f, (color, width)| {
                f.child(halo(color, width, t.radius("control")))
            })
            .children(chips)
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .justify_between()
                    .gap(px(6.0))
                    .child(div().min_w_0().children(words))
                    .when(takes, |end| {
                        let ink = t.paint("select.base.rest.chevron").ink;
                        end.child(icons::CHEVRON_DOWN.size(px(16.0)).ink(ink))
                    }),
            )
            .child(probe(field.label.clone()));
        let control = if takes {
            let (source, least, make) = (self.source, self.least, self.make);
            let ticked: Vec<SharedString> = value.iter().map(|option| option.value.clone()).collect();
            let place = Place::new(Side::Bottom, Align::Start);
            let (own, turn_last) = (handle.clone(), turn.clone());
            let popover = Popover::new((id.clone(), "list"))
                .place(place)
                .trigger(move |list, _, _| {
                    let (keys, on) = (list.clone(), own.clone());
                    let (turn, last) = (turn_last, value.last().cloned());
                    let opens = list.toggles();
                    let frame = frame.track_focus(&own.clone().tab_stop(true)).cursor_pointer();
                    div()
                        .w_full()
                        .min_w_0()
                        .track_focus(&within)
                        .child(frame.on_click(move |event, window, cx| {
                            window.focus(&own, cx);
                            opens(event, window, cx);
                        }))
                        .on_key_down(move |event: &KeyDownEvent, window, cx| {
                            if keys.is_open(cx) || !on.is_focused(window) {
                                return;
                            }
                            match (event.keystroke.key.as_str(), &last) {
                                ("down" | "up", _) => keys.show(window, cx),
                                // the last chosen, as in a field of tags
                                ("backspace", Some(last)) => turn(last, window, cx),
                                _ => return,
                            }
                            cx.stop_propagation();
                        })
                })
                .content(move |_, room, window, cx| {
                    let t = tokens(window, cx);
                    let height = room.height(&place).min(px(384.0));
                    let list = SearchList::new((id, "search"), source, move |option, window, cx| {
                        turn(option, window, cx)
                    });
                    popup_surface(&t)
                        .w(room.trigger.size.width.max(px(288.0)).min(room.window.width - px(32.0)))
                        .child(
                            list.ticked(ticked)
                                .least(least)
                                .max_height(height)
                                .when_some(make, |list, make| list.on_create(move |text, cx| make(text, cx))),
                        )
                });
            popover.into_any_element()
        } else {
            frame.into_any_element()
        };
        let control = div().relative().w_full().min_w_0().child(control);
        field.frame(control, Some(handle), window, cx)
    }
}
