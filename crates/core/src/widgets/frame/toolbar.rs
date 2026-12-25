//! A row of actions that gives way: what does not fit moves, from the last, into a More menu, and
//! the primary one stays.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::own_width;
use crate::{
    Align, Button, ButtonVariant, ControlSize, Icon, IconButton, Menu, MenuItem, Side, TextExt, TextRole, Tokens,
    icons, row, text_width, tokens, widgets::dialog::Act, word,
};

type Drawn = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// An action that is a button in the row and an entry in More.
#[derive(Clone)]
pub struct ToolbarItem {
    id: SharedString,
    label: SharedString,
    face: Option<SharedString>,
    icon: Option<Icon>,
    disabled: bool,
    reason: Option<SharedString>,
    destructive: bool,
    pressed: Option<bool>,
    ways: Vec<MenuItem>,
    drawn: Option<Drawn>,
    act: Act,
}

impl ToolbarItem {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            face: None,
            icon: None,
            disabled: false,
            reason: None,
            destructive: false,
            pressed: None,
            ways: Vec::new(),
            drawn: None,
            act: Rc::new(act),
        }
    }

    /// Shorter words in the row, where the page names the rest: "New" for "New job".
    pub fn face(mut self, face: impl Into<SharedString>) -> Self {
        self.face = Some(face.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why it cannot be done now: in its tooltip in the row, under its entry in More.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// On or off, for one that toggles.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// Related ways to do it, under a chevron beside it.
    pub fn ways(mut self, ways: impl IntoIterator<Item = MenuItem>) -> Self {
        self.ways = ways.into_iter().collect();
        self
    }

    /// A part of the app's in its button's place, such as a download that shows how far it is; what
    /// folds into More is still an entry.
    pub fn drawn<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.drawn = Some(Rc::new(move |window, cx| draw(window, cx).into_any_element()));
        self
    }

    fn words(&self) -> SharedString {
        self.face.clone().unwrap_or_else(|| self.label.clone())
    }

    /// How wide it stands in the row, as `button` draws it.
    fn width(&self, icons: bool, t: &Tokens, window: &Window) -> Pixels {
        let icon = icons && self.icon.is_some();
        let words = text_width(&self.words(), TextRole::Badge, t, window);
        let side = |icon: bool| if icon { 6.0 + 14.0 + 4.0 } else { 10.0 };
        let split = if self.ways.is_empty() {
            px(0.0)
        } else {
            t.target(ControlSize::Sm.height(t)) + px(1.0)
        };
        words + px(side(icon) + 10.0 + 2.0) + split
    }

    /// The app's part and how wide it stood when it was last drawn, or as a button would.
    fn measured(self, icons: bool, t: &Tokens, window: &mut Window, cx: &mut App) -> (Pixels, Placed) {
        let guess = self.width(icons, t, window);
        let Some(draw) = self.drawn.clone() else {
            return (guess, Placed { item: self, own: None });
        };
        let (width, ruler) = own_width((ElementId::from(self.id.clone()), "drawn"), window, cx);
        let own = Box::new(move |window: &mut Window, cx: &mut App| {
            div()
                .relative()
                .flex_none()
                .child(ruler)
                .child(draw(window, cx))
                .into_any_element()
        });
        (
            width.unwrap_or(guess),
            Placed {
                item: self,
                own: Some(own),
            },
        )
    }

    fn button(self, variant: ButtonVariant, icons: bool, more: SharedString, t: &Tokens) -> AnyElement {
        let act = self.act.clone();
        let words = self.words();
        let split = !self.ways.is_empty();
        let shut = self.disabled || self.reason.is_some();
        let face = Button::new(self.id.clone(), words)
            .named(self.label.clone())
            .variant(variant)
            .size(ControlSize::Sm)
            .icon(self.icon.filter(|_| icons))
            .disabled(self.disabled)
            .reason(self.reason.clone())
            .map(|b| if self.destructive { b.destructive_hover() } else { b })
            .map(|b| if split { b.joined(Side::Right) } else { b })
            .when_some(self.pressed, Button::pressed)
            .on_click(move |_, window, cx| act(window, cx));
        if !split {
            return face.into_any_element();
        }
        // the seam between the two halves, in the face's own ink
        let seam = if variant == ButtonVariant::Default {
            t.color_at("primary-foreground", 0.3)
        } else {
            t.color("border")
        };
        let chevron = Menu::new((ElementId::from(self.id.clone()), "ways"), self.ways)
            .align(Align::End)
            .trigger(move |menu, _, cx| {
                IconButton::new("ways", icons::CHEVRON_DOWN, more)
                    .variant(variant)
                    .joined(Side::Left)
                    .menu(menu.is_open(cx))
                    .disabled(shut)
                    .on_click(menu.toggles())
            });
        row()
            .flex_none()
            .child(face)
            .child(div().w(px(1.0)).h_full().bg(seam))
            .child(chevron)
            .into_any_element()
    }

    /// Its entries in More: itself, then its related ways.
    fn entries(self) -> Vec<MenuItem> {
        let act = self.act.clone();
        let own = match self.pressed {
            Some(on) => MenuItem::check(self.label, on, move |_, window, cx| act(window, cx)),
            None => {
                let shut = self.disabled || self.reason.is_some();
                let own = MenuItem::action(self.label, move |_, window, cx| act(window, cx))
                    .icon(self.icon)
                    .detail(self.reason)
                    .disabled(shut);
                if self.destructive { own.destructive() } else { own }.into()
            }
        };
        [own].into_iter().chain(self.ways).collect()
    }
}

/// An item whose width is known, with the app's part where it has one.
struct Placed {
    item: ToolbarItem,
    own: Option<Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>>,
}

const GAP: f32 = 8.0;

/// How many of `widths` stand in `room` with a gap between each two, keeping room for More when
/// any are left out.
fn fit(widths: &[f32], room: f32, more: f32) -> usize {
    let taken = |count: usize| widths[..count].iter().sum::<f32>() + GAP * count.saturating_sub(1) as f32;
    if taken(widths.len()) <= room {
        return widths.len();
    }
    (0..widths.len())
        .rev()
        .find(|count| taken(*count) + if *count > 0 { GAP } else { 0.0 } + more <= room)
        .unwrap_or(0)
}

/// The title a toolbar names its content by, such as the month a calendar shows. As a child of the
/// toolbar it takes the room the tools leave and is cut short where there is less.
#[derive(IntoElement)]
pub struct ToolbarTitle {
    words: SharedString,
    level: usize,
}

impl ToolbarTitle {
    pub fn new(words: impl Into<SharedString>) -> Self {
        Self {
            words: words.into(),
            level: 2,
        }
    }

    /// Its level among the page's headings; 2 without one.
    pub fn level(mut self, level: usize) -> Self {
        self.level = level;
        self
    }
}

impl RenderOnce for ToolbarTitle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        div()
            .id("toolbar-title")
            .role(Role::Heading)
            .aria_level(self.level)
            .aria_label(self.words.clone())
            .min_w_0()
            .flex_auto()
            .truncate()
            .text_role(&t, TextRole::DetailTitle)
            .child(self.words)
    }
}

#[derive(IntoElement)]
pub struct Toolbar {
    id: ElementId,
    title: Option<ToolbarTitle>,
    lead: Option<(AnyElement, Pixels)>,
    items: Vec<ToolbarItem>,
    menu: Vec<MenuItem>,
    open: bool,
    primary: Option<ToolbarItem>,
    words_only: bool,
    variant: ButtonVariant,
    end: bool,
    search: Option<AnyElement>,
    tail: Option<AnyElement>,
    children: Vec<AnyElement>,
    pane: bool,
}

/// The room the tools ask of the row before they go to a line of their own, and what they ask with a
/// title among them.
const ROOM: Pixels = px(96.0);
const TITLED: Pixels = px(256.0);

/// Narrower than this, a toolbar's search takes a line of its own.
const NARROW: Pixels = px(448.0);

impl Toolbar {
    pub fn new(id: impl Into<ElementId>, items: impl IntoIterator<Item = ToolbarItem>) -> Self {
        Self {
            id: id.into(),
            title: None,
            lead: None,
            items: items.into_iter().collect(),
            menu: Vec::new(),
            open: false,
            primary: None,
            words_only: false,
            variant: ButtonVariant::Ghost,
            end: false,
            search: None,
            tail: None,
            children: Vec::new(),
            pane: false,
        }
    }

    /// A title in the items' own room, before them: the items fold for it, and the row keeps more
    /// room for both.
    pub fn title(mut self, title: ToolbarTitle) -> Self {
        self.title = Some(title);
        self
    }

    /// A part before the items that never folds, and the room kept for it.
    pub fn lead(mut self, lead: impl IntoElement, width: Pixels) -> Self {
        self.lead = Some((lead.into_any_element(), width));
        self
    }

    /// Entries that are always in More, after the items folded into it.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// More stands open when it is first drawn.
    pub fn default_more_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The field the row begins with, a search or a quick add, sized by the toolbar.
    pub fn search(mut self, field: impl IntoElement) -> Self {
        self.search = Some(field.into_any_element());
        self
    }

    /// What stands at the row's right end, such as a view switch; it goes to a line of its own
    /// where the row has no room for it.
    pub fn end(mut self, tools: impl IntoElement) -> Self {
        self.tail = Some(tools.into_any_element());
        self
    }

    /// The filled action at the end, which never folds.
    pub fn primary(mut self, item: impl Into<Option<ToolbarItem>>) -> Self {
        self.primary = item.into();
        self
    }

    /// The row's buttons by their words alone; their icons stand in More.
    pub fn words_only(mut self, words_only: bool) -> Self {
        self.words_only = words_only;
        self
    }

    /// Framed buttons, as a page header's actions are.
    pub fn outline(mut self) -> Self {
        self.variant = ButtonVariant::Outline;
        self
    }

    /// At the end of the room rather than its start.
    pub fn at_end(mut self) -> Self {
        self.end = true;
        self
    }

    /// The strip over a pane's content: its own padding, and a rule under it.
    pub fn pane(mut self) -> Self {
        self.pane = true;
        self
    }
}

/// Parts of the page's own between the search and the items, such as filter chips; they never fold,
/// and go to more lines where the row has no room for them.
impl ParentElement for Toolbar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Toolbar {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (search, tail) = (self.search.take(), self.tail.take());
        let children = std::mem::take(&mut self.children);
        let pane = self.pane;
        if search.is_none() && tail.is_none() && children.is_empty() && !pane {
            return self.tools(None, window, cx).into_any_element();
        }
        let id = ElementId::from((self.id.clone(), "row"));
        let (width, ruler) = own_width(id.clone(), window, cx);
        let t = tokens(window, cx);
        let narrow = width.map_or(t.phone, |width| width < NARROW);
        let room = if self.title.is_some() { TITLED } else { ROOM };
        let some = self.title.is_some()
            || self.lead.is_some()
            || self.primary.is_some()
            || !self.items.is_empty()
            || !self.menu.is_empty();
        let field = div().flex_none().map(|field| match narrow {
            true => field.w_full(),
            false => field.w(px(256.0)),
        });
        let line = row()
            .id(id)
            .relative()
            .w_full()
            .flex_none()
            .flex_wrap()
            .gap_x(px(12.0))
            .gap_y(px(8.0))
            .child(ruler)
            .children(search.map(|search| field.child(search)))
            .children(children)
            .children(some.then(|| self.tools(Some(room), window, cx)))
            .children(tail.map(|tail| row().ml_auto().min_w_0().flex_wrap().gap(px(GAP)).child(tail)));
        if !pane {
            return line.into_any_element();
        }
        div()
            .flex_none()
            .w_full()
            .px(t.density("panel-pad"))
            .py(px(8.0))
            .border_b_1()
            .border_color(t.color("border"))
            .child(line.min_h(t.density("control")))
            .into_any_element()
    }
}

impl Toolbar {
    /// The items, those that do not fit folded into More, asking `room` of the row they stand in.
    fn tools(self, room: Option<Pixels>, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let icons = !self.words_only;
        let (widths, mut inline): (Vec<f32>, Vec<Placed>) = window.with_id(self.id.clone(), |window| {
            let measured = self.items.into_iter().map(|item| item.measured(icons, &t, window, cx));
            measured.map(|(width, item)| (f32::from(width), item)).unzip()
        });
        let width_of = |item: &ToolbarItem| f32::from(item.width(icons, &t, window));
        let kept = self.primary.iter().map(|p| width_of(p) + GAP).sum::<f32>()
            + self.lead.as_ref().map_or(0.0, |(_, w)| f32::from(*w) + GAP)
            + self.title.as_ref().map_or(0.0, |title| {
                f32::from(text_width(&title.words, TextRole::DetailTitle, &t, window)) + GAP
            });
        let square = f32::from(t.target(ControlSize::Sm.height(&t)));
        // More stands whenever it holds entries of its own, so its room is kept
        let always = !self.menu.is_empty();
        let (kept, more) = if always {
            (kept + square + GAP, 0.0)
        } else {
            (kept, square)
        };
        let count = width.map_or(widths.len(), |width| fit(&widths, f32::from(width) - kept, more));
        let ways = word(cx, "toolbar.moreWays");
        let folded = inline.split_off(count);
        let variant = self.variant;
        let rule = (always && !folded.is_empty()).then_some(MenuItem::Separator);
        let entries = folded.into_iter().flat_map(|placed| placed.item.entries());
        let entries: Vec<MenuItem> = entries.chain(rule).chain(self.menu).collect();
        let more = (!entries.is_empty()).then(|| {
            Menu::new("more", entries)
                .default_open(self.open)
                .align(Align::End)
                .min_width(px(192.0))
                .trigger(move |menu, _, cx| {
                    IconButton::new("more", icons::ELLIPSIS, word(cx, "toolbar.more"))
                        .variant(variant)
                        .menu(menu.is_open(cx))
                        .on_click(menu.toggles())
                })
        });
        let inline: Vec<AnyElement> = inline
            .into_iter()
            .map(|placed| match placed.own {
                Some(draw) => draw(window, cx),
                None => placed.item.button(variant, icons, ways.clone(), &t),
            })
            .collect();
        row()
            .id(self.id)
            .relative()
            .flex_1()
            .when_some(room, |r, room| r.flex_basis(room))
            .min_w_0()
            .gap(px(GAP))
            .when(self.end, |r| r.justify_end())
            .child(ruler)
            .children(self.title)
            .children(self.lead.map(|(lead, _)| div().flex_none().child(lead)))
            .children(inline)
            .children(more)
            .children(
                self.primary
                    .map(|item| item.button(ButtonVariant::Default, icons, ways.clone(), &t)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_fold_from_the_last_and_leave_room_for_more() {
        let widths = [60.0, 80.0, 70.0];
        assert_eq!(fit(&widths, 226.0, 28.0), 3);
        assert_eq!(fit(&widths, 225.0, 28.0), 2);
        assert_eq!(fit(&widths, 183.0, 28.0), 1);
        assert_eq!(fit(&widths, 40.0, 28.0), 0);
        assert_eq!(fit(&[], 0.0, 28.0), 0);
    }
}
