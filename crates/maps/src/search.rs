//! A place search on top of a map (sokkel-design `parts/map-search`).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Div, Entity, Focusable as _, KeyDownEvent, MouseButton, Role, SharedString, Stateful, Subscription,
    Task, Window, div, prelude::*, px,
};
use sokkel_gpui::{
    Align, GroupLabel, Icon, InputEvent, InputState, PaintExt, Place, SearchField, Side, TextExt, TextRole, Tokens,
    attach, col, marked_text, phrase, popup_surface, probe, row, scroll_area, scroll_state, spoken, tokens, word,
};

use crate::control::{Heard, plate};
use crate::{Drawn, MapBounds, MapCorner, MapFrame, MapPart, MapState, Position};

/// A place from a search, with a position, bounds or both.
#[derive(Clone, Debug, PartialEq)]
pub struct MapPlace {
    pub id: SharedString,
    pub title: SharedString,
    /// The line below the title.
    pub detail: Option<SharedString>,
    /// A muted text at the end of the row.
    pub meta: Option<SharedString>,
    pub icon: Option<Icon>,
    pub position: Option<Position>,
    pub bounds: Option<MapBounds>,
}

impl MapPlace {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            detail: None,
            meta: None,
            icon: None,
            position: None,
            bounds: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn at(mut self, position: Position) -> Self {
        self.position = Some(position);
        self
    }

    /// The area that the map fits when the user chooses the place, in place of its position.
    pub fn bounds(mut self, bounds: MapBounds) -> Self {
        self.bounds = Some(bounds);
        self
    }
}

type Ask = Rc<dyn Fn(SharedString, &mut App) -> Task<anyhow::Result<Vec<MapPlace>>>>;

/// A place search. The typed text goes to the app's own search, and the places show in a list below
/// the field. The map goes to the chosen place and stays there.
#[derive(Clone)]
pub struct MapSearch {
    ask: Ask,
    corner: MapCorner,
    zoom: f64,
    debounce: Duration,
    least: usize,
    select: Option<Heard<MapPlace>>,
}

impl MapSearch {
    /// A search with the function `ask`, which finds the places for the typed text. An answer to an
    /// older query is dropped with its task.
    pub fn new(ask: impl Fn(SharedString, &mut App) -> Task<anyhow::Result<Vec<MapPlace>>> + 'static) -> Self {
        Self {
            ask: Rc::new(ask),
            corner: MapCorner::TopLeft,
            zoom: 12.0,
            debounce: Duration::from_millis(150),
            least: 2,
            select: None,
        }
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// The zoom for a place that has only a position, unless the map is already zoomed in more. It
    /// is also the maximum zoom when the map fits bounds.
    pub fn zoom(mut self, zoom: f64) -> Self {
        self.zoom = zoom;
        self
    }

    /// The time without typing before the search runs again.
    pub fn debounce(mut self, pause: Duration) -> Self {
        self.debounce = pause;
        self
    }

    /// The minimum number of characters before the search runs.
    pub fn min_query(mut self, characters: usize) -> Self {
        self.least = characters;
        self
    }

    /// Called with each chosen place, when the map starts to move to it.
    pub fn on_select(mut self, select: impl Fn(&MapPlace, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }
}

/// The search between frames. `asked` is the part as it was last drawn.
struct Search {
    input: Entity<InputState>,
    map: Entity<MapState>,
    asked: MapSearch,
    query: SharedString,
    places: Vec<MapPlace>,
    /// The query the places, or the failure, answer.
    answered: Option<SharedString>,
    failed: bool,
    /// The wait for an answer has run long enough to be shown.
    slow: bool,
    open: bool,
    lit: usize,
    answer: Task<()>,
    wait: Task<()>,
    _typed: Subscription,
}

/// What the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Listed {
    Nothing,
    TooShort,
    Searching,
    Failed,
    Empty,
    Places,
}

impl Search {
    fn new(asked: MapSearch, map: Entity<MapState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let typed = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            let query: SharedString = input.read(cx).value().trim().to_owned().into();
            if matches!(event, InputEvent::Change) && query != this.query {
                this.query = query;
                this.open = true;
                this.ask(cx);
            }
        });
        Self {
            input,
            map,
            asked,
            query: SharedString::default(),
            places: Vec::new(),
            answered: None,
            failed: false,
            slow: false,
            open: false,
            lit: 0,
            answer: Task::ready(()),
            wait: Task::ready(()),
            _typed: typed,
        }
    }

    fn is_short(&self) -> bool {
        self.query.chars().count() < self.asked.least
    }

    fn is_answered(&self) -> bool {
        self.answered.as_ref() == Some(&self.query)
    }

    fn listed(&self) -> Listed {
        if !self.open || self.query.is_empty() {
            Listed::Nothing
        } else if self.is_short() {
            Listed::TooShort
        } else if self.failed {
            Listed::Failed
        } else if !self.places.is_empty() {
            Listed::Places
        } else if self.is_answered() {
            Listed::Empty
        } else if self.slow {
            Listed::Searching
        } else {
            Listed::Nothing
        }
    }

    /// Asks for what is typed: at once the first time, then after a rest in the typing.
    fn ask(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.slow = false;
        if self.is_short() || self.is_answered() {
            (self.answer, self.wait) = (Task::ready(()), Task::ready(()));
            return;
        }
        let pause = if self.answered.is_some() {
            self.asked.debounce
        } else {
            Duration::ZERO
        };
        let (query, ask) = (self.query.clone(), self.asked.ask.clone());
        self.answer = cx.spawn(async move |this, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let answer = cx.update(|cx| ask(query.clone(), cx)).await;
            this.update(cx, |this, cx| {
                this.failed = answer.is_err();
                this.places = answer.unwrap_or_default();
                this.answered = Some(query);
                (this.lit, this.slow) = (0, false);
                this.wait = Task::ready(());
                cx.notify();
            })
            .ok();
        });
        self.wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            this.update(cx, |this, cx| {
                this.slow = true;
                cx.notify();
            })
            .ok();
        });
    }

    fn again(&mut self, cx: &mut Context<Self>) {
        self.answered = None;
        self.failed = false;
        self.ask(cx);
    }

    /// Goes to the place in a row, once the places are those of what is typed.
    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.failed {
            self.again(cx);
            return;
        }
        let Some(place) = self.places.get(at).filter(|_| self.is_answered()).cloned() else {
            return;
        };
        // the field keeps the name; the places listed stay its answer
        self.query = place.title.trim().to_owned().into();
        self.answered = Some(self.query.clone());
        self.open = false;
        self.input
            .update(cx, |input, cx| input.set_value(place.title.clone(), window, cx));
        let zoom = self.asked.zoom;
        self.map.update(cx, |map, cx| {
            if let Some(bounds) = place.bounds {
                map.frame(bounds, 48.0, zoom, cx);
            } else if let Some(at) = place.position {
                let zoom = map.camera().zoom.max(zoom);
                map.fly_to(at, Some(zoom), cx);
            }
        });
        if let Some(select) = self.asked.select.clone() {
            select(&place, window, cx);
        }
        cx.notify();
    }

    /// What a key does while the field has the focus; false for one that is not the list's.
    fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let shown = matches!(self.listed(), Listed::Places | Listed::Failed);
        match key {
            "escape" if self.listed() != Listed::Nothing => self.open = false,
            "down" if !self.open => self.open = true,
            "down" if shown => self.lit = (self.lit + 1).min(self.places.len().saturating_sub(1)),
            "up" if shown => self.lit = self.lit.saturating_sub(1),
            "enter" if shown => self.choose(self.lit, window, cx),
            _ => return false,
        }
        cx.notify();
        true
    }
}

impl MapPart for MapSearch {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let corner = self.corner;
        let search = {
            let (asked, map) = ((*self).clone(), frame.state.clone());
            window.use_keyed_state("search", cx, |window, cx| Search::new(asked, map, window, cx))
        };
        search.update(cx, |search, _| search.asked = *self);
        let room = frame.map.bounds.size;
        let t = &frame.t;
        let card = plate(t.paint("map-search.base.rest.container"), t.radius("surface"), t)
            .w(px(224.0))
            .p(px(4.0))
            .child(Searching { search, corner, room });
        Drawn::new().corner(corner, card)
    }
}

/// The field and what is listed at it.
#[derive(IntoElement)]
struct Searching {
    search: Entity<Search>,
    corner: MapCorner,
    /// The map's own room, which the list keeps inside.
    room: gpui::Size<gpui::Pixels>,
}

impl RenderOnce for Searching {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let search = self.search;
        let input = search.read(cx).input.clone();
        let focused = input.focus_handle(cx).is_focused(window);
        let listed = if focused {
            search.read(cx).listed()
        } else {
            Listed::Nothing
        };
        let field = SearchField::new(&input)
            .placeholder(word(cx, "mapSearch.placeholder"))
            .shortcut(false);
        let field = attach(field).place(
            Place::new(
                if self.corner.top() { Side::Bottom } else { Side::Top },
                if self.corner.left() { Align::Start } else { Align::End },
            )
            .gap(px(12.0)),
        );
        let field = if listed == Listed::Nothing {
            field
        } else {
            let (search, room) = (search.clone(), self.room);
            field.hangs().popup(move |_, window, cx| {
                let width = (room.width - px(40.0)).min(px(512.0));
                let height = (room.height - px(72.0)).min(px(480.0)).max(px(96.0));
                list(&search, listed, &t, window, cx).occlude().w(width).max_h(height)
            })
        };
        let keys = search.clone();
        let pressed = search.clone();
        div()
            .relative()
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if keys.update(cx, |search, cx| search.key(key, window, cx)) {
                    cx.stop_propagation();
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                pressed.update(cx, |search, cx| {
                    search.open = true;
                    cx.notify();
                })
            })
            .child(field)
    }
}

fn list(search: &Entity<Search>, listed: Listed, t: &Tokens, window: &mut Window, cx: &mut App) -> Div {
    let now = search.read(cx);
    let said = |words: SharedString| {
        div()
            .px(px(12.0))
            .py(px(10.0))
            .text_role(t, TextRole::Body)
            .text_color(t.color("muted-foreground"))
            .child(spoken("said", words.clone()).around(words))
    };
    let query = now.query.clone();
    match listed {
        Listed::Nothing => popup_surface(t),
        Listed::TooShort => {
            let least = now.asked.least;
            popup_surface(t).child(said(phrase(cx, "search.tooShort", &[("minQuery", least.into())])))
        }
        Listed::Searching => popup_surface(t).child(said(word(cx, "search.searching"))),
        Listed::Empty => popup_surface(t).child(said(phrase(cx, "search.empty", &[("query", query.into())]))),
        Listed::Failed => {
            let words = word(cx, "search.retry");
            popup_surface(t).child(said(word(cx, "search.failed"))).child(
                div().px(px(6.0)).pb(px(6.0)).child(
                    option(0, true, search, t)
                        .text_role(t, TextRole::Body)
                        .aria_label(words.clone())
                        .child(probe(words.clone()))
                        .child(words),
                ),
            )
        }
        Listed::Places => {
            let (places, lit) = (now.places.clone(), now.lit);
            // the last places stay while the next are waited for, out of reach
            let (stale, slow) = (!now.is_answered(), now.slow);
            let scroll = scroll_state("places", window, cx);
            scroll.scroll_to_item(if lit == 0 { 0 } else { lit + 1 });
            let heading = GroupLabel::new(word(cx, "mapSearch.places"));
            let label = word(cx, "search.results");
            popup_surface(t).child(
                scroll_area("places", window, cx, |area| {
                    area.role(Role::ListBox)
                        .aria_label(label)
                        .p(px(6.0))
                        .when(stale && slow, |area| area.opacity(0.6))
                        .child(div().px(px(8.0)).py(px(4.0)).child(heading))
                        .children(places.iter().enumerate().map(|(i, place)| {
                            let on = i == lit && !stale;
                            option(i, on, search, t).child(place_row(place, on, &query, t))
                        }))
                })
                .flex_shrink(1.0),
            )
        }
    }
}

/// A row that can be chosen.
fn option(at: usize, on: bool, search: &Entity<Search>, t: &Tokens) -> Stateful<Div> {
    let (over, chosen) = (search.clone(), search.clone());
    row()
        .id(at)
        .role(Role::ListBoxOption)
        .aria_selected(on)
        .flex_none()
        .px(px(8.0))
        .py(px(6.0))
        .rounded(t.length("radius-md"))
        .when(on, |row| {
            row.bg(t.color("accent")).text_color(t.color("accent-foreground"))
        })
        .on_hover(move |inside, _, cx| {
            over.update(cx, |search, cx| {
                if *inside && search.lit != at {
                    search.lit = at;
                    cx.notify();
                }
            })
        })
        .on_click(move |_, window, cx| chosen.update(cx, |search, cx| search.choose(at, window, cx)))
}

fn place_row(place: &MapPlace, on: bool, query: &str, t: &Tokens) -> Div {
    let quiet = if on {
        t.color("accent-foreground")
    } else {
        t.color("muted-foreground")
    };
    row()
        .flex_1()
        .min_w_0()
        .gap(px(10.0))
        .child(probe(place.title.clone()))
        .children(place.icon.map(|icon| {
            row()
                .square(px(32.0))
                .justify_center()
                .rounded(t.length("radius-md"))
                .bg(t.color("muted"))
                .child(icon.size(px(16.0)).ink(t.color("muted-foreground")))
        }))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .text_role(t, TextRole::Body)
                .child(div().truncate().child(marked_text(place.title.clone(), query, t)))
                .children(place.detail.clone().map(|detail| {
                    div()
                        .truncate()
                        .text_role(t, TextRole::Xs)
                        .text_color(quiet)
                        .child(marked_text(detail, query, t))
                })),
        )
        .children(place.meta.clone().map(|meta| {
            div()
                .flex_none()
                .text_role(t, TextRole::Xs)
                .text_color(quiet)
                .child(meta)
        }))
}
