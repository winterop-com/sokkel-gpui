//! Asset grid (sokkel-design `parts/asset-grid`): the assets of a project as tiles or as a list.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, FocusHandle, ImageSource, KeyDownEvent, MouseButton, ObjectFit, Pixels,
    Role, SharedString, Stateful, Window, div, img, prelude::*, px,
};

use super::{Cell, Column, DragData, DragGrip, DragPreview, RangePress, RowHeights, Table, range_select, rows_in_view};
use crate::widgets::frame::own_width;
use crate::{
    FileKind, Outline, PaintExt, Segment, Segmented, TextExt, TextRole, Tokens, col, focus, icons, phrase, probe, ring,
    row, scroll_state, scrollbar, tokens, word,
};

const RING: f32 = 4.0;
const GAP: f32 = 6.0;
const TILE: f32 = 88.0;

/// One asset.
#[derive(Clone)]
pub struct Asset {
    pub id: SharedString,
    pub name: SharedString,
    pub kind: FileKind,
    pub picture: Option<ImageSource>,
}

impl Asset {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, kind: FileKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            picture: None,
        }
    }

    pub fn picture(mut self, picture: impl Into<ImageSource>) -> Self {
        self.picture = Some(picture.into());
        self
    }

    /// Its picture, or its kind's icon, in a square `side` across.
    fn mark(&self, side: Pixels, t: &Tokens) -> AnyElement {
        match &self.picture {
            Some(picture) => img(picture.clone())
                .size(side)
                .flex_none()
                .object_fit(ObjectFit::Cover)
                .rounded(t.radius("mini"))
                .into_any_element(),
            None => self.kind.icon().size(side).ink(self.kind.ink(t)).into_any_element(),
        }
    }

    fn drag(&self, from: &ElementId) -> DragData {
        DragData::new("asset", self.id.clone(), self.name.clone())
            .icon(self.kind.icon())
            .what(self.kind.key())
            .from(from)
    }
}

/// One asset's tile.
#[derive(IntoElement)]
pub struct AssetTile {
    asset: Asset,
    selected: bool,
    width: Pixels,
}

impl AssetTile {
    pub fn new(asset: Asset) -> Self {
        Self {
            asset,
            selected: false,
            width: px(TILE),
        }
    }

    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = width.into();
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The tile, for the grid to press and drag.
    fn draw(self, t: &Tokens) -> Div {
        let state = if self.selected { "selected" } else { "rest" };
        let paint = |state: &str, piece: &str| t.paint(&format!("asset-grid.base.{state}.{piece}"));
        let corner = t.radius("control");
        // within the tile's padding and its edge
        let side = self.width - px(10.0);
        let thumb = div()
            .relative()
            .flex_none()
            .size(side)
            .border_1()
            .rounded(corner)
            .paint(paint("rest", "thumb"));
        let thumb = match self.asset.picture {
            Some(picture) => thumb.child(
                img(picture)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded((corner - px(1.0)).max(px(0.0))),
            ),
            None => thumb.child(
                row().size_full().justify_center().child(
                    self.asset
                        .kind
                        .icon()
                        .thin()
                        .size(side / 2.0)
                        .ink(self.asset.kind.ink(t)),
                ),
            ),
        };
        let hover = paint(if self.selected { "selected+hover" } else { "hover" }, "tile");
        col()
            .relative()
            .w(self.width)
            .p(px(4.0))
            .gap(px(4.0))
            .border_1()
            .corner(t, "surface")
            .paint(paint(state, "tile"))
            .hover(|el| el.paint(hover))
            .child(thumb)
            .child(
                div()
                    .truncate()
                    .text_center()
                    .text_role(t, TextRole::Xs)
                    .child(self.asset.name),
            )
    }
}

impl RenderOnce for AssetTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.draw(&tokens(window, cx))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AssetView {
    #[default]
    Grid,
    List,
}

type Selects = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;
type Views = Rc<dyn Fn(&AssetView, &mut Window, &mut App)>;
type Opens = Rc<dyn Fn(&Asset, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct AssetGrid {
    id: ElementId,
    label: SharedString,
    assets: Rc<Vec<Asset>>,
    selected: Option<Vec<SharedString>>,
    first_selected: Vec<SharedString>,
    select: Option<Selects>,
    view: Option<AssetView>,
    first_view: AssetView,
    switchable: bool,
    view_change: Option<Views>,
    tile: Pixels,
    open: Option<Opens>,
    draggable: bool,
    toolbar: Option<AnyElement>,
    empty: Option<SharedString>,
}

impl AssetGrid {
    /// `label` tells what the assets are, such as the name of their folder.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, assets: impl Into<Rc<Vec<Asset>>>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            assets: assets.into(),
            selected: None,
            first_selected: Vec::new(),
            select: None,
            view: None,
            first_view: AssetView::default(),
            switchable: false,
            view_change: None,
            tile: px(TILE),
            open: None,
            draggable: false,
            toolbar: None,
            empty: None,
        }
    }

    /// The selected assets, when the app controls them. Use it together with [`Self::on_select`].
    pub fn selected<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.selected = Some(ids.into_iter().map(Into::into).collect());
        self
    }

    /// The assets that are selected at the start.
    pub fn default_selected<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.first_selected = ids.into_iter().map(Into::into).collect();
        self
    }

    /// Called with the selected ids, in the order on the screen.
    pub fn on_select(mut self, select: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// Tiles or a list, when the app controls the view. Use it together with [`Self::on_view_change`].
    pub fn view(mut self, view: AssetView) -> Self {
        self.view = Some(view);
        self
    }

    /// The view at the start. The user changes it with a switch in the bar.
    pub fn default_view(mut self, view: AssetView) -> Self {
        self.first_view = view;
        self.switchable = true;
        self
    }

    pub fn on_view_change(mut self, change: impl Fn(&AssetView, &mut Window, &mut App) + 'static) -> Self {
        self.view_change = Some(Rc::new(change));
        self.switchable = true;
        self
    }

    /// The minimum width of a tile. Below it, a row shows one tile fewer. The default is 88.
    pub fn tile_size(mut self, width: impl Into<Pixels>) -> Self {
        self.tile = width.into().max(px(1.0));
        self
    }

    /// Opens an asset on a double click or Enter. In the list, a press on the row opens it.
    pub fn on_open(mut self, open: impl Fn(&Asset, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Lets the user drag an asset to another place, as a [`DragData`] of the kind `asset`.
    pub fn draggable(mut self) -> Self {
        self.draggable = true;
        self
    }

    /// The app's tools at the start of the bar.
    pub fn toolbar(mut self, tools: impl IntoElement) -> Self {
        self.toolbar = Some(tools.into_any_element());
        self
    }

    /// The text when there are no assets, in place of the default words.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }
}

struct Held {
    chosen: Vec<SharedString>,
    view: AssetView,
    current: Option<SharedString>,
    anchor: Option<SharedString>,
    dragged: Option<SharedString>,
    /// The tile to scroll to, once.
    reveal: Option<usize>,
}

/// The tile a key moves to from the one at `at` of `count`, `columns` to a row.
pub(super) fn stepped(key: &str, at: usize, count: usize, columns: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match key {
        "left" => at.saturating_sub(1),
        "right" => (at + 1).min(last),
        "up" => at.checked_sub(columns).unwrap_or(at),
        "down" if at + columns <= last => at + columns,
        "down" => at,
        "home" => 0,
        "end" => last,
        _ => return None,
    })
}

/// The tiles that a row has room for, at least `tile` wide and `gap` apart.
pub(super) fn columns_in(width: Pixels, tile: Pixels, gap: Pixels) -> usize {
    (((width + gap) / (tile + gap)).floor() as usize).max(1)
}

/// What a press or a key does to the choice, the same from both.
#[derive(Clone)]
struct Choose {
    held: Entity<Held>,
    order: Rc<Vec<SharedString>>,
    chosen: Vec<SharedString>,
    told: Option<Selects>,
}

/// The choice in the order shown, whatever order it was made in; after them the assets chosen that
/// are not shown now, as the app filters them.
fn in_order(shown: &[SharedString], chosen: Vec<SharedString>) -> Vec<SharedString> {
    let here: HashSet<&SharedString> = shown.iter().collect();
    let (seen, away): (HashSet<_>, Vec<_>) = {
        let (seen, away): (Vec<_>, Vec<_>) = chosen.into_iter().partition(|id| here.contains(id));
        (seen.into_iter().collect(), away)
    };
    shown
        .iter()
        .filter(|id| seen.contains(*id))
        .cloned()
        .chain(away)
        .collect()
}

impl Choose {
    fn press(&self, id: &SharedString, press: RangePress, window: &mut Window, cx: &mut App) {
        let anchor = self.held.read(cx).anchor.clone();
        let (next, anchor) = range_select(&self.order, &self.chosen, anchor.as_ref(), id, press);
        self.held.update(cx, |held, _| {
            held.anchor = Some(anchor);
            held.current = Some(id.clone());
        });
        self.set(next, window, cx);
    }

    fn set(&self, next: Vec<SharedString>, window: &mut Window, cx: &mut App) {
        let next = in_order(&self.order, next);
        self.held.update(cx, |held, cx| {
            held.chosen = next.clone();
            cx.notify();
        });
        if let Some(told) = self.told.as_ref().filter(|_| next != self.chosen) {
            told(&next, window, cx);
        }
    }
}

impl RenderOnce for AssetGrid {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (first, first_view) = (std::mem::take(&mut self.first_selected), self.first_view);
        let held = window.use_keyed_state((self.id.clone(), "held"), cx, |_, _| Held {
            chosen: first,
            view: first_view,
            current: None,
            anchor: None,
            dragged: None,
            reveal: None,
        });
        let view = self.view.unwrap_or(held.read(cx).view);
        let choose = Choose {
            order: Rc::new(self.assets.iter().map(|asset| asset.id.clone()).collect()),
            chosen: self.selected.clone().unwrap_or_else(|| held.read(cx).chosen.clone()),
            told: self.select.clone(),
            held: held.clone(),
        };

        let toolbar = self.toolbar.take();
        let bar = (self.switchable || toolbar.is_some()).then(|| {
            let switch = self.switchable.then(|| {
                let ways = [
                    Segment::icon_alone("grid", icons::LAYOUT_GRID, word(cx, "assetGrid.grid")),
                    Segment::icon_alone("list", icons::LIST, word(cx, "assetGrid.list")),
                ];
                let (held, change) = (held.clone(), self.view_change.clone());
                let shown = if view == AssetView::List { "list" } else { "grid" };
                Segmented::new((self.id.clone(), "view"), word(cx, "assetGrid.view"), ways)
                    .value(SharedString::from(shown))
                    .on_change(move |way, window, cx| {
                        let view = if way.as_ref() == "list" {
                            AssetView::List
                        } else {
                            AssetView::Grid
                        };
                        held.update(cx, |held, cx| {
                            held.view = view;
                            cx.notify();
                        });
                        if let Some(change) = &change {
                            change(&view, window, cx);
                        }
                    })
            });
            row()
                .flex_none()
                .flex_wrap()
                .gap(px(GAP))
                .pb(px(6.0))
                .child(row().flex_1().min_w_0().flex_wrap().gap(px(GAP)).children(toolbar))
                .children(switch)
        });
        let body = if self.assets.is_empty() {
            let words = self.empty.clone().unwrap_or_else(|| word(cx, "assetGrid.empty"));
            div()
                .px(px(12.0))
                .py(px(32.0))
                .text_center()
                .text_role(&t, TextRole::Body)
                .text_color(t.color("muted-foreground"))
                .child(words)
                .into_any_element()
        } else if view == AssetView::List {
            self.list(&choose, cx).into_any_element()
        } else {
            self.grid(&choose, &t, window, cx).into_any_element()
        };
        col()
            .id(self.id)
            .size_full()
            .min_w_0()
            .min_h_0()
            .children(bar)
            .child(body)
    }
}

impl AssetGrid {
    fn list(&self, choose: &Choose, cx: &App) -> Table<Asset> {
        let columns = [
            Column::drawn("name", word(cx, "assetGrid.name"), |asset: &Asset, window, cx| {
                let t = tokens(window, cx);
                let name = div().min_w_0().truncate().child(asset.name.clone());
                Cell::element(row().min_w_0().gap(px(8.0)).child(asset.mark(px(16.0), &t)).child(name))
            }),
            Column::new("kind", word(cx, "assetGrid.kind"), {
                let words: Vec<_> = self
                    .assets
                    .iter()
                    .map(|asset| (asset.kind, word(cx, &format!("assetGrid.kinds.{}", asset.kind.key()))))
                    .collect();
                move |asset: &Asset| {
                    let said = words.iter().find(|(kind, _)| *kind == asset.kind);
                    Cell::text(said.map(|(_, word)| word.clone()).unwrap_or_default()).muted()
                }
            }),
        ];
        let id = (self.id.clone(), "list");
        let set = choose.clone();
        let table = Table::new(
            id,
            self.label.clone(),
            self.assets.clone(),
            |asset| asset.id.clone(),
            columns,
        )
        .named(|asset| asset.name.clone())
        .list()
        .stack_below(px(320.0))
        .selectable()
        .selected(choose.chosen.clone())
        .on_select(move |ids, window, cx| set.set(ids.to_vec(), window, cx));
        let table = if self.draggable {
            table.drag_kind("asset")
        } else {
            table
        };
        match self.open.clone() {
            Some(open) => table.on_open(move |asset, window, cx| open(asset, window, cx)),
            None => table,
        }
    }

    fn grid(&self, choose: &Choose, t: &Rc<Tokens>, window: &mut Window, cx: &mut App) -> Div {
        let (width, ruler) = own_width((self.id.clone(), "grid"), window, cx);
        let width = width.unwrap_or(self.tile);
        let columns = columns_in(width, self.tile, px(GAP));
        let across = (width - px(GAP) * (columns - 1) as f32) / columns as f32;
        let own = focus((self.id.clone(), "tiles"), window, cx);
        let scroll = scroll_state((self.id.clone(), "tiles"), window, cx);
        if !cx.has_active_drag() {
            // or the next drag of anything would fade the tile last dragged
            choose.held.update(cx, |held, _| held.dragged = None);
        }
        let state = choose.held.read(cx);
        let count = self.assets.len();
        let place = |id: &SharedString| self.assets.iter().position(|asset| asset.id == *id);
        let current = state.current.as_ref().and_then(place);
        let current = current.or_else(|| choose.chosen.first().and_then(place)).unwrap_or(0);
        let dragged = state.dragged.clone();

        let tiles = Tiles {
            id: self.id.clone(),
            assets: self.assets.clone(),
            on: choose.chosen.iter().cloned().collect(),
            choose: choose.clone(),
            open: self.open.clone(),
            draggable: self.draggable,
            handle: own.handle.clone(),
            grip: focus((self.id.clone(), "grip"), window, cx).handle,
            current,
            ringed: own.visible,
            dragged,
            across,
            t: t.clone(),
        };
        // a tile is its thumb, square within its padding and edge, over a line of words
        let tall = across + px(4.0 + t.role(TextRole::Xs).line_height + GAP);
        let lines = count.div_ceil(columns);
        let all = tall * lines as f32 - px(GAP);
        let rows = RowHeights::Even(lines, tall);
        let reveal = choose
            .held
            .update(cx, |held, _| held.reveal.take())
            .map(|nth| nth / columns);
        let rows = rows_in_view(rows, move |range, _, _, cx| {
            range
                .map(|nth| {
                    let from = nth * columns;
                    let tiles = (from..(from + columns).min(count)).map(|nth| tiles.draw(nth, cx));
                    row().items_start().gap(px(GAP)).children(tiles).into_any_element()
                })
                .collect()
        })
        .reveal(reveal, &scroll);
        let keys = {
            let (assets, choose, open) = (self.assets.clone(), choose.clone(), self.open.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let keys = event.keystroke.modifiers;
                let press = RangePress::held(keys, cx);
                let asset = &assets[current];
                match event.keystroke.key.as_str() {
                    "enter" => match &open {
                        Some(open) => open(asset, window, cx),
                        None => return,
                    },
                    "space" => {
                        let toggle = RangePress {
                            toggle: true,
                            range: false,
                        };
                        choose.press(&asset.id, toggle, window, cx);
                    }
                    "a" if press.toggle => choose.set(choose.order.to_vec(), window, cx),
                    key if !press.toggle => {
                        let Some(next) = stepped(key, current, count, columns) else {
                            return;
                        };
                        let id = &assets[next].id;
                        if press.range {
                            // the run is counted from the tile it began on
                            choose.held.update(cx, |held, _| {
                                held.anchor.get_or_insert_with(|| asset.id.clone());
                            });
                            choose.press(id, press, window, cx);
                        } else {
                            choose.held.update(cx, |held, cx| {
                                held.current = Some(id.clone());
                                cx.notify();
                            });
                        }
                        choose.held.update(cx, |held, cx| {
                            held.reveal = Some(next);
                            cx.notify();
                        });
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(ruler)
            .child(
                div()
                    .id((self.id.clone(), "tiles"))
                    .role(Role::ListBox)
                    .aria_label(self.label.clone())
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .on_key_down(keys)
                    .min_h_0()
                    // room for the focus ring, which stands outside a tile
                    .p(px(RING))
                    .m(px(-RING))
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    // the last row leaves no gap under it
                    .child(div().flex_none().h(all).child(rows)),
            )
            .child(scrollbar((self.id.clone(), "bar"), &scroll, t))
    }
}

/// What the tiles in view are drawn from.
struct Tiles {
    id: ElementId,
    assets: Rc<Vec<Asset>>,
    choose: Choose,
    on: HashSet<SharedString>,
    open: Option<Opens>,
    draggable: bool,
    handle: FocusHandle,
    /// The one grip Tab reaches, on the tile the keys are on.
    grip: FocusHandle,
    current: usize,
    ringed: bool,
    dragged: Option<SharedString>,
    across: Pixels,
    t: Rc<Tokens>,
}

impl Tiles {
    fn draw(&self, nth: usize, cx: &App) -> Stateful<Div> {
        let (t, asset) = (&self.t, &self.assets[nth]);
        let ringed = self.ringed && self.current == nth;
        let away = self.dragged.as_ref() == Some(&asset.id);
        let on = self.on.contains(&asset.id);
        let outline = t.paint("asset-grid.base.focus.tile").ring.filter(|_| ringed);
        let group = SharedString::from(format!("asset/{}", asset.id));
        let (id, picked, open, choose) = (asset.id.clone(), asset.clone(), self.open.clone(), self.choose.clone());
        let handle = self.handle.clone();
        let held = choose.held.clone();
        let grip = self.draggable.then(|| {
            let name = phrase(cx, "assetGrid.drag", &[("name", (&asset.name).into())]);
            let lifted = held.clone();
            let grip = DragGrip::new(("grip", nth), name, asset.drag(&self.id))
                .ground(t.color_at("card", 0.9))
                .on_lift(move |data, _, cx| lifted.update(cx, |held, _| held.dragged = Some(data.id.clone())));
            // Tab goes on from the tiles to the grip of the one the keys are on
            let grip = match self.current == nth {
                true => grip.focus(self.grip.clone()),
                false => grip.tab_stop(false),
            };
            let grip = if ringed { grip } else { grip.on_hover(group.clone()) };
            div().absolute().top(px(6.0)).right(px(6.0)).child(grip)
        });
        AssetTile::new(asset.clone())
            .selected(on)
            .width(self.across)
            .draw(t)
            .id(("tile", nth))
            .group(group)
            .role(Role::ListBoxOption)
            .aria_label(asset.name.clone())
            .aria_selected(on)
            .aria_position_in_set(nth + 1)
            .aria_size_of_set(self.assets.len())
            .cursor_pointer()
            .when(away, |el| el.opacity(0.4))
            .child(probe(asset.name.clone()))
            .children(grip)
            .when_some(outline, |el, (color, width)| {
                let edge = Outline {
                    color,
                    width,
                    offset: px(0.0),
                };
                el.child(ring(edge, t.radius("surface"), px(1.0)))
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| handle.focus(window, cx))
            .on_click(move |event, window, cx| {
                if event.click_count() == 2 {
                    if let Some(open) = &open {
                        open(&picked, window, cx);
                    }
                    return;
                }
                let press = RangePress::held(event.modifiers(), cx);
                choose.press(&id, press, window, cx);
            })
            .when(self.draggable, |el| {
                el.on_drag(asset.drag(&self.id), move |data, offset, window, cx| {
                    let id = data.id.clone();
                    held.update(cx, |held, _| held.dragged = Some(id));
                    DragPreview::new(data, offset, window, cx)
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_move_over_the_rows() {
        assert_eq!(stepped("right", 3, 5, 3), Some(4));
        assert_eq!(stepped("right", 4, 5, 3), Some(4));
        assert_eq!(stepped("down", 1, 5, 3), Some(4));
        assert_eq!(stepped("down", 2, 5, 3), Some(2), "nothing under it");
        assert_eq!(stepped("up", 1, 5, 3), Some(1));
        assert_eq!(stepped("end", 1, 5, 3), Some(4));
        assert_eq!(stepped("a", 1, 5, 3), None);
        assert_eq!(stepped("right", 0, 0, 3), None);
    }

    #[test]
    fn a_choice_keeps_what_the_app_filters_away() {
        let ids = |ids: &[&'static str]| ids.iter().map(|id| SharedString::from(*id)).collect::<Vec<_>>();
        assert_eq!(
            in_order(&ids(&["a", "b", "c"]), ids(&["z", "c", "a"])),
            ids(&["a", "c", "z"])
        );
    }

    #[test]
    fn tiles_share_the_row() {
        assert_eq!(columns_in(px(370.0), px(88.0), px(GAP)), 4);
        assert_eq!(columns_in(px(369.0), px(88.0), px(GAP)), 3);
        assert_eq!(columns_in(px(40.0), px(88.0), px(GAP)), 1);
    }
}
