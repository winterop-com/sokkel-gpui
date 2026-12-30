//! Filter bar (sokkel-design `parts/filter-bar`): the filters on a list, each as a chip with its editor. One button
//! adds a filter, and one removes them all.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Entity, FocusHandle, Focusable as _, KeyDownEvent, Role, SharedString, Subscription, Window, div,
    prelude::*, px,
};

use super::filters::said_filter;
use super::{Filter, FilterChip, FilterField, FilterOperator, FilterType};
use crate::parts::{home_focus, in_text};
use crate::{
    Align, Button, DateField, Day, Fielded, IconButton, InputEvent, InputState, Issue, Place, Popover, PopoverHandle,
    Room, SearchList, SearchSource, Segment, Segmented, SelectOption, Side, TextExt, TextField, TextRole, Typed, col,
    focus, icons, phrase, popover_state, popup_surface, row, tokens, word,
};

type Change = Rc<dyn Fn(Vec<Filter>, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct FilterBar<R: 'static> {
    id: gpui::ElementId,
    fields: Rc<Vec<FilterField<R>>>,
    filters: Option<Vec<Filter>>,
    default_filters: Vec<Filter>,
    change: Option<Rc<dyn Fn(&[Filter], &mut Window, &mut App)>>,
    menu_open: bool,
    editing: Option<SharedString>,
    today: Option<Day>,
}

impl<R: 'static> FilterBar<R> {
    /// Use the same fields for [`super::filter_rows`], which finds the rows that match.
    pub fn new(id: impl Into<gpui::ElementId>, fields: Rc<Vec<FilterField<R>>>) -> Self {
        Self {
            id: id.into(),
            fields,
            filters: None,
            default_filters: Vec::new(),
            change: None,
            menu_open: false,
            editing: None,
            today: None,
        }
    }

    /// The filters, one for each field, when the app controls them. A filter that has no value yet is also here while
    /// its editor is open. Use it together with [`FilterBar::on_change`].
    pub fn filters(mut self, filters: impl IntoIterator<Item = Filter>) -> Self {
        self.filters = Some(filters.into_iter().collect());
        self
    }

    /// The filters at the start, when the bar controls them itself.
    pub fn default_filters(mut self, filters: impl IntoIterator<Item = Filter>) -> Self {
        self.default_filters = filters.into_iter().collect();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&[Filter], &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Opens the menu of fields at the start.
    pub fn default_menu_open(mut self, open: bool) -> Self {
        self.menu_open = open;
        self
    }

    /// The field whose filter has an open editor at the start.
    pub fn default_editing(mut self, field: impl Into<SharedString>) -> Self {
        self.editing = Some(field.into());
        self
    }

    /// The day with the mark for today in the calendar of a date. The default is the day of the clock.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }
}

/// What opens a field's editor and what its chip is focused by, set or not.
#[derive(Clone)]
struct Way {
    editor: PopoverHandle,
    face: FocusHandle,
}

impl<R: 'static> RenderOnce for FilterBar<R> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (id, fields, today) = (self.id, self.fields, self.today);
        let own = window.use_keyed_state((id.clone(), "filters"), cx, |_, _| self.default_filters);
        let held = self.filters.is_some();
        let filters = Rc::new(self.filters.unwrap_or_else(|| own.read(cx).clone()));
        let heard = self.change;
        let change: Change = Rc::new(move |next, window, cx| {
            if !held {
                own.update(cx, |own, cx| {
                    *own = next.clone();
                    cx.notify();
                });
            }
            if let Some(heard) = &heard {
                heard(&next, window, cx);
            }
        });
        let ways: Rc<Vec<Way>> = Rc::new(
            fields
                .iter()
                .map(|field| {
                    let part = gpui::ElementId::from((id.clone(), field.id.clone()));
                    Way {
                        editor: popover_state((part.clone(), "editor"), window, cx),
                        face: focus((part, "face"), window, cx).handle,
                    }
                })
                .collect(),
        );
        let place_of = {
            let fields = fields.clone();
            move |id: &SharedString| fields.iter().position(|field| field.id == *id)
        };
        let add_focus = focus((id.clone(), "add"), window, cx).handle;

        let chips: Vec<FilterChip> = filters
            .iter()
            .enumerate()
            .filter_map(|(at, filter)| {
                let place = place_of(&filter.field)?;
                let (field, way) = (&fields[place], &ways[place]);
                let said = filter.complete().then(|| said_filter(filter, field, cx));
                let (operator, value) = said.map_or((None, None), |(operator, value)| (operator, Some(value)));
                let after = filters
                    .get(at + 1)
                    .or(at.checked_sub(1).and_then(|before| filters.get(before)));
                let next = after
                    .and_then(|filter| place_of(&filter.field))
                    .map(|at| ways[at].face.clone());
                let next = next.unwrap_or_else(|| add_focus.clone());
                let remove = {
                    let (filters, change) = (filters.clone(), change.clone());
                    move |window: &mut Window, cx: &mut App| {
                        let mut left = filters.to_vec();
                        left.remove(at);
                        change(left, window, cx);
                    }
                };
                let editor = {
                    let (fields, filter, filters) = (fields.clone(), filter.clone(), filters.clone());
                    let change = change.clone();
                    let update: Update = Rc::new(move |filter, window, cx| {
                        let mut next = filters.to_vec();
                        next[at] = filter;
                        change(next, window, cx);
                    });
                    move |handle: &PopoverHandle, room: &Room, window: &mut Window, cx: &mut App| {
                        editor(&fields[place], &filter, update, today, handle, room, window, cx)
                    }
                };
                let open_editor = way.editor.clone();
                let (dropped, unsaid) = (remove.clone(), !filter.complete());
                let gone = add_focus.clone();
                let name = phrase(cx, "filterBar.remove", &[("field", field.label.clone().into())]);
                Some(
                    FilterChip::new((id.clone(), field.id.clone()), field.label.clone())
                        .icon(field.icon)
                        .operator(operator)
                        .value(value)
                        .held_by(&way.editor)
                        .face(way.face.clone())
                        .default_open(self.editing.as_ref() == Some(&field.id))
                        .editor(editor)
                        .on_open_change(move |open, window, cx| {
                            if !open && unsaid {
                                if window.last_input_was_keyboard() {
                                    window.focus(&gone, cx);
                                }
                                dropped(window, cx);
                            }
                        })
                        .clear_name(name)
                        .on_clear(move |window, cx| {
                            // a press on the chip is none outside its editor
                            open_editor.hide(window, cx);
                            window.focus(&next, cx);
                            remove(window, cx);
                        }),
                )
            })
            .collect();

        let muted = t.paint("filter-bar.base.rest.add").ink;
        let none = filters.is_empty();
        let part: gpui::ElementId = (id.clone(), "fields").into();
        let pick = {
            let (fields, filters, change, ways) = (fields.clone(), filters.clone(), change.clone(), ways.clone());
            move |field: &SelectOption, window: &mut Window, cx: &mut App| {
                let Some(place) = place_of(&field.value) else { return };
                if !filters.iter().any(|filter| filter.field == field.value) {
                    let first = fields[place].offered()[0];
                    let new = Filter::new(field.value.clone(), first, Vec::<SharedString>::new());
                    change(filters.iter().cloned().chain([new]).collect(), window, cx);
                }
                // the editor gives the focus back to the chip, not to the button that added it
                window.focus(&ways[place].face, cx);
                ways[place].editor.show(window, cx);
            }
        };
        let (words, named) = (word(cx, "filterBar.add"), word(cx, "filterBar.addMore"));
        let menu_name = named.clone();
        let place = Place::new(Side::Bottom, Align::Start);
        let add = Popover::new(part.clone())
            .place(place)
            .default_open(self.menu_open)
            .trigger({
                let add_focus = add_focus.clone();
                move |handle, _, cx| {
                    let (open, press) = (handle.is_open(cx), handle.toggles());
                    if none {
                        Button::new((part, "add"), words)
                            .ghost()
                            .ink(muted)
                            .icon(icons::LIST_FILTER)
                            .menu(open)
                            .focus(add_focus)
                            .on_click(press)
                            .into_any_element()
                    } else {
                        IconButton::new((part, "add"), icons::PLUS, named)
                            .ink(muted)
                            .menu(open)
                            .focus(add_focus)
                            .on_click(press)
                            .into_any_element()
                    }
                }
            })
            .content(move |handle, room, window, cx| {
                let t = tokens(window, cx);
                let handle = handle.clone();
                let rows = fields.iter().map(|field| {
                    let option = SelectOption::new(field.id.clone(), field.label.clone());
                    option.icon(field.icon)
                });
                let list = SearchList::new("fields", SearchSource::held(rows), move |field, window, cx| {
                    handle.hide(window, cx);
                    pick(field, window, cx);
                });
                popup_surface(&t)
                    .id("menu")
                    .role(Role::Dialog)
                    .aria_label(menu_name)
                    .w(px(256.0))
                    .max_w(room.window.width - px(32.0))
                    .child(
                        list.words(word(cx, "filterBar.fields"), word(cx, "filterBar.noField"))
                            .max_height(room.height(&place).min(px(384.0))),
                    )
            });
        let clear = (!none).then(|| {
            Button::new((id.clone(), "clear"), word(cx, "filterBar.clear"))
                .ghost()
                .ink(muted)
                .on_click(move |_, window, cx| {
                    window.focus(&add_focus, cx);
                    change(Vec::new(), window, cx);
                })
        });
        let home = home_focus(id.clone(), window, cx);
        row()
            .id(id)
            .track_focus(&home)
            .role(Role::Group)
            .aria_label(word(cx, "filterBar.label"))
            .min_w_0()
            .flex_wrap()
            .gap(px(8.0))
            .children(chips)
            .child(row().flex_none().gap(px(8.0)).child(add).children(clear))
    }
}

type Update = Rc<dyn Fn(Filter, &mut Window, &mut App)>;

/// A filter's editor: its operators over its value, which applies as it is changed.
fn editor<R: 'static>(
    field: &FilterField<R>,
    filter: &Filter,
    update: Update,
    today: Option<Day>,
    handle: &PopoverHandle,
    room: &Room,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let t = tokens(window, cx);
    let offered = field.offered();
    let compare = (offered.len() > 1).then(|| {
        let segments = offered
            .iter()
            .map(|operator| Segment::new(operator.key(), operator.say(cx)));
        let (filter, update) = (filter.clone(), update.clone());
        div()
            .flex_none()
            .p(px(8.0))
            .border_b_1()
            .border_color(t.color("border"))
            .child(
                Segmented::new("compare", word(cx, "filterBar.operator"), segments)
                    .value(SharedString::from(filter.operator.key()))
                    .fill()
                    .on_change(move |key, window, cx| {
                        if let Some(operator) = FilterOperator::from_key(key) {
                            update(filter.with_operator(operator), window, cx);
                        }
                    }),
            )
    });
    let body = if field.kind == FilterType::Set {
        let (rows, options) = (field.options.clone(), field.options.clone());
        let chosen = filter.clone();
        let place = Place::new(Side::Bottom, Align::Start);
        SearchList::new("values", SearchSource::held(rows), move |option, window, cx| {
            let on = |value: &SharedString| chosen.values.contains(value) != (*value == option.value);
            let values = options.iter().map(|option| option.value.clone()).filter(on);
            let next = Filter {
                values: values.collect(),
                ..chosen.clone()
            };
            update(next, window, cx);
        })
        .ticked(filter.values.iter().cloned())
        .words(word(cx, "filterBar.search"), word(cx, "filterBar.empty"))
        .max_height((room.height(&place) - px(48.0)).min(px(320.0)))
        .into_any_element()
    } else {
        let range = filter.operator == FilterOperator::Between;
        let mut value = |at: usize, name: &str| {
            let name = word(cx, name);
            let (written, filter, update) = (filter.value(at).to_owned(), filter.clone(), update.clone());
            let write: Write = Rc::new(move |text, window, cx| {
                let mut values = filter.values.clone();
                values.resize(values.len().max(at + 1), "".into());
                values[at] = text;
                let next = Filter {
                    values,
                    ..filter.clone()
                };
                update(next, window, cx);
            });
            // a field of its own for each operator's kind, so its text follows what was kept
            let key = SharedString::from(format!("{at}-{range}"));
            let control = match field.kind {
                FilterType::Date => DateField::new(key, name)
                    .hide_label()
                    // a required one has no clear button, which a range's narrow ends have no room for
                    .required(range)
                    .value(Day::parse(&written))
                    .when_some(today, |date, today| date.today(today))
                    .when(at == 0, |date| date.autofocus())
                    .on_change(move |day, window, cx| {
                        let text = day.map(|day| day.to_string()).unwrap_or_default();
                        write(text.into(), window, cx);
                    })
                    .into_any_element(),
                kind => {
                    let number = kind == FilterType::Number;
                    let wrong = number && !written.is_empty() && !written.parse().is_ok_and(f64::is_finite);
                    let issue = wrong.then(|| Issue::critical(word(cx, "numberField.unreadable")));
                    let hint = range.then(|| name.clone());
                    let input = typed(key, written, hint, at == 0, write, window, cx);
                    let unit = field
                        .unit
                        .clone()
                        .filter(|_| number)
                        .map(|unit| div().flex_none().text_color(t.color("muted-foreground")).child(unit));
                    TextField::new(&input, name)
                        .hide_label()
                        .issues(issue)
                        .when(number, |text| text.numeric())
                        .when_some(unit, |text, unit| text.trail(unit))
                        .into_any_element()
                }
            };
            div().flex_1().min_w_0().child(control)
        };
        let first = value(0, if range { "filterBar.from" } else { "filterBar.value" });
        let second = range.then(|| value(1, "filterBar.to"));
        let handle = handle.clone();
        row()
            .p(px(8.0))
            .gap(px(8.0))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" && in_text(window) {
                    cx.stop_propagation();
                    handle.hide(window, cx);
                }
            })
            .child(first)
            .when_some(second, |line, second| {
                let dash = div()
                    .flex_none()
                    .text_role(&t, TextRole::Sm)
                    .text_color(t.color("muted-foreground"));
                line.child(dash.child("\u{2013}")).child(second)
            })
            .into_any_element()
    };
    col().min_h_0().children(compare).child(body).into_any_element()
}

type Write = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

/// A value's text while its editor is open.
struct Held {
    input: Entity<InputState>,
    write: Write,
    _heard: Subscription,
}

fn typed(
    id: SharedString,
    text: String,
    hint: Option<SharedString>,
    first: bool,
    write: Write,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let held = {
        let write = write.clone();
        window.use_keyed_state(id, cx, move |window, cx| {
            let input = cx.new(|cx| {
                let input = InputState::new(window, cx).default_value(text);
                match hint {
                    Some(hint) => input.placeholder(hint),
                    None => input,
                }
            });
            if first {
                window.focus(&input.focus_handle(cx), cx);
            }
            let heard = cx.subscribe_in(&input, window, |held: &mut Held, input, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value();
                    held.write.clone()(text, window, cx);
                }
            });
            Held {
                input,
                write,
                _heard: heard,
            }
        })
    };
    held.update(cx, |held, _| {
        held.write = write;
        held.input.clone()
    })
}
