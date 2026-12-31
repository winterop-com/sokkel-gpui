//! File grid (sokkel-ui `FileGrid` and `FileTile`): the files and folders of a folder as tiles.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, FocusHandle, ImageSource, KeyDownEvent, Modifiers, MouseButton, ObjectFit,
    Pixels, Role, SharedString, Stateful, Window, div, img, prelude::*, px,
};

use super::asset_grid::{columns_in, stepped};
use super::file_list::marks;
use super::{DragData, DragGrip, DragPreview, FileEntry, Filed, RowHeights, rows_in_view};
use crate::numbers::file_size_in;
use crate::widgets::frame::own_width;
use crate::widgets::values::Change;
use crate::{
    Checkbox, Outline, PaintExt, TextExt, TextRole, Tokens, col, focus, focus_outline, innermost, keep_focus, locale,
    phrase, probe, ring, row, scroll_state, scrollbar, tokens, word,
};

/// The room around the tiles for the focus ring, which is outside a tile.
const RING: f32 = 4.0;
const GAP: f32 = 12.0;
const TILE: f32 = 152.0;
const GROUP: &str = "file-tile";

/// The height of a tile below its picture, with its border.
fn below(t: &Tokens) -> Pixels {
    let (name, facts) = (t.role(TextRole::Sm).line_height, t.role(TextRole::Xs).line_height);
    px(3.0) + t.px(18.0) + px(name + facts)
}

/// The height of a picture in a tile of this width: four across to three down, inside the border.
fn picture_height(width: Pixels) -> Pixels {
    (width - px(2.0)) * 0.75
}

type Press = Rc<dyn Fn(Modifiers, &mut Window, &mut App)>;

/// How a tile is drawn in its place, alone or in a grid.
struct Place {
    /// The height of the picture. Without it, the picture has the shape of 4 to 3.
    picture: Option<Pixels>,
    /// The focus ring is on the tile.
    ringed: bool,
    /// Tab stops at the checkbox and at the grip.
    stops: bool,
    /// The handle of the grip, when the grid holds it.
    grip: Option<FocusHandle>,
    /// The tile that the user drags now.
    dragged: Entity<Option<SharedString>>,
    press: Option<Press>,
}

/// One file as a tile: its picture, or the icon of its kind, above its name, its marks, its size and the time of the
/// last change. The tile is as wide as its container. [`FileGrid`] shows a full folder.
#[derive(IntoElement)]
pub struct FileTile {
    id: ElementId,
    file: FileEntry,
    thumbnail: Option<ImageSource>,
    selected: bool,
    selecting: bool,
    active: bool,
    select: Option<Change<bool>>,
    open: Option<Change<FileEntry>>,
    drag: Option<DragData>,
}

impl FileTile {
    pub fn new(id: impl Into<ElementId>, file: FileEntry) -> Self {
        Self {
            id: id.into(),
            file,
            thumbnail: None,
            selected: false,
            selecting: false,
            active: false,
            select: None,
            open: None,
            drag: None,
        }
    }

    /// The picture of the file, in place of the icon of its kind. If the picture does not load, the icon stays.
    pub fn thumbnail(mut self, picture: impl Into<Option<ImageSource>>) -> Self {
        self.thumbnail = picture.into();
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Whether some tile near this one is selected. The checkbox then shows all the time, not only on hover.
    pub fn selecting(mut self, selecting: bool) -> Self {
        self.selecting = selecting;
        self
    }

    /// Whether this file is open now, as in a preview beside the tiles.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Adds a checkbox to the tile. Without it, the tile has no selection.
    pub fn on_select(mut self, select: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    pub fn on_open(mut self, open: impl Fn(&FileEntry, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Lets the user drag the tile to another place, or move it from the keyboard with the grip in its corner.
    pub fn drag(mut self, drag: impl Into<Option<DragData>>) -> Self {
        self.drag = drag.into();
        self
    }

    fn picture(&self, height: Option<Pixels>, t: &Tokens) -> Div {
        let (kind, ink) = (self.file.kind, self.file.kind.ink(t));
        let side = t.px(36.0);
        let icon = move || {
            row()
                .size_full()
                .justify_center()
                .child(kind.icon().thin().size(side).ink(ink))
        };
        let corner = (t.radius("surface") - px(1.0)).max(px(0.0));
        div()
            .flex_none()
            .w_full()
            .map(|el| match height {
                Some(height) => el.h(height),
                None => el.aspect_ratio(4.0 / 3.0),
            })
            .rounded_tl(corner)
            .rounded_tr(corner)
            .bg(t.color("muted"))
            .child(match &self.thumbnail {
                Some(picture) => img(picture.clone())
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded_tl(corner)
                    .rounded_tr(corner)
                    .with_fallback(move || icon().into_any_element())
                    .into_any_element(),
                None => icon().into_any_element(),
            })
    }

    /// The size and the time of the last change, those that the file has.
    fn facts(&self, cx: &App) -> SharedString {
        let size = self.file.size.map(|size| file_size_in(size, locale(cx)).to_string());
        let parts = size.into_iter().chain([self.file.modified.to_string()]);
        let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
        parts.join(" \u{b7} ").into()
    }

    /// The tile, inside the id scope of its caller.
    fn draw(self, place: Place, t: &Tokens, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let touch = t.phone || window.last_input_was_touch();
        let opens = self.open.is_some();
        let corner = t.radius("surface");
        let away = place.dragged.read(cx).as_ref() == Some(&self.file.id);
        let name = self.file.name.clone();
        let chip = |el: Div| {
            el.absolute()
                .top(t.px(8.0))
                .rounded(t.length("radius-md"))
                .bg(t.color_at("card", 0.9))
                .elevation(t, "surface")
        };
        let boxed = self.selected || self.selecting || place.ringed || touch;
        let square = self.select.clone().map(|select| {
            let words = phrase(cx, "fileList.selectEntry", &[("name", (&name).into())]);
            let square = Checkbox::new("box", words)
                .tab_stop(place.stops)
                .checked(self.selected)
                .on_change(move |on, window, cx| select(on, window, cx));
            let around = chip(div()).left(t.px(8.0)).p(t.px(2.0)).child(square);
            let inside = focus_within("box", place.stops, window, cx);
            let around = match &inside {
                Some((handle, _)) => around.track_focus(handle),
                None => around,
            };
            let lit = boxed || inside.is_some_and(|(_, lit)| lit);
            around.when(!lit, |el| el.opacity(0.0).group_hover(GROUP, |el| el.opacity(1.0)))
        });
        let grip = self.drag.clone().map(|data| {
            let words = phrase(cx, "fileList.drag", &[("name", (&name).into())]);
            let lifted = place.dragged.clone();
            let grip = DragGrip::new("grip", words, data)
                .ground(t.color_at("card", 0.9))
                .on_lift(move |data, _, cx| lifted.update(cx, |id, _| *id = Some(data.id.clone())));
            let grip = match place.grip {
                Some(handle) => grip.focus(handle),
                None => grip.tab_stop(place.stops),
            };
            let grip = if place.ringed { grip } else { grip.on_hover(GROUP) };
            div().absolute().top(t.px(8.0)).right(t.px(8.0)).child(grip)
        });
        let edge = match (self.selected, self.active) {
            (true, _) => t.color("primary"),
            (_, true) => t.color("border-strong"),
            _ => t.color("border"),
        };
        let outline = match place.ringed {
            true => Some(Outline {
                offset: px(0.0),
                ..focus_outline(t)
            }),
            false => (self.selected || self.active).then_some(Outline {
                color: edge,
                width: px(1.0),
                offset: px(0.0),
            }),
        };
        let head = row()
            .min_w_0()
            .gap(t.px(6.0))
            .border_t_1()
            .border_color(t.color("border"))
            .px(t.px(10.0))
            .py(t.px(8.0))
            .child(self.file.kind.icon().size(t.px(14.0)).ink(self.file.kind.ink(t)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(t, TextRole::Sm)
                    .child(name.clone()),
            )
            .children(marks(&self.file.marks, window, cx));
        let facts = div().mt(t.px(-6.0)).px(t.px(10.0)).pb(t.px(8.0)).child(
            div()
                .h(px(t.role(TextRole::Xs).line_height))
                .truncate()
                .text_role(t, TextRole::Xs)
                .tabular()
                .text_color(t.color("muted-foreground"))
                .child(self.facts(cx)),
        );
        let strong = t.color("border-strong");
        let lifted = place.dragged;
        col()
            .id(self.id.clone())
            .group(GROUP)
            .role(Role::GridCell)
            .aria_label(name.clone())
            .when(self.select.is_some(), |el| el.aria_selected(self.selected))
            .relative()
            .min_w_0()
            .border_1()
            .corner(t, "surface")
            .border_color(edge)
            .bg(t.color("card"))
            .text_color(t.color("card-foreground"))
            .when(opens, |el| el.cursor_pointer())
            .when(opens && !self.selected, |el| el.hover(|el| el.border_color(strong)))
            .when(away, |el| el.opacity(0.4))
            .child(probe(name))
            .child(self.picture(place.picture, t))
            .child(head)
            .child(facts)
            .children(square)
            .children(grip)
            .when_some(outline, |el, outline| el.child(ring(outline, corner, px(1.0))))
            .when_some(place.press, |el, press| {
                el.on_click(move |event, window, cx| press(event.modifiers(), window, cx))
            })
            .when_some(self.drag, |el, drag| {
                el.on_drag(drag, move |data, offset, window, cx| {
                    let id = data.id.clone();
                    lifted.update(cx, |dragged, _| *dragged = Some(id));
                    DragPreview::new(data, offset, window, cx)
                })
            })
    }
}

/// The focus of the box around a control, and whether the keyboard is on the control. A control that Tab does not reach
/// has none.
fn focus_within(id: &'static str, stops: bool, window: &mut Window, cx: &mut App) -> Option<(FocusHandle, bool)> {
    let around = stops.then(|| focus((ElementId::from(id), "around"), window, cx).handle)?;
    let lit = around.contains_focused(window, cx) && window.last_input_was_keyboard();
    Some((around, lit))
}

/// The id of the thing that the user drags now, which the tiles of `id` share.
fn dragged(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Option<SharedString>> {
    let dragged = window.use_keyed_state((id.clone(), "dragged"), cx, |_, _| None);
    if !cx.has_active_drag() {
        // the next drag of another thing must not fade this tile
        dragged.update(cx, |dragged, _| *dragged = None);
    }
    dragged
}

impl RenderOnce for FileTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id.clone();
        let own = focus(id.clone(), window, cx);
        let dragged = dragged(&id, window, cx);
        let press = self.open.clone().map(|open| {
            let file = self.file.clone();
            Rc::new(move |_: Modifiers, window: &mut Window, cx: &mut App| open(&file, window, cx)) as Press
        });
        let opens = press.is_some();
        let place = Place {
            picture: None,
            ringed: own.visible && opens,
            stops: true,
            grip: None,
            dragged,
            press,
        };
        let handle = own.handle.tab_stop(true);
        window
            .with_id(id, |window| self.draw(place, &t, window, cx))
            .w_full()
            .when(opens, |el| el.track_focus(&handle))
    }
}

type Selects = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;
type Picture<T> = Rc<dyn Fn(&T) -> Option<ImageSource>>;

/// The files of a folder as tiles, in the order that the app gives ([`order_files`](super::order_files)). A row has as
/// many tiles as the container has room for. A press on a tile opens it, and the checkbox in its corner selects it, as
/// in a [`FileList`](super::FileList).
///
/// Only the tiles in view are drawn. The grid scrolls in a container with a set height, and without one it is as tall
/// as its tiles.
#[derive(IntoElement)]
pub struct FileGrid<T: Filed = FileEntry> {
    id: ElementId,
    label: SharedString,
    entries: Rc<Vec<T>>,
    selected: Vec<SharedString>,
    select: Option<Selects>,
    active: Option<SharedString>,
    open: Option<Change<T>>,
    thumbnail: Option<Picture<T>>,
    tile: Pixels,
    drag_kind: Option<SharedString>,
    named: Option<Rc<dyn Fn(&T) -> SharedString>>,
    empty: Option<SharedString>,
}

impl<T: Filed> FileGrid<T> {
    /// `label` tells what the files are, such as the name of their folder.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, entries: impl Into<Rc<Vec<T>>>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            entries: entries.into(),
            selected: Vec::new(),
            select: None,
            active: None,
            open: None,
            thumbnail: None,
            tile: px(TILE),
            drag_kind: None,
            named: None,
            empty: None,
        }
    }

    pub fn selected<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.selected = ids.into_iter().map(Into::into).collect();
        self
    }

    /// Adds a checkbox to each tile. Without it, the grid has no selection.
    pub fn on_select(mut self, select: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// The file that is open now, as in a preview beside the grid.
    pub fn active(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.active = id.into();
        self
    }

    pub fn on_open(mut self, open: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// The picture of a file, in place of the icon of its kind. The grid asks only for the tiles that it draws, so only
    /// their pictures load.
    pub fn thumbnail(mut self, picture: impl Fn(&T) -> Option<ImageSource> + 'static) -> Self {
        self.thumbnail = Some(Rc::new(picture));
        self
    }

    /// The minimum width of a tile. Below it, a row shows one tile fewer. The default is 152.
    pub fn min_tile(mut self, width: impl Into<Pixels>) -> Self {
        self.tile = width.into().max(px(1.0));
        self
    }

    /// Lets the user drag a file to another place, as a [`DragData`] of this kind. On the keyboard, Tab goes from the
    /// tiles to the grip of the current one.
    pub fn drag_kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.drag_kind = Some(kind.into());
        self
    }

    /// The name of a file while the user drags it. The default is the name of the file.
    pub fn named(mut self, name: impl Fn(&T) -> SharedString + 'static) -> Self {
        self.named = Some(Rc::new(name));
        self
    }

    /// The text when there are no files.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }
}

#[derive(Default)]
struct Held {
    /// The tile that the keys are on: its place and its id.
    current: Option<(usize, SharedString)>,
    /// The last tile that the user selected or cleared.
    anchor: Option<SharedString>,
    /// The tile to scroll to, once.
    reveal: Option<usize>,
}

/// The place of `id`, which is often `near`.
fn place<T: Filed>(entries: &[T], id: &SharedString, near: usize) -> Option<usize> {
    let is = |entry: &T| entry.file().id == *id;
    match entries.get(near).is_some_and(is) {
        true => Some(near),
        false => entries.iter().position(is),
    }
}

/// The selection after a press on the checkbox of the file at `at`. With `from`, the files between the two are added
/// also.
fn turned<T: Filed>(entries: &[T], selected: &[SharedString], at: usize, from: Option<usize>) -> Vec<SharedString> {
    let run = from.map_or(at..=at, |from| from.min(at)..=from.max(at));
    let of: Vec<&SharedString> = entries[run].iter().map(|entry| &entry.file().id).collect();
    let add = from.is_some() || !selected.contains(of[0]);
    let these: HashSet<&SharedString> = of.iter().copied().collect();
    let rest = selected.iter().filter(|id| !these.contains(id));
    let of = of.into_iter().filter(|_| add);
    rest.chain(of).cloned().collect()
}

/// What a press and a key do, the same from both.
struct Acts<T: Filed> {
    entries: Rc<Vec<T>>,
    selected: Vec<SharedString>,
    select: Option<Selects>,
    open: Option<Change<T>>,
    held: Entity<Held>,
}

impl<T: Filed> Acts<T> {
    fn go(&self, at: usize, reveal: bool, cx: &mut App) {
        let id = self.entries[at].file().id.clone();
        self.held.update(cx, |held, cx| {
            held.current = Some((at, id));
            if reveal {
                held.reveal = Some(at);
            }
            cx.notify();
        });
    }

    fn toggle(&self, at: usize, range: bool, window: &mut Window, cx: &mut App) {
        let Some(select) = &self.select else {
            return;
        };
        let anchor = self.held.read(cx).anchor.clone().filter(|_| range);
        let from = anchor.and_then(|anchor| place(&self.entries, &anchor, at));
        let next = turned(&self.entries, &self.selected, at, from);
        let id = self.entries[at].file().id.clone();
        self.held.update(cx, |held, _| held.anchor = Some(id));
        self.go(at, false, cx);
        select(&next, window, cx);
    }

    fn press(&self, at: usize, held: Modifiers, window: &mut Window, cx: &mut App) {
        self.go(at, false, cx);
        if self.select.is_some() && (held.shift || held.secondary(cx)) {
            self.toggle(at, held.shift, window, cx);
        } else if let Some(open) = &self.open {
            open(&self.entries[at], window, cx);
        }
    }

    /// Answers whether the key does something here. `page` is the tiles in a view, and `columns` those in a row.
    fn key(
        &self,
        event: &KeyDownEvent,
        at: usize,
        (columns, page): (usize, usize),
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let held = event.keystroke.modifiers;
        if held.platform || held.control || held.alt {
            return false;
        }
        let count = self.entries.len();
        match event.keystroke.key.as_str() {
            "space" if self.select.is_some() => self.toggle(at, held.shift, window, cx),
            "enter" | "space" => match &self.open {
                Some(open) => open(&self.entries[at], window, cx),
                None => return false,
            },
            "pageup" => self.go(at.saturating_sub(page), true, cx),
            "pagedown" => self.go((at + page).min(count - 1), true, cx),
            key => match stepped(key, at, count, columns) {
                Some(next) => self.go(next, true, cx),
                None => return false,
            },
        }
        true
    }
}

impl<T: Filed> RenderOnce for FileGrid<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        // the grip with the focus can scroll away, or its file can go
        keep_focus(self.id.clone(), &own.handle, &own.handle, window, cx);
        let count = self.entries.len();
        if count == 0 {
            let words = self.empty.unwrap_or_else(|| word(cx, "fileList.empty"));
            return div()
                .id(self.id)
                .track_focus(&own.handle)
                .py(t.px(12.0))
                .text_role(&t, TextRole::Sm)
                .text_color(t.color("muted-foreground"))
                .child(words)
                .into_any_element();
        }
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let width = width.unwrap_or(self.tile);
        let gap = t.px(GAP);
        let columns = columns_in(width, self.tile, gap);
        let across = (width - gap * (columns - 1) as f32) / columns as f32;
        let picture = picture_height(across);
        let tall = picture + below(&t) + gap;
        let lines = count.div_ceil(columns);

        let held = window.use_keyed_state((self.id.clone(), "held"), cx, |_, _| Held::default());
        let current = match &held.read(cx).current {
            // a file that went away leaves its place to the next one
            Some((at, id)) => place(&self.entries, id, *at).unwrap_or(*at).min(count - 1),
            None => self
                .active
                .as_ref()
                .and_then(|id| place(&self.entries, id, 0))
                .unwrap_or(0),
        };
        let reveal = held.update(cx, |held, _| {
            if held.current.as_ref().is_none_or(|(at, _)| *at != current) {
                held.current = Some((current, self.entries[current].file().id.clone()));
            }
            held.reveal.take()
        });
        let dragged = dragged(&self.id, window, cx);
        let grip = focus((self.id.clone(), "grip"), window, cx).handle;

        let area = scroll_state((self.id.clone(), "tiles"), window, cx);
        // the page scrolls when the grid has room for all its tiles
        let page = innermost::<gpui::ScrollHandle>(cx).filter(|_| area.max_offset().y <= px(0.5));
        let scroll = page.unwrap_or_else(|| area.clone());
        let view = scroll.bounds().size.height.min(window.viewport_size().height);
        let in_view = (view / tall).floor().max(1.0) as usize * columns;

        let on: HashSet<SharedString> = self.selected.iter().cloned().collect();
        let acts = Rc::new(Acts {
            entries: self.entries.clone(),
            selected: self.selected,
            select: self.select,
            open: self.open,
            held,
        });
        let keys = {
            let acts = acts.clone();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                if acts.key(event, current, (columns, in_view), window, cx) {
                    cx.stop_propagation();
                }
            }
        };
        let tiles = Tiles {
            id: self.id.clone(),
            on,
            active: self.active,
            thumbnail: self.thumbnail,
            drag_kind: self.drag_kind,
            named: self.named,
            handle: own.handle.clone(),
            focused: own.handle.is_focused(window),
            ringed: own.visible,
            current,
            grip,
            dragged,
            across,
            picture,
            t: t.clone(),
            acts,
        };
        let rows = rows_in_view(RowHeights::Even(lines, tall), move |range, _, window, cx| {
            range
                .map(|nth| {
                    let from = nth * columns;
                    let tiles: Vec<_> = (from..(from + columns).min(count))
                        .map(|nth| tiles.draw(nth, window, cx))
                        .collect();
                    row().items_start().gap(gap).children(tiles).into_any_element()
                })
                .collect()
        })
        .reveal(reveal.map(|nth| nth / columns), &scroll);
        // the last row has no gap below it
        let all = tall * lines as f32 - gap;
        div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .min_h_0()
            .max_h_full()
            .child(ruler)
            .child(
                div()
                    .id((self.id.clone(), "tiles"))
                    .role(Role::Grid)
                    .aria_label(self.label)
                    .track_focus(&own.handle.tab_stop(true))
                    .on_key_down(keys)
                    .min_h_0()
                    .p(px(RING))
                    .m(px(-RING))
                    .overflow_y_scroll()
                    .track_scroll(&area)
                    .child(div().flex_none().h(all).child(rows)),
            )
            .child(scrollbar((self.id, "bar"), &area, &t))
            .into_any_element()
    }
}

/// What the tiles in view are drawn from.
struct Tiles<T: Filed> {
    id: ElementId,
    acts: Rc<Acts<T>>,
    on: HashSet<SharedString>,
    active: Option<SharedString>,
    thumbnail: Option<Picture<T>>,
    drag_kind: Option<SharedString>,
    named: Option<Rc<dyn Fn(&T) -> SharedString>>,
    handle: FocusHandle,
    focused: bool,
    ringed: bool,
    current: usize,
    /// The one grip that Tab reaches, on the current tile.
    grip: FocusHandle,
    dragged: Entity<Option<SharedString>>,
    across: Pixels,
    picture: Pixels,
    t: Rc<Tokens>,
}

impl<T: Filed> Tiles<T> {
    fn draw(&self, nth: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        let entry = &self.acts.entries[nth];
        let file = entry.file().clone();
        let id = ElementId::from(file.id.clone());
        let here = nth == self.current;
        let drag = self.drag_kind.clone().map(|kind| {
            let name = self
                .named
                .as_ref()
                .map_or_else(|| file.name.clone(), |name| name(entry));
            DragData::new(kind, file.id.clone(), name)
                .icon(file.kind.icon())
                .what(file.kind.key())
                .from(&self.id)
        });
        let acts = self.acts.clone();
        let place = Place {
            picture: Some(self.picture),
            ringed: here && self.ringed,
            stops: false,
            grip: here.then(|| self.grip.clone()),
            dragged: self.dragged.clone(),
            press: Some(Rc::new(move |held, window, cx| acts.press(nth, held, window, cx))),
        };
        let mut tile = FileTile::new(id.clone(), file)
            .thumbnail(self.thumbnail.as_ref().and_then(|picture| picture(entry)))
            .selected(self.on.contains(&entry.file().id))
            .selecting(!self.on.is_empty())
            .active(self.active.as_ref() == Some(&entry.file().id))
            .drag(drag);
        if self.acts.select.is_some() {
            let acts = self.acts.clone();
            tile = tile.on_select(move |_, window, cx| acts.toggle(nth, window.modifiers().shift, window, cx));
        }
        if self.acts.open.is_some() {
            // only to draw the tile as one that opens: the press is the grid's
            tile = tile.on_open(|_, _, _| {});
        }
        let handle = self.handle.clone();
        window
            .with_id(id, |window| tile.draw(place, &self.t, window, cx))
            .flex_none()
            .w(self.across)
            .when(here && self.focused, |el| el.aria_active_descendant())
            // the keys stay with the grid after a press on a tile or on its checkbox
            .on_mouse_down(MouseButton::Left, move |_, window, cx| handle.focus(window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileKind;

    #[test]
    fn a_checkbox_turns_one_file_and_a_range_adds_all_of_its_files() {
        let entries: Vec<_> = ["a", "b", "c", "d"]
            .map(|id| FileEntry::new(id, id, FileKind::Text))
            .into();
        let ids = |ids: &[&'static str]| ids.iter().map(|id| SharedString::from(*id)).collect::<Vec<_>>();
        assert_eq!(turned(&entries, &ids(&["d"]), 1, None), ids(&["d", "b"]));
        assert_eq!(turned(&entries, &ids(&["d", "b"]), 1, None), ids(&["d"]));
        assert_eq!(turned(&entries, &ids(&["b"]), 3, Some(1)), ids(&["b", "c", "d"]));
        assert_eq!(
            turned(&entries, &ids(&["away", "c"]), 0, Some(2)),
            ids(&["away", "a", "b", "c"])
        );
    }

    #[test]
    fn the_place_of_a_file_is_found_again_after_it_moves() {
        let entries: Vec<_> = ["a", "b", "c"].map(|id| FileEntry::new(id, id, FileKind::Text)).into();
        assert_eq!(place(&entries, &"b".into(), 1), Some(1));
        assert_eq!(place(&entries, &"c".into(), 0), Some(2));
        assert_eq!(place(&entries, &"gone".into(), 9), None);
    }
}
