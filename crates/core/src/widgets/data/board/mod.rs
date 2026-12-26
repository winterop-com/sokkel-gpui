//! Board (sokkel-design `parts/board`): work items as cards in columns, or in a grid with lanes. The user moves the
//! cards by dragging, or from the keyboard with their grips.

mod card;
mod places;

pub use card::BoardCard;
pub(super) use card::label_chip;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, CursorStyle, Div, DragMoveEvent, ElementId, Entity, FocusHandle, Hsla, KeyDownEvent,
    MouseButton, Pixels, Point, Role, ScrollHandle, SharedString, Stateful, Window, canvas, div, prelude::*, px,
};

use super::pieces::grip;
use super::{DragData, DragPreview};
use crate::numbers::number;
use crate::parts::keep_focus;
use crate::widgets::surface::{Glide, bring_into_view};
use crate::{
    Day, Focus, Icon, Moved, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, col, icons, phrase, ring, row,
    scroll_state, scrollbar, scrollbar_across, spoken, tokens, word,
};
use places::{BoardSpot, Way, ZonePlace, column_lands, landing, steer};

const GAP: Pixels = px(12.0);

/// The place of a card: its column, its lane on a board with lanes, and its position among the other cards there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardPlace {
    pub column: SharedString,
    pub lane: Option<SharedString>,
    pub index: usize,
}

/// The move of a card from one place to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardMove {
    pub id: SharedString,
    pub from: BoardPlace,
    pub to: BoardPlace,
    /// The card that will be directly after it, or `None` at the end.
    pub before: Option<SharedString>,
}

/// One column: its head, its cards, and an optional foot. On a board with lanes, a column is only the head.
pub struct BoardColumn {
    id: SharedString,
    title: SharedString,
    icon: Option<Icon>,
    ink: Option<Hsla>,
    count: Option<usize>,
    limit: Option<usize>,
    empty: Option<SharedString>,
    actions: Option<AnyElement>,
    foot: Option<AnyElement>,
    locked: bool,
    cards: Vec<BoardCard>,
}

impl BoardColumn {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            ink: None,
            count: None,
            limit: None,
            empty: None,
            actions: None,
            foot: None,
            locked: false,
            cards: Vec::new(),
        }
    }

    pub fn cards(mut self, cards: impl IntoIterator<Item = BoardCard>) -> Self {
        self.cards = cards.into_iter().collect();
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The color of the icon, such as the color of the state of the column's cards.
    pub fn icon_ink(mut self, ink: Hsla) -> Self {
        self.ink = Some(ink);
        self
    }

    /// The number of cards, if it is not the number of cards that show.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// The maximum number of cards that the column must have. The count shows a warning above it.
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    /// The text of a column without cards.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }

    /// Small controls at the end of the head.
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }

    /// Content below the cards, such as an "Add item" button.
    pub fn foot(mut self, foot: impl IntoElement) -> Self {
        self.foot = Some(foot.into_any_element());
        self
    }

    /// Locks the column and its cards. No card can leave it or drop in it, and no column can move across it.
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }
}

type Fold = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A lane across the board: its head, and one cell for each column.
pub struct BoardLane {
    id: SharedString,
    title: SharedString,
    count: Option<usize>,
    collapsed: bool,
    fold: Option<Fold>,
    cells: Vec<(SharedString, Vec<BoardCard>)>,
}

impl BoardLane {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            count: None,
            collapsed: false,
            fold: None,
            cells: Vec::new(),
        }
    }

    /// The cards of the lane in one column. A column without cards is an empty cell.
    pub fn cell(mut self, column: impl Into<SharedString>, cards: impl IntoIterator<Item = BoardCard>) -> Self {
        self.cells.push((column.into(), cards.into_iter().collect()));
        self
    }

    /// The number of cards, if it is not the number of the given cards.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// Called when the user presses the fold button, with true to fold the lane.
    pub fn on_collapsed_change(mut self, fold: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.fold = Some(Rc::new(fold));
        self
    }
}

/// How the columns use the height of the board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoardAlign {
    /// As high as the board.
    #[default]
    Stretch,
    /// Each only as high as its cards.
    Start,
}

type Moves = Rc<dyn Fn(&BoardMove, &mut Window, &mut App)>;
type Takes = Rc<dyn Fn(&BoardMove) -> bool>;
type ColumnMoves = Rc<dyn Fn(&Moved, &mut Window, &mut App)>;

/// Cards in columns. The board fills its container and scrolls inside it.
#[derive(IntoElement)]
pub struct Board {
    id: ElementId,
    columns: Vec<BoardColumn>,
    lanes: Option<Vec<BoardLane>>,
    width: Pixels,
    align: BoardAlign,
    today: Option<Day>,
    on_move: Option<Moves>,
    can_drop: Option<Takes>,
    on_column_move: Option<ColumnMoves>,
}

impl Board {
    pub fn new(id: impl Into<ElementId>, columns: impl IntoIterator<Item = BoardColumn>) -> Self {
        Self {
            id: id.into(),
            columns: columns.into_iter().collect(),
            lanes: None,
            width: px(288.0),
            align: BoardAlign::default(),
            today: None,
            on_move: None,
            can_drop: None,
            on_column_move: None,
        }
    }

    /// Shows the board as the heads of the columns above lanes. The lanes then contain the cards.
    pub fn lanes(mut self, lanes: impl IntoIterator<Item = BoardLane>) -> Self {
        self.lanes = Some(lanes.into_iter().collect());
        self
    }

    pub fn column_width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = width.into();
        self
    }

    pub fn align(mut self, align: BoardAlign) -> Self {
        self.align = align;
        self
    }

    /// The current day for the due dates. The default is the day of the clock.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    /// Lets the user move cards. The board does not keep an order itself, so the app must move the card.
    pub fn on_move(mut self, moved: impl Fn(&BoardMove, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(moved));
        self
    }

    /// Whether a move of a card is possible. Without it, every move is possible, except into or out of a locked place.
    pub fn can_drop(mut self, takes: impl Fn(&BoardMove) -> bool + 'static) -> Self {
        self.can_drop = Some(Rc::new(takes));
        self
    }

    /// Lets the user move columns.
    pub fn on_column_move(mut self, moved: impl Fn(&Moved, &mut Window, &mut App) + 'static) -> Self {
        self.on_column_move = Some(Rc::new(moved));
        self
    }
}

/// Where everything was last drawn.
#[derive(Default)]
struct Seen {
    zones: HashMap<BoardSpot, Bounds<Pixels>>,
    cards: HashMap<SharedString, Bounds<Pixels>>,
}

/// What is being carried, and where it would land.
#[derive(Clone, Debug, PartialEq)]
enum Load {
    Card {
        id: SharedString,
        from: (BoardSpot, usize),
        to: Option<(BoardSpot, usize)>,
    },
    Column {
        id: SharedString,
        from: usize,
        to: usize,
    },
}

struct BoardState {
    load: Option<Load>,
    /// Carried by the arrows, from its grip.
    by_keys: bool,
    /// What the last step said.
    said: SharedString,
    /// A card's focus, or its grip's: kept here so it follows the card from zone to zone.
    focuses: HashMap<(SharedString, bool), FocusHandle>,
    /// The board's own focus, for the keys during a drag and when a focused card goes.
    home: FocusHandle,
    /// When it last scrolled under a carried card.
    glide: Glide,
}

impl BoardState {
    fn new(cx: &mut App) -> Self {
        Self {
            load: None,
            by_keys: false,
            said: SharedString::default(),
            focuses: HashMap::new(),
            home: cx.focus_handle(),
            glide: Glide::default(),
        }
    }
}

struct ZonePlan {
    spot: BoardSpot,
    name: SharedString,
    locked: bool,
    cards: Vec<(SharedString, SharedString)>,
    scroll: Option<ScrollHandle>,
}

/// A drag of this library's boards: which board, and nothing an app reads.
#[derive(Clone)]
struct BoardDrag(ElementId);

/// The board as it is drawn now, which its listeners hold.
struct Plan {
    id: ElementId,
    state: Entity<BoardState>,
    seen: Rc<RefCell<Seen>>,
    zones: Vec<ZonePlan>,
    columns: Vec<(SharedString, SharedString, bool)>,
    scroll: ScrollHandle,
    width: Pixels,
    today: Day,
    on_move: Option<Moves>,
    can_drop: Option<Takes>,
    on_column_move: Option<ColumnMoves>,
}

impl Plan {
    fn focus_of(&self, id: &SharedString, grip: bool, cx: &mut App) -> FocusHandle {
        self.state.update(cx, |state, cx| {
            let key = (id.clone(), grip);
            state.focuses.entry(key).or_insert_with(|| cx.focus_handle()).clone()
        })
    }

    /// Where a card stands now.
    fn place_of(&self, card: &SharedString) -> Option<(BoardSpot, usize)> {
        self.zones.iter().find_map(|zone| {
            let index = zone.cards.iter().position(|(id, _)| id == card)?;
            Some((zone.spot.clone(), index))
        })
    }

    fn step_of(&self, card: &SharedString, from: &(BoardSpot, usize), to: &(BoardSpot, usize)) -> BoardMove {
        let place = |(spot, index): &(BoardSpot, usize)| BoardPlace {
            column: spot.column.clone(),
            lane: spot.lane.clone(),
            index: *index,
        };
        let zone = self.zones.iter().find(|zone| zone.spot == to.0);
        let mut others = zone.iter().flat_map(|zone| &zone.cards).filter(|(id, _)| id != card);
        BoardMove {
            id: card.clone(),
            from: place(from),
            to: place(to),
            before: others.nth(to.1).map(|(id, _)| id.clone()),
        }
    }

    /// Whether the app lets `card` move there; back where it was it always may.
    fn takes(&self, card: &SharedString, from: &(BoardSpot, usize), spot: &BoardSpot, index: usize) -> bool {
        let to = (spot.clone(), index);
        let Some(takes) = self.can_drop.as_ref().filter(|_| to != *from) else {
            return true;
        };
        takes(&self.step_of(card, from, &to))
    }

    /// The zones as they were last drawn.
    fn places(&self) -> Vec<ZonePlace> {
        let seen = self.seen.borrow();
        self.zones
            .iter()
            .filter_map(|zone| {
                Some(ZonePlace {
                    spot: zone.spot.clone(),
                    open: !zone.locked,
                    bounds: *seen.zones.get(&zone.spot)?,
                    cards: zone
                        .cards
                        .iter()
                        .filter_map(|(id, _)| Some((id.clone(), *seen.cards.get(id)?)))
                        .collect(),
                })
            })
            .collect()
    }

    fn update(&self, cx: &mut App, change: impl FnOnce(&mut BoardState)) {
        self.state.update(cx, |state, cx| {
            change(state);
            cx.notify();
        });
    }

    fn pick(&self, id: &SharedString, column: bool, by_keys: bool, cx: &mut App) {
        let (load, name) = if column {
            let Some(from) = self.columns.iter().position(|(own, ..)| own == id) else {
                return;
            };
            let load = Load::Column {
                id: id.clone(),
                from,
                to: from,
            };
            (load, self.columns[from].1.clone())
        } else {
            let Some(from) = self.place_of(id) else {
                return;
            };
            let load = Load::Card {
                id: id.clone(),
                from: from.clone(),
                to: Some(from),
            };
            (load, self.name_of(id))
        };
        let said = phrase(cx, "dragDrop.pickedUp", &[("item", name.into())]);
        self.update(cx, |state| {
            state.load = Some(load);
            state.by_keys = by_keys;
            state.said = said;
        });
    }

    /// What is carried now: by the pointer only while gpui still has the drag.
    fn carried(&self, cx: &App) -> Option<Load> {
        let state = self.state.read(cx);
        state.load.clone().filter(|_| state.by_keys || cx.has_active_drag())
    }

    fn name_of(&self, id: &SharedString) -> SharedString {
        let cards = self.zones.iter().flat_map(|zone| &zone.cards);
        let columns = self.columns.iter().map(|(id, name, _)| (id, name));
        cards
            .map(|(id, name)| (id, name))
            .chain(columns)
            .find(|(own, _)| *own == id)
            .map_or_else(|| id.clone(), |(_, name)| name.clone())
    }

    /// What is carried, landing where the pointer is, when that is another place.
    fn aim(&self, at: Point<Pixels>, cx: &App) -> Option<Load> {
        // not `carried`: gpui has let go of the drag by the time it tells of the drop
        let mut load = self.state.read(cx).load.clone()?;
        let was = load.clone();
        match &mut load {
            Load::Card { id, from, to } => {
                // a zone scrolled away under the heads takes nothing
                let seen = self.scroll.bounds().contains(&at);
                let takes = |spot: &BoardSpot, index: usize| self.takes(id, from, spot, index);
                *to = seen.then(|| landing(&self.places(), id, at, &takes)).flatten();
            }
            Load::Column { id, from, to } => {
                let seen = self.seen.borrow();
                let past = self
                    .columns
                    .iter()
                    .filter(|(own, ..)| own != id)
                    .filter_map(|(own, ..)| seen.zones.get(&BoardSpot::column(own)))
                    .filter(|column| column.center().x < at.x)
                    .count();
                *to = if self.crosses(*from, past) { past } else { *from };
            }
        }
        (load != was).then_some(load)
    }

    /// Carries to where the pointer is.
    fn follow(&self, at: Point<Pixels>, cx: &mut App) {
        if let Some(load) = self.aim(at, cx) {
            self.update(cx, |state| state.load = Some(load));
        }
    }

    /// Before each frame: what the app took away is carried no longer, the rest from where it now
    /// stands, and what lands moves on as the board scrolls under a still pointer.
    fn settle(&self, window: &mut Window, cx: &mut App) {
        let cards: HashSet<&SharedString> = self
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .map(|(id, _)| id)
            .collect();
        let columns = || self.columns.iter().map(|(id, ..)| id);
        self.state.update(cx, |state, _| {
            state
                .focuses
                .retain(|(id, _), _| cards.contains(id) || columns().any(|column| column == id));
        });
        {
            let mut seen = self.seen.borrow_mut();
            seen.cards.retain(|id, _| cards.contains(id));
            seen.zones
                .retain(|spot, _| columns().any(|column| *column == spot.column));
        }
        let Some(mut load) = self.state.read(cx).load.clone() else {
            return;
        };
        let here = match &mut load {
            Load::Card { id, from, to } => self.place_of(id).map(|now| {
                let gone = |to: &(BoardSpot, usize)| !self.zones.iter().any(|zone| zone.spot == to.0);
                if to.as_ref().is_some_and(|to| to == from || gone(to)) {
                    *to = Some(now.clone());
                }
                *from = now;
            }),
            Load::Column { id, from, to } => columns().position(|column| column == id).map(|now| {
                if to == from || (*to != now && !self.crosses(now, *to)) {
                    *to = now;
                }
                *from = now;
            }),
        };
        if here.is_none() {
            let by_keys = self.state.update(cx, |state, _| {
                state.load = None;
                std::mem::take(&mut state.by_keys)
            });
            if !by_keys && cx.has_active_drag() {
                window.defer(cx, |window, cx| {
                    cx.stop_active_drag(window);
                });
            }
            return;
        }
        self.state.update(cx, |state, _| state.load = Some(load));
        if !self.state.read(cx).by_keys && cx.has_active_drag() {
            let aimed = self.aim(window.mouse_position(), cx);
            self.state.update(cx, |state, _| {
                if aimed.is_some() {
                    state.load = aimed;
                }
            });
        }
    }

    /// Lets Escape be heard while something is dragged, wherever the focus was.
    fn hear_keys(&self, window: &mut Window, cx: &mut App) {
        let home = self.state.read(cx).home.clone();
        if !home.contains_focused(window, cx) {
            window.focus(&home, cx);
        }
    }

    fn crosses(&self, from: usize, to: usize) -> bool {
        let locked: Vec<bool> = self.columns.iter().map(|(.., locked)| *locked).collect();
        column_lands(&locked, from, to)
    }

    /// Carries a step from the keyboard.
    fn step(&self, way: Way, cx: &mut App) {
        let Some(mut load) = self.carried(cx) else { return };
        let was = load.clone();
        let said = match &mut load {
            Load::Card { id, from, to } => {
                let Some((spot, index)) = to.clone() else { return };
                let takes = |spot: &BoardSpot, index: usize| self.takes(id, from, spot, index);
                let next = steer(&self.places(), id, &spot, index, way, &takes);
                let zone = self.zones.iter().find(|zone| zone.spot == next.0);
                let name = self.name_of(id);
                let said = if next.0 == spot {
                    let others = zone.map_or(0, |zone| zone.cards.iter().filter(|(own, _)| own != id).count());
                    phrase(
                        cx,
                        "dragDrop.place",
                        &[
                            ("item", name.into()),
                            ("place", (next.1 + 1).into()),
                            ("count", (others + 1).into()),
                        ],
                    )
                } else {
                    let target = zone.map(|zone| zone.name.clone()).unwrap_or_default();
                    phrase(cx, "dragDrop.over", &[("item", name.into()), ("target", target.into())])
                };
                self.reveal(&next, id);
                *to = Some(next);
                said
            }
            Load::Column { id, from, to } => {
                // a locked column lets none across, so the next place that way is the only one
                let next = match way {
                    Way::Left => to.saturating_sub(1),
                    Way::Right => (*to + 1).min(self.columns.len() - 1),
                    Way::Up | Way::Down => return,
                };
                if next == *from || self.crosses(*from, next) {
                    *to = next;
                }
                let name = self.name_of(id);
                phrase(
                    cx,
                    "dragDrop.place",
                    &[
                        ("item", name.into()),
                        ("place", (*to + 1).into()),
                        ("count", self.columns.len().into()),
                    ],
                )
            }
        };
        if load != was {
            self.update(cx, |state| {
                state.load = Some(load);
                state.said = said;
            });
        }
    }

    /// Lets go of what is carried where it would land.
    fn let_go(&self, window: &mut Window, cx: &mut App) {
        let Some(load) = self.state.read(cx).load.clone() else {
            return;
        };
        let (name, at, count) = match &load {
            Load::Card { id, to: None, .. } => (self.name_of(id), None, 0),
            Load::Card {
                id,
                to: Some((spot, index)),
                ..
            } => {
                let zone = self.zones.iter().find(|zone| zone.spot == *spot);
                let others = zone.map_or(0, |zone| zone.cards.iter().filter(|(own, _)| own != id).count());
                (self.name_of(id), Some(*index), others + 1)
            }
            Load::Column { id, to, .. } => (self.name_of(id), Some(*to), self.columns.len()),
        };
        let said = match at {
            None => phrase(cx, "dragDrop.putBack", &[("item", name.into())]),
            Some(at) => phrase(
                cx,
                "dragDrop.placed",
                &[
                    ("item", name.into()),
                    ("place", (at + 1).into()),
                    ("count", count.into()),
                ],
            ),
        };
        self.update(cx, |state| {
            state.load = None;
            state.by_keys = false;
            state.said = said;
        });
        match load {
            Load::Card { id, from, to: Some(to) } if from != to => {
                if let Some(moved) = &self.on_move {
                    moved(&self.step_of(&id, &from, &to), window, cx);
                }
            }
            Load::Column { id, from, to } if from != to => {
                if let Some(moved) = &self.on_column_move {
                    moved(&Moved { id, from, to }, window, cx);
                }
            }
            _ => {}
        }
    }

    fn put_back(&self, cx: &mut App) {
        let Some(load) = self.carried(cx) else { return };
        let (Load::Card { id, .. } | Load::Column { id, .. }) = load;
        let said = phrase(cx, "dragDrop.cancelled", &[("item", self.name_of(&id).into())]);
        self.update(cx, |state| {
            state.load = None;
            state.by_keys = false;
            state.said = said;
        });
    }

    /// Scrolls the place a carried card would land at into view.
    fn reveal(&self, (spot, index): &(BoardSpot, usize), card: &SharedString) {
        let Some(zone) = self.zones.iter().find(|zone| zone.spot == *spot) else {
            return;
        };
        let seen = self.seen.borrow();
        let others: Vec<_> = zone.cards.iter().filter(|(id, _)| id != card).collect();
        let beside = others.get(*index).or(others.last());
        if let (Some(scroll), Some((id, _))) = (&zone.scroll, beside)
            && let Some(at) = seen.cards.get(id)
        {
            bring_into_view(scroll, *at);
        }
        if let Some(at) = seen.zones.get(spot) {
            bring_into_view(&self.scroll, *at);
        }
    }

    /// While a card is carried near an edge, scrolls that way, a little each frame.
    fn glide(&self, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).by_keys || self.carried(cx).is_none() {
            return;
        }
        let at = window.mouse_position();
        let seen = self.seen.borrow();
        let zones = self.zones.iter().filter_map(|zone| {
            let under = seen.zones.get(&zone.spot)?.contains(&at);
            zone.scroll.as_ref().filter(|_| under)
        });
        let mut glide = self.state.update(cx, |state, _| std::mem::take(&mut state.glide));
        glide.step(zones.chain([&self.scroll]), at, window, cx);
        self.state.update(cx, |state, _| state.glide = glide);
    }

    /// A card's grip or a column's: it is dragged with what it stands on, and from the keyboard
    /// picks it up, carries it and lets it go.
    fn grip(
        self: &Rc<Self>,
        id: &SharedString,
        column: bool,
        words: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let t = tokens(window, cx);
        let own = Focus::of(self.focus_of(id, true, cx), window);
        let state = self.state.read(cx);
        let carrying = state.by_keys
            && matches!(&state.load,
                Some(Load::Card { id: held, .. } | Load::Column { id: held, .. }) if held == id);
        let group = if column { COLUMN } else { CARD };
        let (plan, held) = (self.clone(), id.clone());
        grip("grip", words, &own, (!carrying).then_some(group), &t).on_key_down(
            move |event: &KeyDownEvent, window, cx| {
                let carrying = plan.state.read(cx).by_keys;
                match (event.keystroke.key.as_str(), carrying) {
                    // a key kept down does not pick up and put down in turn
                    ("space" | "enter", _) if event.is_held => {}
                    ("space" | "enter", false) => plan.pick(&held, column, true, cx),
                    ("space" | "enter", true) => plan.let_go(window, cx),
                    ("up", true) => plan.step(Way::Up, cx),
                    ("down", true) => plan.step(Way::Down, cx),
                    ("left", true) => plan.step(Way::Left, cx),
                    ("right", true) => plan.step(Way::Right, cx),
                    ("escape", true) => plan.put_back(cx),
                    _ => return,
                }
                cx.stop_propagation();
            },
        )
    }
}

/// The groups a card's grip and menu, and a column's grip, show with.
const CARD: &str = "board-card";
const COLUMN: &str = "board-column";

impl BoardSpot {
    fn column(id: &SharedString) -> Self {
        Self {
            column: id.clone(),
            lane: None,
        }
    }
}

/// Tells where the element it lies in was drawn.
fn seen(tell: impl FnOnce(Bounds<Pixels>) + 'static) -> impl IntoElement {
    canvas(move |bounds, _, _| tell(bounds), |_, _, _, _| {})
        .absolute()
        .inset_0()
}

impl RenderOnce for Board {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = window.use_keyed_state((self.id.clone(), "board"), cx, |_, cx| BoardState::new(cx));
        let seen_at = window.use_keyed_state((self.id.clone(), "seen"), cx, |_, _| {
            Rc::new(RefCell::new(Seen::default()))
        });
        let named = |cards: &[BoardCard]| cards.iter().map(|card| (card.id.clone(), card.name())).collect();
        let locked_column = |id: &SharedString| self.columns.iter().any(|column| column.id == *id && column.locked);
        let zones: Vec<ZonePlan> = if let Some(lanes) = &self.lanes {
            let lanes = lanes.iter().filter(|lane| !lane.collapsed);
            lanes
                .flat_map(|lane| {
                    self.columns.iter().map(|column| ZonePlan {
                        spot: BoardSpot {
                            column: column.id.clone(),
                            lane: Some(lane.id.clone()),
                        },
                        name: format!("{}, {}", column.title, lane.title).into(),
                        locked: locked_column(&column.id),
                        cards: lane
                            .cells
                            .iter()
                            .find(|(id, _)| *id == column.id)
                            .map_or_else(Vec::new, |(_, cards)| named(cards)),
                        scroll: None,
                    })
                })
                .collect()
        } else {
            self.columns
                .iter()
                .map(|column| ZonePlan {
                    spot: BoardSpot::column(&column.id),
                    name: column.title.clone(),
                    locked: column.locked,
                    cards: named(&column.cards),
                    scroll: Some(scroll_state((self.id.clone(), column.id.clone()), window, cx)),
                })
                .collect()
        };
        let plan = Rc::new(Plan {
            id: self.id.clone(),
            state: state.clone(),
            seen: seen_at.read(cx).clone(),
            zones,
            columns: self
                .columns
                .iter()
                .map(|column| (column.id.clone(), column.title.clone(), column.locked))
                .collect(),
            scroll: scroll_state(self.id.clone(), window, cx),
            width: self.width,
            today: self.today.unwrap_or_else(|| crate::today(cx)),
            on_move: self.on_move,
            can_drop: self.can_drop,
            on_column_move: self.on_column_move,
        });
        plan.settle(window, cx);
        plan.put_back_unfocused(window, cx);
        let home = state.read(cx).home.clone();
        keep_focus(self.id.clone(), &home, &home, window, cx);
        plan.glide(window, cx);
        let load = plan.carried(cx);
        let said = state.read(cx).said.clone();

        let (follows, lands, leaves) = (plan.clone(), plan.clone(), plan.clone());
        let board = div()
            .id(self.id.clone())
            .role(Role::Group)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .track_focus(&home)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let dragged = leaves.carried(cx).is_some() && !leaves.state.read(cx).by_keys;
                if event.keystroke.key == "escape" && dragged {
                    leaves.put_back(cx);
                    cx.stop_active_drag(window);
                    cx.stop_propagation();
                }
            })
            .on_drag_move(move |event: &DragMoveEvent<BoardDrag>, _, cx| {
                if event.drag(cx).0 == follows.id {
                    follows.follow(event.event.position, cx);
                }
            })
            .on_drop(move |drag: &BoardDrag, window, cx| {
                if drag.0 == lands.id {
                    lands.follow(window.mouse_position(), cx);
                    lands.let_go(window, cx);
                }
            })
            .child(spoken("said", said));
        let body = if let Some(lanes) = self.lanes {
            draw_lanes(self.columns, lanes, &plan, load.as_ref(), &t, window, cx)
        } else {
            draw_columns(self.columns, self.align, &plan, load.as_ref(), &t, window, cx)
        };
        board
            .children(body)
            .child(scrollbar((self.id.clone(), "down"), &plan.scroll, &t))
            .child(scrollbar_across((self.id, "across"), &plan.scroll, &t))
    }
}

impl Plan {
    /// A card carried from its grip is put back once the grip has lost the focus.
    fn put_back_unfocused(&self, window: &Window, cx: &mut App) {
        let state = self.state.read(cx);
        let Some(Load::Card { id, .. } | Load::Column { id, .. }) = state.load.as_ref().filter(|_| state.by_keys)
        else {
            return;
        };
        let held = state.focuses.get(&(id.clone(), true));
        if held.is_none_or(|grip| !grip.is_focused(window)) {
            self.state.update(cx, |state, _| {
                state.load = None;
                state.by_keys = false;
            });
        }
    }
}

fn drop_line(t: &Tokens) -> Div {
    let line = t.paint("board.base.rest.dropLine");
    div()
        .absolute()
        .h(px(2.0))
        .left_0()
        .right_0()
        .rounded_full()
        .when_some(line.ground, |el, ground| el.bg(ground))
}

/// A zone's cards, 8 apart, and the line where a carried one lands.
fn draw_cards(
    spot: &BoardSpot,
    cards: Vec<BoardCard>,
    locked: bool,
    plan: &Rc<Plan>,
    load: Option<&Load>,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let carried = match load {
        Some(Load::Card { id, .. }) => Some(id),
        _ => None,
    };
    let to = match load {
        Some(Load::Card { from, to: Some(to), .. }) if to.0 == *spot && to != from => Some(to.1),
        _ => None,
    };
    let others = cards.iter().filter(|card| Some(&card.id) != carried).count();
    let last = cards.iter().rposition(|card| Some(&card.id) != carried);
    let mut nth = 0;
    let lone = (cards.is_empty() && to.is_some()).then(|| drop_line(t).top(px(2.0)).into_any_element());
    let drawn = cards.into_iter().enumerate().map(|(at, card)| {
        let mine = Some(&card.id) == carried;
        let before = !mine && to == Some(nth);
        let after = !mine && Some(at) == last && to == Some(others);
        nth += usize::from(!mine);
        let movable = plan.on_move.is_some() && !locked && !card.locked;
        let (places, id) = (plan.seen.clone(), card.id.clone());
        div()
            .relative()
            .flex_none()
            .w_full()
            .when(mine, |el| el.opacity(0.4))
            .child(seen(move |bounds| {
                places.borrow_mut().cards.insert(id, bounds);
            }))
            .child(card.draw(plan, movable, window, cx))
            .when(before, |el| el.child(drop_line(t).top(px(-5.0))))
            .when(after, |el| el.child(drop_line(t).bottom(px(-5.0))))
            .into_any_element()
    });
    let drawn: Vec<AnyElement> = drawn.collect();
    drawn.into_iter().chain(lone).collect()
}

/// Whether a card let go now would land in the zone.
fn washed(spot: &BoardSpot, load: Option<&Load>) -> bool {
    matches!(load, Some(Load::Card { from, to: Some(to), .. }) if to.0 == *spot && to != from)
}

fn empty_box(words: SharedString, t: &Tokens) -> Div {
    let look = t.paint("board.base.rest.empty");
    div()
        .rounded(t.length("radius-md"))
        .border_1()
        .border_dashed()
        .px(px(12.0))
        .py(px(24.0))
        .text_center()
        .text_role(t, TextRole::Xs)
        .paint(look)
        .child(words)
}

/// A column's head: its icon, title and count, its actions, and its grip while columns move.
fn draw_head(
    column: &mut BoardColumn,
    count: usize,
    plan: &Rc<Plan>,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let count = column.count.unwrap_or(count);
    let over = column.limit.is_some_and(|limit| count > limit);
    let words = match column.limit {
        Some(limit) => format!("{} / {}", number(count as f64, cx), number(limit as f64, cx)),
        None => number(count as f64, cx),
    };
    let chip = div()
        .id("count")
        .flex_none()
        .px(px(6.0))
        .py(px(2.0))
        .corner(t, "chip")
        .text_role(t, TextRole::Xs)
        .tabular()
        .when(over, |el| el.weight(t, Weight::Medium))
        .paint(t.paint(if over {
            "board.base.over.count"
        } else {
            "board.base.rest.count"
        }))
        .child(words);
    let chip = match column.limit {
        None => chip.into_any_element(),
        Some(limit) => {
            let said = if over {
                phrase(
                    cx,
                    "boardColumn.over",
                    &[("past", (count - limit).into()), ("limit", limit.into())],
                )
            } else {
                phrase(
                    cx,
                    "boardColumn.limit",
                    &[("count", count.into()), ("limit", limit.into())],
                )
            };
            let chip = chip.role(Role::Label).aria_label(said.clone());
            Tooltip::new(said)
                .on((ElementId::from(column.id.clone()), "count"), false, chip, window, cx)
                .into_any_element()
        }
    };
    let movable = plan.on_column_move.is_some() && !column.locked;
    let grip = movable.then(|| {
        let words = phrase(cx, "boardColumn.move", &[("column", (&column.title).into())]);
        plan.grip(&column.id, true, words, window, cx).mr(px(-6.0))
    });
    let el = row()
        .id("head")
        .flex_none()
        .min_w_0()
        .h(px(36.0))
        .gap(px(8.0))
        .children(column.icon.map(|icon| icon.size(px(16.0)).ink(column.ink)))
        .child(
            div()
                .id("name")
                .role(Role::Heading)
                .aria_level(3)
                .min_w_0()
                .truncate()
                .text_role(t, TextRole::Sm)
                .weight(t, Weight::Medium)
                .child(column.title.clone()),
        )
        .child(chip)
        .child(div().flex_1())
        .children(column.actions.take().map(|actions| {
            row()
                .flex_none()
                .gap(px(2.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(actions)
        }))
        .children(grip);
    if !movable {
        return el;
    }
    let (plan, id) = (plan.clone(), column.id.clone());
    let copy = DragData::new("column", id.clone(), column.title.clone()).icon(column.icon);
    el.cursor(CursorStyle::OpenHand)
        .on_drag(BoardDrag(plan.id.clone()), move |_, offset, window, cx| {
            plan.pick(&id, true, false, cx);
            plan.hear_keys(window, cx);
            DragPreview::new(&copy, offset, window, cx)
        })
}

/// Where a carried column would land: before or after the column at `nth`.
fn column_line(nth: usize, load: Option<&Load>, columns: usize, t: &Tokens) -> Option<Div> {
    let Some(Load::Column { from, to, .. }) = load else {
        return None;
    };
    if from == to || nth == *from {
        return None;
    }
    let among = nth - usize::from(nth > *from);
    let after = among + 2 == columns && *to + 1 == columns;
    let line = t.paint("board.base.rest.dropLine");
    let el = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(2.0))
        .rounded_full()
        .when_some(line.ground, |el, ground| el.bg(ground));
    match () {
        () if among == *to => Some(el.left(px(-7.0))),
        () if after => Some(el.right(px(-7.0))),
        () => None,
    }
}

fn draw_columns(
    columns: Vec<BoardColumn>,
    align: BoardAlign,
    plan: &Rc<Plan>,
    load: Option<&Load>,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let total = columns.len();
    let drawn: Vec<_> = columns
        .into_iter()
        .enumerate()
        .map(|(nth, mut column)| {
            let spot = BoardSpot::column(&column.id);
            let cards = std::mem::take(&mut column.cards);
            let head = draw_head(&mut column, cards.len(), plan, t, window, cx);
            let over = washed(&spot, load);
            let empty = column.empty.clone().filter(|_| cards.is_empty() && !over);
            let carried = matches!(load, Some(Load::Column { id, .. }) if *id == column.id);
            let cards = draw_cards(&spot, cards, column.locked, plan, load, t, window, cx);
            let scroll = plan.zones[nth].scroll.clone().unwrap_or_default();
            let zone = t.paint("board.base.dragging.zone");
            let (places, own) = (plan.seen.clone(), spot.clone());
            col()
                .id(column.id.clone())
                .role(Role::Group)
                .aria_label(column.title.clone())
                .group(COLUMN)
                .relative()
                .flex_none()
                .w(plan.width)
                .max_h_full()
                .when(align == BoardAlign::Stretch, |el| el.h_full())
                .rounded(t.radius("surface"))
                .paint(t.paint("board.base.rest.column"))
                .when(carried, |el| el.opacity(0.4))
                .child(seen(move |bounds| {
                    places.borrow_mut().zones.insert(own, bounds);
                }))
                .child(crate::probe(column.title.clone()))
                .child(head.px(px(12.0)).pt(px(6.0)).h(px(42.0)))
                .child(
                    col()
                        .relative()
                        .min_h_0()
                        .when(align == BoardAlign::Stretch, |el| el.flex_1())
                        .rounded(t.radius("surface"))
                        .when(over, |el| el.paint(zone))
                        .child(
                            col()
                                .id("zone")
                                .flex_1()
                                .min_h(px(80.0))
                                .overflow_y_scroll()
                                .restrict_scroll_to_axis()
                                .track_scroll(&scroll)
                                .gap(px(8.0))
                                .pt(px(6.0))
                                .px(px(8.0))
                                .pb(px(8.0))
                                .children(empty.map(|words| empty_box(words, t)))
                                .children(cards),
                        )
                        .child(scrollbar("bar", &scroll, t)),
                )
                .children(
                    column
                        .foot
                        .map(|foot| div().flex_none().px(px(8.0)).pb(px(8.0)).child(foot)),
                )
                .children(column_line(nth, load, total, t))
        })
        .collect();
    let columns = row()
        .id("columns")
        .flex_1()
        .min_h_0()
        .w_full()
        .gap(GAP)
        .items_start()
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .track_scroll(&plan.scroll)
        .children(drawn);
    vec![columns.into_any_element()]
}

fn draw_lanes(
    mut columns: Vec<BoardColumn>,
    lanes: Vec<BoardLane>,
    plan: &Rc<Plan>,
    load: Option<&Load>,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let total = columns.len();
    let wide = plan.width * total as f32 + GAP * total.saturating_sub(1) as f32;
    let across = plan.scroll.offset().x;
    let look = t.paint("board.base.rest.heads");
    let heads: Vec<_> = columns
        .iter_mut()
        .enumerate()
        .map(|(nth, column)| {
            let cards = lanes.iter().flat_map(|lane| &lane.cells);
            let count = cards
                .filter(|(id, _)| *id == column.id)
                .map(|(_, cards)| cards.len())
                .sum();
            let head = draw_head(column, count, plan, t, window, cx);
            let carried = matches!(load, Some(Load::Column { id, .. }) if *id == column.id);
            let (places, own) = (plan.seen.clone(), BoardSpot::column(&column.id));
            div()
                .id(column.id.clone())
                .group(COLUMN)
                .relative()
                .flex_none()
                .w(plan.width)
                .px(px(12.0))
                .border_b_1()
                .when_some(look.rule, |el, rule| el.border_color(rule))
                .when(carried, |el| el.opacity(0.4))
                .child(seen(move |bounds| {
                    places.borrow_mut().zones.insert(own, bounds);
                }))
                .child(head)
                .children(column_line(nth, load, total, t))
        })
        .collect();
    let heads = div()
        .flex_none()
        .w_full()
        .overflow_hidden()
        .when_some(look.ground, |el, ground| el.bg(ground))
        .child(row().w(wide).ml(across).gap(GAP).children(heads));

    let lanes: Vec<_> = lanes
        .into_iter()
        .map(|mut lane| {
            let words = word(
                cx,
                if lane.collapsed {
                    "boardLane.expand"
                } else {
                    "boardLane.collapse"
                },
            );
            let count = lane
                .count
                .unwrap_or_else(|| lane.cells.iter().map(|(_, cards)| cards.len()).sum());
            let toggle = fold_button(&lane, words, t, window, cx);
            let head = row()
                .ml(-across)
                .w_auto()
                .gap(px(8.0))
                .py(px(8.0))
                .child(toggle)
                .child(
                    div()
                        .id("name")
                        .role(Role::Heading)
                        .aria_level(3)
                        .text_role(t, TextRole::Sm)
                        .weight(t, Weight::Medium)
                        .child(lane.title.clone()),
                )
                .child(
                    div()
                        .text_role(t, TextRole::Xs)
                        .tabular()
                        .text_color(t.color("muted-foreground"))
                        .child(number(count as f64, cx)),
                );
            let cells = (!lane.collapsed).then(|| {
                row().items_stretch().gap(GAP).children(columns.iter().map(|column| {
                    let spot = BoardSpot {
                        column: column.id.clone(),
                        lane: Some(lane.id.clone()),
                    };
                    let given = lane.cells.iter_mut().find(|(id, _)| *id == column.id);
                    let cards = given.map(|(_, cards)| std::mem::take(cards)).unwrap_or_default();
                    let over = washed(&spot, load);
                    let empty = column.empty.clone().filter(|_| cards.is_empty() && !over);
                    let cards = draw_cards(&spot, cards, column.locked, plan, load, t, window, cx);
                    let (places, own) = (plan.seen.clone(), spot);
                    div()
                        .id(column.id.clone())
                        .relative()
                        .flex_none()
                        .w(plan.width)
                        .rounded(t.radius("surface"))
                        .paint(t.paint("board.base.rest.column"))
                        .child(seen(move |bounds| {
                            places.borrow_mut().zones.insert(own, bounds);
                        }))
                        .child(
                            col()
                                .size_full()
                                .min_h(px(80.0))
                                .rounded(t.radius("surface"))
                                .when(over, |el| el.paint(t.paint("board.base.dragging.zone")))
                                .gap(px(8.0))
                                .p(px(8.0))
                                .children(empty.map(|words| empty_box(words, t)))
                                .children(cards),
                        )
                }))
            });
            col()
                .id(lane.id.clone())
                .role(Role::Group)
                .aria_label(lane.title.clone())
                .flex_none()
                .child(head)
                .children(cells)
        })
        .collect();
    let lanes = div()
        .id("lanes")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_scroll()
        .track_scroll(&plan.scroll)
        .child(col().w(wide).gap(px(4.0)).children(lanes));
    vec![heads.into_any_element(), lanes.into_any_element()]
}

fn fold_button(lane: &BoardLane, words: SharedString, t: &Tokens, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let id = ElementId::from((ElementId::from(lane.id.clone()), "fold"));
    let own = crate::focus(id.clone(), window, cx);
    let paint = |state: &str| t.paint(&format!("board.base.{state}.laneToggle"));
    let (hover, collapsed, fold) = (paint("hover"), lane.collapsed, lane.fold.clone());
    let radius = t.length("radius-md");
    let icon = if collapsed {
        icons::CHEVRON_RIGHT
    } else {
        icons::CHEVRON_DOWN
    };
    let face = row()
        .relative()
        .flex_none()
        .size(px(24.0))
        .justify_center()
        .rounded(radius)
        .paint(paint("rest"))
        .hover(|el| el.paint(hover))
        .child(icon.size(px(16.0)));
    let click = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
        if let Some(fold) = &fold {
            fold(&!collapsed, window, cx);
        }
    });
    super::press(face, id, Role::Button, words, &own, click)
        .aria_expanded(!collapsed)
        .when(own.visible, |el| {
            el.child(ring(crate::focus_outline(t), radius, px(0.0)))
        })
}
