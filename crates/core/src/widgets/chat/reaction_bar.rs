//! Reaction bar (sokkel-design `parts/reaction-bar`): the quick reactions in a row, the same row in a popover, and the
//! reactions below a message.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, Pixels, Role, ScrollHandle, SharedString, Window, div,
    prelude::*, px,
};

use super::emoji_picker::{PickedEmoji, Select};
use super::walk;
use super::writing::{Hear, Press};

use crate::{
    Align, EmojiPicker, EmojiPickerPopover, PaintExt, Place, Popover, PopoverHandle, Reaction, Side, TextExt, TextRole,
    Tokens, Tooltip, icons, phrase, popup_surface, pressable, ring, row, tokens, word,
};

/// The reactions in a bar if the app does not give its own: each emoji and its name.
pub const QUICK_REACTIONS: [(&str, &str); 9] = [
    ("\u{2764}\u{FE0F}", "red heart"),
    ("\u{1F44D}", "thumbs up"),
    ("\u{1F389}", "party popper"),
    ("\u{1F44F}", "clapping hands"),
    ("\u{1F602}", "face with tears of joy"),
    ("\u{1F62E}", "face with open mouth"),
    ("\u{1F622}", "crying face"),
    ("\u{1F914}", "thinking face"),
    ("\u{1F44E}", "thumbs down"),
];

type OpenChange = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

#[derive(Clone, IntoElement)]
pub struct ReactionBar {
    id: ElementId,
    reactions: Vec<(SharedString, SharedString)>,
    selected: Vec<SharedString>,
    more: bool,
    more_open: Option<bool>,
    default_more_open: bool,
    more_change: Option<OpenChange>,
    picker: EmojiPicker,
    picker_place: Place,
    picker_corner: Option<Pixels>,
    small: bool,
    framed: bool,
    label: Option<SharedString>,
    takes_focus: bool,
    react: Option<Select>,
}

impl ReactionBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            reactions: QUICK_REACTIONS
                .iter()
                .map(|(emoji, name)| (SharedString::new_static(emoji), SharedString::new_static(name)))
                .collect(),
            selected: Vec::new(),
            more: true,
            more_open: None,
            default_more_open: false,
            more_change: None,
            picker: EmojiPicker::new((id.clone(), "picker")),
            picker_place: Place::new(Side::Top, Align::End),
            picker_corner: None,
            small: false,
            framed: true,
            label: None,
            takes_focus: false,
            react: None,
            id,
        }
    }

    /// Called with the chosen emoji, from the row or from the full list.
    pub fn on_react(mut self, react: impl Fn(&PickedEmoji, &mut Window, &mut App) + 'static) -> Self {
        self.react = Some(Rc::new(react));
        self
    }

    /// The quick reactions, each emoji with its name. The default is [`QUICK_REACTIONS`].
    pub fn reactions<E: Into<SharedString>, N: Into<SharedString>>(
        mut self,
        reactions: impl IntoIterator<Item = (E, N)>,
    ) -> Self {
        self.reactions = reactions
            .into_iter()
            .map(|(emoji, name)| (emoji.into(), name.into()))
            .collect();
        self
    }

    /// The emoji that the person has already given, shown as pressed.
    pub fn selected(mut self, selected: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.selected = selected.into_iter().map(Into::into).collect();
        self
    }

    /// Whether the button for the full list shows at the end.
    pub fn more(mut self, more: bool) -> Self {
        self.more = more;
        self
    }

    pub fn more_open(mut self, open: bool) -> Self {
        self.more_open = Some(open);
        self
    }

    pub fn default_more_open(mut self, open: bool) -> Self {
        self.default_more_open = open;
        self
    }

    pub fn on_more_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.more_change = Some(Rc::new(change));
        self
    }

    /// The full list with its options. The emoji that the user picks in it goes to [`ReactionBar::on_react`].
    pub fn picker(mut self, picker: EmojiPicker) -> Self {
        self.picker = picker;
        self
    }

    /// A smaller bar, for the hover bar of a message or a small toolbar.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Without a background of its own, for a place inside a toolbar or a popover.
    pub fn unframed(mut self) -> Self {
        self.framed = false;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The focus goes to its first reaction once it is drawn.
    pub(crate) fn takes_focus(mut self) -> Self {
        self.takes_focus = true;
        self
    }

    /// Where the full list stands and its corners, for a bar inside a surface of its own.
    pub(crate) fn picker_popup(mut self, gap: Pixels, corner: Pixels) -> Self {
        self.picker_place = self.picker_place.gap(gap);
        self.picker_corner = Some(corner);
        self
    }

    fn sized<E: Styled>(&self, face: E, t: &Tokens) -> E {
        let (side, role) = if self.small {
            (px(28.0), TextRole::Base)
        } else {
            (px(36.0), TextRole::Emoji)
        };
        face.flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(side)
            .rounded_full()
            .text_role(t, role)
    }
}

impl RenderOnce for ReactionBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // two bars of one parent keep apart what they remember
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl ReactionBar {
    fn drawn(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("reaction-bar.base.{state}.{piece}"));
        let round = px(if self.small { 14.0 } else { 18.0 });
        let (hover, given) = (paint("hover", "reaction"), paint("pressed", "reaction"));
        let outline = paint("focus", "reaction").outline;
        let mut handles: Vec<FocusHandle> = Vec::new();
        let mut reactions: Vec<AnyElement> = Vec::new();
        for (i, (emoji, name)) in self.reactions.iter().enumerate() {
            let (button, focus) = pressable(("reaction", i), name.clone(), window, cx);
            handles.push(focus.handle);
            let on = self.selected.contains(emoji);
            let react = self.react.clone();
            let picked = PickedEmoji {
                emoji: emoji.clone(),
                name: name.clone(),
            };
            let face = self
                .sized(button, &t)
                .aria_toggled(on.into())
                .when(on, |b| b.paint(given))
                .when(!on, |b| b.hover(move |b| b.paint(hover)))
                .child(emoji.clone())
                // inside the circle, since the row clips what stands out of it
                .children(given.ring.filter(|_| on).map(|(color, width)| {
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_full()
                        .border(width)
                        .border_color(color)
                }))
                .children(outline.filter(|_| focus.visible).map(|o| ring(o, round, px(0.0))))
                .on_click(move |_, window, cx| {
                    if let Some(react) = &react {
                        react(&picked, window, cx);
                    }
                });
            let tip = Tooltip::new(name.clone()).on(("reaction", i), focus.visible, face, window, cx);
            reactions.push(tip.into_any_element());
        }

        let more = self.more.then(|| {
            let name = word(cx, "reactionBar.more");
            let (button, focus) = pressable("more", name.clone(), window, cx);
            handles.push(focus.handle);
            let (rest, hover, open) = (paint("rest", "more"), paint("hover", "more"), paint("open", "more"));
            let outline = paint("focus", "more").outline;
            let button = self.sized(button, &t);
            let mut picker = self.picker.clone();
            if let Some(react) = self.react.clone() {
                picker = picker.on_select(move |picked, window, cx| react(picked, window, cx));
            }
            let mut popover = EmojiPickerPopover::new(picker)
                .place(self.picker_place)
                .corner(self.picker_corner)
                .open(self.more_open)
                .default_open(self.default_more_open)
                .trigger(move |handle, window, cx| {
                    let shown = handle.is_open(cx);
                    let face = button
                        .aria_expanded(shown)
                        .paint(if shown { open } else { rest })
                        .hover(move |b| b.paint(hover))
                        .child(icons::SMILE_PLUS.size(px(20.0)))
                        .children(outline.filter(|_| focus.visible).map(|o| ring(o, round, px(0.0))))
                        .on_click(handle.toggles());
                    Tooltip::new(name).on("more", focus.visible && !shown, face, window, cx)
                });
            if let Some(change) = self.more_change.take() {
                popover = popover.on_open_change(move |open, window, cx| change(open, window, cx));
            }
            popover
        });

        // the reaction the arrows went to is brought into the row, once each time
        let scroll = window
            .use_keyed_state("row", cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let shown = window.use_keyed_state("shown", cx, |_, _| None);
        let at = handles[..self.reactions.len()]
            .iter()
            .position(|one| one.is_focused(window));
        if *shown.read(cx) != at {
            shown.update(cx, |shown, _| *shown = at);
            if let Some(at) = at {
                scroll.scroll_to_item(at);
            }
        }
        let begun = window.use_keyed_state("begun", cx, |_, _| false);
        if !*begun.read(cx) {
            begun.update(cx, |begun, _| *begun = true);
            if let Some(first) = handles.first().filter(|_| self.takes_focus).cloned() {
                window.defer(cx, move |window, cx| window.focus(&first, cx));
            }
        }
        let bar = if self.framed {
            popup_surface(&t).flex_row().p(px(4.0))
        } else {
            row()
        };
        bar.id(self.id)
            .role(Role::Toolbar)
            .aria_label(self.label.unwrap_or_else(|| word(cx, "reactionBar.label")))
            .items_center()
            .gap(px(2.0))
            .min_w_0()
            .max_w_full()
            .on_key_down(walk(handles))
            .child(
                row()
                    .id("reactions")
                    .min_w_0()
                    .gap(px(2.0))
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .children(reactions),
            )
            .children(more)
    }
}

type Trigger = Box<dyn FnOnce(&PopoverHandle, &mut Window, &mut App) -> AnyElement>;

/// The reaction bar in a popover, which closes after the user gives a reaction.
#[derive(IntoElement)]
pub struct ReactionPopover {
    bar: ReactionBar,
    place: Place,
    open: Option<bool>,
    default_open: bool,
    change: Option<OpenChange>,
    trigger: Option<Trigger>,
}

impl ReactionPopover {
    pub fn new(bar: ReactionBar) -> Self {
        Self {
            bar,
            place: Place::new(Side::Top, Align::End),
            open: None,
            default_open: false,
            change: None,
            trigger: None,
        }
    }

    pub fn trigger<E: IntoElement>(
        mut self,
        trigger: impl FnOnce(&PopoverHandle, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.trigger = Some(Box::new(|handle, window, cx| {
            trigger(handle, window, cx).into_any_element()
        }));
        self
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for ReactionPopover {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut bar = self.bar;
        let mut popover = Popover::new((bar.id.clone(), "popover"))
            .place(self.place)
            .default_open(self.default_open);
        if let Some(open) = self.open {
            popover = popover.open(open);
        }
        if let Some(change) = self.change {
            popover = popover.on_open_change(move |open, window, cx| change(open, window, cx));
        }
        if let Some(trigger) = self.trigger {
            popover = popover.trigger(trigger);
        }
        popover.content(move |handle, room, window, cx| {
            let (closes, react) = (handle.clone(), bar.react.take());
            let bar = bar.unframed().takes_focus().on_react(move |picked, window, cx| {
                closes.hide(window, cx);
                if let Some(react) = &react {
                    react(picked, window, cx);
                }
            });
            popup_surface(&tokens(window, cx))
                .max_w(room.window.width - px(16.0))
                .p(px(4.0))
                .child(bar)
        })
    }
}

/// The reactions below a message, each with its count, and a button that adds one. It shows nothing if there are no
/// reactions and the user cannot add one.
#[derive(IntoElement)]
pub struct ReactionChips {
    id: ElementId,
    reactions: Vec<Reaction>,
    toggle: Option<Hear<SharedString>>,
    react: Option<Select>,
    add: Option<Press>,
    bar: ReactionBar,
}

impl ReactionChips {
    pub fn new(id: impl Into<ElementId>, reactions: impl IntoIterator<Item = Reaction>) -> Self {
        let id = id.into();
        Self {
            reactions: reactions.into_iter().collect(),
            toggle: None,
            react: None,
            add: None,
            bar: ReactionBar::new((id.clone(), "bar")),
            id,
        }
    }

    /// Called with the id of the reaction that the user presses, to add the user's own reaction or to remove it.
    pub fn on_toggle(mut self, toggle: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.toggle = Some(Rc::new(toggle));
        self
    }

    /// Adds the add button, which opens the reaction bar. Called with the chosen emoji.
    pub fn on_react(mut self, react: impl Fn(&PickedEmoji, &mut Window, &mut App) + 'static) -> Self {
        self.react = Some(Rc::new(react));
        self
    }

    /// Adds the add button, for an app that handles the press itself.
    pub fn on_add(mut self, add: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }

    /// The reaction bar that the add button opens, with its options.
    pub fn bar(mut self, bar: ReactionBar) -> Self {
        self.bar = bar;
        self
    }
}

impl RenderOnce for ReactionChips {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl ReactionChips {
    fn drawn(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let offers = self.react.is_some() || self.add.is_some();
        if self.reactions.is_empty() && !offers {
            return div().into_any_element();
        }
        let paint = |state: &str, piece: &str| t.paint(&format!("reaction-bar.base.{state}.{piece}"));
        let radius = t.radius("control");
        let shape = |button: gpui::Stateful<Div>| {
            button
                .flex()
                .flex_none()
                .items_center()
                .h(px(24.0))
                .px(px(5.0))
                .gap(px(4.0))
                .rounded(radius)
                .border_1()
        };
        let mut chips: Vec<AnyElement> = Vec::new();
        for (i, reaction) in self.reactions.iter().enumerate() {
            let count = usize::try_from(reaction.count).unwrap_or_default();
            let args = [("label", reaction.label.clone().into()), ("count", count.into())];
            let name = phrase(cx, "reactionChips.count", &args);
            let (button, focus) = pressable(("chip", i), name, window, cx);
            let outline = paint("focus", "chip").outline.filter(|_| focus.visible);
            let (toggle, id) = (self.toggle.clone(), reaction.id.clone());
            let hover = paint("hover", "chip");
            let chip = shape(button)
                .aria_toggled(reaction.mine.into())
                .paint(paint(if reaction.mine { "mine" } else { "rest" }, "chip"))
                .when(!reaction.mine, |chip| chip.hover(move |chip| chip.paint(hover)))
                .child(div().text_role(&t, TextRole::Sm).child(reaction.id.clone()))
                .child(div().text_role(&t, TextRole::Badge).tabular().child(count.to_string()))
                .children(outline.map(|o| ring(o, radius, px(1.0))))
                .on_click(move |_, window, cx| {
                    if let Some(toggle) = &toggle {
                        toggle(&id, window, cx);
                    }
                });
            let tip = Tooltip::new(reaction.label.clone()).on(("chip", i), focus.visible, chip, window, cx);
            chips.push(tip.into_any_element());
        }
        let add = offers.then(|| {
            let name = word(cx, "reactionChips.react");
            let (button, focus) = pressable("add", name.clone(), window, cx);
            let outline = paint("focus", "add").outline.filter(|_| focus.visible);
            let (rest, hover, open) = (paint("rest", "add"), paint("hover", "add"), paint("open", "add"));
            let button = shape(button)
                .hover(move |add| add.paint(hover))
                .child(icons::SMILE_PLUS.size(px(14.0)))
                .children(outline.map(|o| ring(o, radius, px(1.0))));
            match (self.react, self.add) {
                (Some(react), _) => {
                    let mine = self.reactions.iter().filter(|one| one.mine).map(|one| one.id.clone());
                    let bar = self
                        .bar
                        .selected(mine)
                        .on_react(move |picked, window, cx| react(picked, window, cx));
                    ReactionPopover::new(bar)
                        .place(Place::new(Side::Top, Align::Start))
                        .trigger(move |handle, window, cx| {
                            let shown = handle.is_open(cx);
                            let button = button
                                .aria_expanded(shown)
                                .paint(if shown { open } else { rest })
                                .on_click(handle.toggles());
                            Tooltip::new(name).on("add", focus.visible && !shown, button, window, cx)
                        })
                        .into_any_element()
                }
                (None, add) => {
                    let button = button.paint(rest).on_click(move |event, window, cx| {
                        if let Some(add) = &add {
                            add(event, window, cx);
                        }
                    });
                    Tooltip::new(name)
                        .on("add", focus.visible, button, window, cx)
                        .into_any_element()
                }
            }
        });
        row()
            .id(self.id)
            .flex_wrap()
            .gap(px(4.0))
            .children(chips)
            .children(add)
            .into_any_element()
    }
}
