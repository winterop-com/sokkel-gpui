//! Filter chip (sokkel-design `parts/filter-chip`): one filter in a toolbar. Without a value, the chip lets the user
//! add one. With a value, it shows the value and a button that removes it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, Role, SharedString, Stateful, Window, div, prelude::*, px,
};

use super::filters::said_options;
use super::press;
use crate::{
    Align, Focus, Icon, Menu, MenuItem, PaintExt, Place, Popover, PopoverHandle, Room, SearchList, SearchSource,
    SelectOption, Side, TextExt, TextRole, Tooltip, focus, icons, phrase, popup_surface, ring, row, text_width, tokens,
    word,
};

/// More options than this have a search over them.
const SEARCH_PAST: usize = 8;

/// The order of the chosen values, on the chip and in the calls to the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChosenOrder {
    /// The order of the options.
    #[default]
    Options,
    /// The order in which the user chose them.
    Picked,
}

/// The chosen values with `value` turned on or off.
fn turned(
    options: &[SelectOption],
    chosen: &[SharedString],
    value: &SharedString,
    order: ChosenOrder,
) -> Vec<SharedString> {
    let mut next = chosen.to_vec();
    match next.iter().position(|each| each == value) {
        Some(at) => {
            next.remove(at);
        }
        None => next.push(value.clone()),
    }
    if order == ChosenOrder::Options {
        next.sort_by_key(|value| options.iter().position(|option| option.value == *value));
    }
    next
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type Choose = Rc<dyn Fn(Vec<SharedString>, &mut Window, &mut App)>;
type Editor = Box<dyn FnOnce(&PopoverHandle, &Room, &mut Window, &mut App) -> AnyElement>;
type Heard = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct FilterChip {
    id: ElementId,
    facet: SharedString,
    icon: Option<Icon>,
    operator: Option<SharedString>,
    value: Option<SharedString>,
    options: Option<Rc<Vec<SelectOption>>>,
    multiple: bool,
    search: Option<bool>,
    selected: Option<Vec<SharedString>>,
    default_selected: Vec<SharedString>,
    order: ChosenOrder,
    select: Option<Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>>,
    editor: Option<Editor>,
    editor_name: Option<SharedString>,
    default_open: bool,
    held: Option<PopoverHandle>,
    face: Option<FocusHandle>,
    open_change: Option<Heard>,
    press: Option<Click>,
    clear: Option<Act>,
    clear_name: Option<SharedString>,
}

impl FilterChip {
    pub fn new(id: impl Into<ElementId>, facet: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            facet: facet.into(),
            icon: None,
            operator: None,
            value: None,
            options: None,
            multiple: false,
            search: None,
            selected: None,
            default_selected: Vec::new(),
            order: ChosenOrder::default(),
            select: None,
            editor: None,
            editor_name: None,
            default_open: false,
            held: None,
            face: None,
            open_change: None,
            press: None,
            clear: None,
            clear_name: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The comparison, between the facet and the value: is, at least.
    pub fn operator(mut self, operator: impl Into<Option<SharedString>>) -> Self {
        self.operator = operator.into();
        self
    }

    /// The value of the filter, in place of the labels of the chosen values. The chip is not set if it has neither.
    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.value = value.into();
        self
    }

    /// The values of the facet. They give the chip a menu of its own.
    pub fn options(mut self, options: impl IntoIterator<Item = impl Into<SelectOption>>) -> Self {
        self.options = Some(Rc::new(options.into_iter().map(Into::into).collect()));
        self
    }

    /// The user can choose more than one value.
    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    /// Whether a search field shows above the values. Without it, the field shows for more than eight values.
    pub fn searchable(mut self, search: bool) -> Self {
        self.search = Some(search);
        self
    }

    /// The chosen values, when the app controls them. Use it together with [`FilterChip::on_select`].
    pub fn selected(mut self, values: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.selected = Some(values.into_iter().map(Into::into).collect());
        self
    }

    /// The values that are chosen at the start, when the chip controls them itself.
    pub fn default_selected(mut self, values: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.default_selected = values.into_iter().map(Into::into).collect();
        self
    }

    pub fn order(mut self, order: ChosenOrder) -> Self {
        self.order = order;
        self
    }

    pub fn on_select(mut self, heard: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(heard));
        self
    }

    /// The app's own editor for the filter, in a popover below the chip.
    pub fn editor<E: IntoElement>(
        mut self,
        editor: impl FnOnce(&PopoverHandle, &Room, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.editor = Some(Box::new(|handle, room, window, cx| {
            editor(handle, room, window, cx).into_any_element()
        }));
        self
    }

    /// The name of the editor, in place of the name of the facet.
    pub fn editor_name(mut self, name: impl Into<SharedString>) -> Self {
        self.editor_name = Some(name.into());
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// Lets a handle from [`crate::popover_state`] open and close the chip from another place.
    pub fn held_by(mut self, handle: &PopoverHandle) -> Self {
        self.held = Some(handle.clone());
        self
    }

    /// The handle its face is focused by, for a part that sends the focus to it.
    pub(super) fn face(mut self, focus: FocusHandle) -> Self {
        self.face = Some(focus);
        self
    }

    /// Called when its menu or its editor opens or closes.
    pub fn on_open_change(mut self, heard: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(heard));
        self
    }

    /// The action of a press on a chip that has no options and no editor.
    pub fn on_click(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    /// Adds a button at the end of a chip with a value. The button removes the value.
    pub fn on_clear(mut self, clear: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.clear = Some(Rc::new(clear));
        self
    }

    /// The name of the remove button, in place of `Clear {facet}`.
    pub fn clear_name(mut self, name: impl Into<SharedString>) -> Self {
        self.clear_name = Some(name.into());
        self
    }
}

/// The chip as drawn, whatever it opens.
struct Look {
    id: ElementId,
    facet: SharedString,
    icon: Option<Icon>,
    operator: Option<SharedString>,
    value: Option<SharedString>,
    face: Focus,
    clear: Option<Act>,
    clear_name: SharedString,
}

impl Look {
    fn draw(
        self,
        open: bool,
        opens: bool,
        act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let t = tokens(window, cx);
        let variant = if self.value.is_some() { "set" } else { "unset" };
        let paint = |state: &str| t.paint(&format!("filter-chip.{variant}.{state}.face"));
        let piece = |piece: &str| t.paint(&format!("filter-chip.base.rest.{piece}"));
        let container = t.paint(&format!("filter-chip.{variant}.rest.container"));
        let outline = t.paint(&format!("filter-chip.{variant}.focus.container")).outline;
        let radius = t.radius("control");
        let inner = radius - px(1.0);
        let words = [Some(&self.facet), self.operator.as_ref(), self.value.as_ref()];
        let name = words.into_iter().flatten().map(|words| words.as_ref());
        let name = name.collect::<Vec<_>>().join(" ");
        let clear = self.clear.filter(|_| self.value.is_some());
        let hover = paint("hover");
        let set = self.value.is_some();
        let value = self.value.map(|value| {
            let cut = text_width(&value, TextRole::Label, &t, window) > px(192.0);
            let shown = div()
                .min_w_0()
                .max_w(px(192.0))
                .truncate()
                .text_role(&t, TextRole::Label)
                .paint(piece("value"))
                .child(value.clone());
            if cut {
                Tooltip::new(value)
                    .on((self.id.clone(), "whole"), false, shown.id("value"), window, cx)
                    .into_any_element()
            } else {
                shown.into_any_element()
            }
        });
        let face = row()
            .h_full()
            .min_w_0()
            .px(px(10.0))
            .gap(px(6.0))
            .rounded_l(inner)
            .when(clear.is_none(), |el| el.rounded_r(inner))
            .paint(paint(if open { "open" } else { "rest" }))
            .hover(|el| el.paint(hover))
            .children(self.icon.map(|icon| icon.size(px(14.0))))
            .child(
                div()
                    .flex_none()
                    .when(set, |el| el.paint(piece("facet")))
                    .child(self.facet),
            )
            .children(
                self.operator
                    .filter(|_| set)
                    .map(|operator| div().flex_none().paint(piece("operator")).child(operator)),
            )
            .children(value)
            .when(!set, |el| {
                el.child(icons::CHEVRON_DOWN.size(px(14.0)).ink(piece("chevron").ink))
            });
        let face = press(
            face,
            (self.id.clone(), "face"),
            Role::Button,
            name,
            &self.face,
            Rc::new(act),
        );
        let face = face.when(opens, |el| el.aria_expanded(open));
        let remove = clear.map(|clear| {
            let own = focus((self.id.clone(), "clear"), window, cx);
            let hover = t.paint("filter-chip.base.hover.remove");
            let outline = t.paint("filter-chip.base.focus.remove").outline;
            let rest = piece("remove");
            let back = self.face.handle.clone();
            let button = row()
                .relative()
                .flex_none()
                .h_full()
                .px(px(6.0))
                .border_l_1()
                .when_some(rest.rule, |el, rule| el.border_color(rule))
                .rounded_r(inner)
                .paint(rest)
                .hover(|el| el.paint(hover))
                .child(icons::X.size(px(14.0)))
                .when_some(outline.filter(|_| own.visible), |el, outline| {
                    el.child(ring(outline, inner, px(0.0)))
                });
            press(
                button,
                (self.id.clone(), "clear"),
                Role::Button,
                self.clear_name,
                &own,
                Rc::new(move |_, window, cx| {
                    window.focus(&back, cx);
                    clear(window, cx);
                }),
            )
        });
        row()
            .id(self.id)
            .relative()
            .flex_none()
            .max_w_full()
            .h(t.target(t.density("control")))
            .border_1()
            .rounded(radius)
            .text_role(&t, TextRole::Sm)
            .whitespace_nowrap()
            .paint(container)
            .child(face)
            .children(remove)
            .when_some(outline.filter(|_| self.face.visible), |el, outline| {
                el.child(ring(outline, radius, px(1.0)))
            })
    }
}

impl RenderOnce for FilterChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (id, order, multiple) = (self.id, self.order, self.multiple);
        let own = window.use_keyed_state((id.clone(), "chosen"), cx, |_, _| self.default_selected);
        let held = self.selected.is_some();
        let chosen = self.selected.unwrap_or_else(|| own.read(cx).clone());
        let heard = self.select;
        let choose: Choose = Rc::new(move |next, window, cx| {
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
        let labels = |options: &Rc<Vec<SelectOption>>| {
            let label = |option: &SelectOption| option.label.clone();
            let labels: Vec<SharedString> = match order {
                ChosenOrder::Options => {
                    let on = options.iter().filter(|option| chosen.contains(&option.value));
                    on.map(label).collect()
                }
                ChosenOrder::Picked => {
                    let find = |value: &SharedString| options.iter().find(|option| option.value == *value);
                    chosen.iter().filter_map(find).map(label).collect()
                }
            };
            said_options(&labels, "filterChip.more", cx)
        };
        let value = self.value.or_else(|| self.options.as_ref().and_then(labels));
        let clear = match (&self.options, self.clear) {
            (None, clear) => clear,
            (Some(_), clear) => {
                let choose = choose.clone();
                Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                    choose(Vec::new(), window, cx);
                    if let Some(clear) = &clear {
                        clear(window, cx);
                    }
                }) as Act)
            }
        };
        let face = match self.face {
            Some(handle) => Focus::of(handle, window),
            None => focus((id.clone(), "face"), window, cx),
        };
        let clear_name = self.clear_name.unwrap_or_else(|| {
            let facet = self.facet.clone();
            phrase(cx, "filterChip.clear", &[("facet", facet.into())])
        });
        let facet = self.facet.clone();
        let editor_name = self.editor_name.unwrap_or_else(|| facet.clone());
        let look = Look {
            id: id.clone(),
            facet: self.facet,
            icon: self.icon,
            operator: self.operator,
            value: value.filter(|value| !value.is_empty()),
            face,
            clear,
            clear_name,
        };
        let part: ElementId = (id, "menu").into();
        let (open_change, open) = (self.open_change, self.default_open);
        let place = Place::new(Side::Bottom, Align::Start);
        let popover = |part: ElementId, look: Look| {
            Popover::new(part)
                .place(place)
                .default_open(open)
                .when_some(self.held.as_ref(), |popover, held| popover.held_by(held))
                .when_some(open_change.clone(), |popover, heard| {
                    popover.on_open_change(move |open, window, cx| heard(open, window, cx))
                })
                .trigger(move |handle, window, cx| {
                    let toggled = handle.clone();
                    let toggle = move |_: &ClickEvent, window: &mut Window, cx: &mut App| toggled.toggle(window, cx);
                    look.draw(handle.is_open(cx), true, toggle, window, cx)
                })
        };

        if let Some(editor) = self.editor {
            return popover(part, look)
                .content(move |handle, room, window, cx| {
                    let t = tokens(window, cx);
                    let editor = editor(handle, room, window, cx);
                    popup_surface(&t)
                        .id("editor")
                        .role(Role::Dialog)
                        .aria_label(editor_name)
                        .w(px(320.0))
                        .max_w(room.window.width - px(32.0))
                        .child(editor)
                })
                .into_any_element();
        }
        let Some(options) = self.options else {
            let act = self.press;
            let press = move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(act) = &act {
                    act(event, window, cx);
                }
            };
            return look.draw(false, false, press, window, cx).into_any_element();
        };
        if self.search.unwrap_or(options.len() > SEARCH_PAST) {
            return popover(part, look)
                .content(move |handle, room, window, cx| {
                    let t = tokens(window, cx);
                    let handle = handle.clone();
                    let mut rows: Vec<SelectOption> = options.to_vec();
                    if !multiple {
                        rows.insert(0, SelectOption::new("", word(cx, "filterChip.any")));
                    }
                    let picked = chosen.clone();
                    let list = SearchList::new("values", SearchSource::held(rows), move |option, window, cx| {
                        if multiple {
                            return choose(turned(&options, &picked, &option.value, order), window, cx);
                        }
                        handle.hide(window, cx);
                        let value = Some(option.value.clone()).filter(|value| !value.is_empty());
                        choose(value.into_iter().collect(), window, cx);
                    });
                    let list = if multiple {
                        list.ticked(chosen)
                    } else {
                        list.chosen(chosen.into_iter().next())
                    };
                    popup_surface(&t)
                        .id("values")
                        .role(Role::Dialog)
                        .aria_label(facet)
                        .w(px(288.0))
                        .max_w(room.window.width - px(32.0))
                        .child(
                            list.words(word(cx, "filterChip.search"), word(cx, "filterChip.empty"))
                                .max_height(room.height(&place).min(px(384.0))),
                        )
                })
                .into_any_element();
        }

        let menu = popover_menu(
            &options,
            &chosen,
            multiple,
            order,
            choose,
            self.held.as_ref(),
            &part,
            window,
            cx,
        );
        menu.align(Align::Start)
            .default_open(open)
            .max_width(px(320.0))
            .when_some(open_change, |menu, heard| {
                menu.on_open_change(move |open, window, cx| heard(open, window, cx))
            })
            .trigger(move |handle, window, cx| {
                let toggled = handle.clone();
                let toggle = move |_: &ClickEvent, window: &mut Window, cx: &mut App| toggled.toggle(window, cx);
                look.draw(handle.is_open(cx), true, toggle, window, cx)
            })
            .into_any_element()
    }
}

/// The menu of a few options: one to pick, which closes it, or several to tick.
fn popover_menu(
    options: &Rc<Vec<SelectOption>>,
    chosen: &[SharedString],
    multiple: bool,
    order: ChosenOrder,
    choose: Choose,
    held: Option<&PopoverHandle>,
    part: &ElementId,
    window: &mut Window,
    cx: &mut App,
) -> Menu {
    let handle = held
        .cloned()
        .unwrap_or_else(|| crate::popover_state(part.clone(), window, cx));
    let mut items = Vec::new();
    let pick = |value: Option<SharedString>| {
        let (choose, close) = (choose.clone(), handle.clone());
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            close.hide(window, cx);
            choose(value.clone().into_iter().collect(), window, cx);
        }
    };
    if !multiple {
        items.push(MenuItem::radio(
            word(cx, "filterChip.any"),
            chosen.is_empty(),
            pick(None),
        ));
        items.push(MenuItem::Separator);
    }
    for option in options.iter() {
        let on = chosen.contains(&option.value);
        let item = if multiple {
            let (options, chosen, value) = (options.clone(), chosen.to_vec(), option.value.clone());
            let choose = choose.clone();
            MenuItem::check(option.label.clone(), on, move |_, window, cx| {
                choose(turned(&options, &chosen, &value, order), window, cx)
            })
        } else {
            MenuItem::radio(option.label.clone(), on, pick(Some(option.value.clone())))
        };
        items.push(item.lead(option.lead.clone()).row(option.row.clone()));
    }
    Menu::new(part.clone(), items).held_by(&handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_added_in_the_order_asked_for() {
        let options = ["queued", "running", "failed"].map(SelectOption::from);
        let chosen: [SharedString; 1] = ["failed".into()];
        let next = |order| turned(&options, &chosen, &"queued".into(), order);
        assert_eq!(next(ChosenOrder::Options), ["queued", "failed"]);
        assert_eq!(next(ChosenOrder::Picked), ["failed", "queued"]);
        assert!(turned(&options, &chosen, &"failed".into(), ChosenOrder::Options).is_empty());
    }
}
