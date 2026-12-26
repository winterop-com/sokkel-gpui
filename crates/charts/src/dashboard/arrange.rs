//! Dashboard arrange (sokkel-design `parts/dashboard-arrange`): a dashboard whose panels the user
//! can change. The user moves a panel by a grip, sets its size, removes it, or adds one from a
//! palette, with the pointer or the keyboard.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, DragMoveEvent, ElementId, Entity, Hsla, IntoElement, KeyDownEvent, Pixels,
    Point, Render, Role, SharedString, Size, Stateful, Window, canvas, div, point, prelude::*, px,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Align, ControlSize, Icon, IconButton, Menu, MenuItem, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, col,
    focus, icons, phrase, ring, row, spoken, tokens, within, word,
};

use super::grid::{DashboardGrid, PanelSpan};
use crate::panels::Arranged;

/// The place of a panel in an arranged dashboard. The order of the list is the order of the panels.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DashboardItem {
    pub id: SharedString,
    pub span: PanelSpan,
}

impl DashboardItem {
    pub fn new(id: impl Into<SharedString>, span: PanelSpan) -> Self {
        Self { id: id.into(), span }
    }
}

/// A kind of panel in the palette.
#[derive(Clone, Debug, PartialEq)]
pub struct DashboardWidget {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<Icon>,
    /// The width of a new panel of this kind.
    pub span: PanelSpan,
}

impl DashboardWidget {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            span: PanelSpan::default(),
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn span(mut self, span: PanelSpan) -> Self {
        self.span = span;
        self
    }
}

/// What is on its way to a place: a panel by its id, or a widget by its place in the palette.
#[derive(Clone, Debug, PartialEq)]
enum What {
    Panel(SharedString),
    Widget(usize),
}

impl What {
    fn moved(&self) -> Option<&SharedString> {
        match self {
            Self::Panel(id) => Some(id),
            Self::Widget(_) => None,
        }
    }
}

/// What the pointer drags out of a dashboard's grip or palette.
#[derive(Clone)]
struct Carried {
    /// The dashboard it is of; another's panels do not land here.
    of: ElementId,
    what: What,
    label: SharedString,
}

/// Where what is carried would land: beside a panel, or at the end for none.
#[derive(Clone, Debug, PartialEq)]
struct Aim {
    beside: Option<SharedString>,
    after: bool,
    index: usize,
}

/// Where a thing lands once dropped before or after the panel `beside`, or at the end for `None`:
/// its place in the list with the moved panel taken out, or in the whole list for a new one. `None`
/// where a panel lands where it was.
fn landing(
    layout: &[DashboardItem],
    moved: Option<&SharedString>,
    beside: Option<&SharedString>,
    after: bool,
) -> Option<usize> {
    let mut others = layout.iter().filter(|item| Some(&item.id) != moved);
    let at = match beside {
        None => others.count(),
        Some(beside) => others.position(|item| item.id == *beside)? + usize::from(after),
    };
    let from = moved.and_then(|moved| layout.iter().position(|item| item.id == *moved));
    (from != Some(at)).then_some(at)
}

/// Where the thing carried by the keyboard to `index` shows it lands.
fn aim_at(layout: &[DashboardItem], moved: Option<&SharedString>, index: usize) -> Option<Aim> {
    let others: Vec<&DashboardItem> = layout.iter().filter(|item| Some(&item.id) != moved).collect();
    let (beside, after) = match (others.get(index), others.last()) {
        (Some(next), _) => (Some(next.id.clone()), false),
        (None, Some(last)) if moved.is_some() => (Some(last.id.clone()), true),
        _ => (None, true),
    };
    let index = landing(layout, moved, beside.as_ref(), after)?;
    Some(Aim { beside, after, index })
}

fn move_item(layout: &[DashboardItem], from: usize, to: usize) -> Vec<DashboardItem> {
    let mut layout = layout.to_vec();
    let item = layout.remove(from);
    layout.insert(to.min(layout.len()), item);
    layout
}

/// What an arranged dashboard remembers between frames.
#[derive(Default)]
struct Carrying {
    /// What the pointer drags, while gpui says something is dragged.
    dragged: Option<What>,
    aim: Option<Aim>,
    /// What the keyboard picked up, and the place it stands at.
    picked: Option<(What, usize)>,
    /// Where each panel stands, for the card that follows the pointer in its size.
    boxes: Boxes,
    /// The last move, for a screen reader.
    said: SharedString,
}

type Boxes = Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>;

type Draws = Rc<dyn Fn(&DashboardItem, &mut Window, &mut App) -> AnyElement>;
type Names = Rc<dyn Fn(&DashboardItem) -> SharedString>;
type Layouts = Rc<dyn Fn(&[DashboardItem], &mut Window, &mut App)>;
type Adds = Rc<dyn Fn(&DashboardWidget, usize, &mut Window, &mut App)>;
type Configures = Rc<dyn Fn(&DashboardItem, &mut Window, &mut App)>;

/// A dashboard with the layout `layout`, whose panels the app draws. The panels of the library show
/// the tools in their heads automatically.
#[derive(IntoElement)]
pub struct DashboardArrange {
    id: ElementId,
    layout: Rc<Vec<DashboardItem>>,
    draw: Draws,
    label: Names,
    arranging: bool,
    palette: Rc<Vec<DashboardWidget>>,
    palette_label: Option<SharedString>,
    end: Option<SharedString>,
    spans: Vec<PanelSpan>,
    removable: bool,
    dense: bool,
    configurable: Rc<dyn Fn(&DashboardItem) -> bool>,
    configure: Option<Configures>,
    change: Option<Layouts>,
    add: Option<Adds>,
}

impl DashboardArrange {
    /// A dashboard to arrange. `label` gives the name of a panel for its tools.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        layout: &[DashboardItem],
        label: impl Fn(&DashboardItem) -> SharedString + 'static,
        draw: impl Fn(&DashboardItem, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            layout: Rc::new(layout.to_vec()),
            draw: Rc::new(move |item, window, cx| draw(item, window, cx).into_any_element()),
            label: Rc::new(label),
            arranging: true,
            palette: Rc::default(),
            palette_label: None,
            end: None,
            spans: PanelSpan::ALL.to_vec(),
            removable: true,
            dense: false,
            configurable: Rc::new(|_| true),
            configure: None,
            change: None,
            add: None,
        }
    }

    /// Whether the user can arrange the panels. When it is off, this is a plain dashboard.
    pub fn arranging(mut self, arranging: bool) -> Self {
        self.arranging = arranging;
        self
    }

    /// The kinds of panel that the user can add. The function is called with a new panel and its
    /// place in the layout.
    pub fn palette(
        mut self,
        widgets: impl IntoIterator<Item = DashboardWidget>,
        add: impl Fn(&DashboardWidget, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.palette = Rc::new(widgets.into_iter().collect());
        self.add = Some(Rc::new(add));
        self
    }

    /// The name of the palette, for a screen reader.
    pub fn palette_label(mut self, words: impl Into<SharedString>) -> Self {
        self.palette_label = Some(words.into());
        self
    }

    /// The text in the place after the last panel, while the user arranges the panels.
    pub fn end_words(mut self, words: impl Into<SharedString>) -> Self {
        self.end = Some(words.into());
        self
    }

    /// The widths in the size menu of a panel. Without widths, there is no menu.
    pub fn spans(mut self, spans: impl IntoIterator<Item = PanelSpan>) -> Self {
        self.spans = spans.into_iter().collect();
        self
    }

    pub fn removable(mut self, removable: bool) -> Self {
        self.removable = removable;
        self
    }

    pub fn dense(mut self, dense: bool) -> Self {
        self.dense = dense;
        self
    }

    /// Adds a button in the head of a panel that opens its options.
    pub fn on_configure(mut self, configure: impl Fn(&DashboardItem, &mut Window, &mut App) + 'static) -> Self {
        self.configure = Some(Rc::new(configure));
        self
    }

    /// Which panels have options. The default is every panel.
    pub fn configurable(mut self, configurable: impl Fn(&DashboardItem) -> bool + 'static) -> Self {
        self.configurable = Rc::new(configurable);
        self
    }

    /// Called with the layout after the user moves, sizes or removes a panel.
    pub fn on_change(mut self, change: impl Fn(&[DashboardItem], &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// What the drags, the keys and the tools of one arranged dashboard act on.
#[derive(Clone)]
struct Desk {
    id: ElementId,
    layout: Rc<Vec<DashboardItem>>,
    palette: Rc<Vec<DashboardWidget>>,
    label: Names,
    state: Entity<Carrying>,
    change: Option<Layouts>,
    add: Option<Adds>,
}

impl Desk {
    fn set(&self, layout: &[DashboardItem], window: &mut Window, cx: &mut App) {
        if let Some(change) = &self.change {
            change(layout, window, cx);
        }
    }

    fn put(&self, what: &What, index: usize, window: &mut Window, cx: &mut App) {
        match what {
            What::Widget(at) => {
                if let (Some(add), Some(widget)) = (&self.add, self.palette.get(*at)) {
                    add(widget, index, window, cx);
                }
            }
            What::Panel(id) => {
                let Some(from) = self.layout.iter().position(|item| item.id == *id) else {
                    return;
                };
                let words = phrase(
                    cx,
                    "dashboardArrange.moved",
                    &[
                        ("panel", (self.label)(&self.layout[from]).into()),
                        ("place", (index + 1).into()),
                        ("count", self.layout.len().into()),
                    ],
                );
                self.state.update(cx, |state, _| state.said = words);
                self.set(&move_item(&self.layout, from, index), window, cx);
            }
        }
    }

    /// Follows a drag over one place: a panel's, or the end's for `None`.
    fn follow(&self, beside: Option<SharedString>, event: &DragMoveEvent<Carried>, cx: &mut App) {
        let carried = event.drag(cx);
        if carried.of != self.id {
            return;
        }
        let at = event.event.position;
        let after = beside.is_none() || at.x > event.bounds.center().x;
        let aim = event.bounds.contains(&at).then(|| {
            let moved = carried.what.moved();
            landing(&self.layout, moved, beside.as_ref(), after).map(|index| Aim {
                beside: beside.clone(),
                after,
                index,
            })
        });
        let state = self.state.read(cx);
        let next = match aim {
            Some(aim) => aim,
            // off this place: only its own line goes
            None if state.aim.as_ref().is_some_and(|aim| aim.beside == beside) => None,
            None => return,
        };
        if state.aim != next {
            self.state.update(cx, |state, cx| {
                state.aim = next;
                cx.notify();
            });
        }
    }

    fn land(&self, carried: &Carried, window: &mut Window, cx: &mut App) {
        if carried.of != self.id {
            return;
        }
        let aim = self.state.update(cx, |state, cx| {
            state.dragged = None;
            cx.notify();
            state.aim.take()
        });
        if let Some(aim) = aim {
            self.put(&carried.what, aim.index, window, cx);
        }
    }

    /// The keys of a grip or a widget: a press picks it up, the arrows carry it, and the next press
    /// puts it down. The arrows alone move a panel a place.
    fn key(&self, what: &What, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let stroke = &event.keystroke;
        if stroke.modifiers.modified() {
            return;
        }
        let picked = self.state.read(cx).picked.clone().filter(|(held, _)| held == what);
        let by = match stroke.key.as_str() {
            "left" | "up" => -1,
            "right" | "down" => 1,
            _ => 0,
        };
        let count = self.layout.len() - usize::from(what.moved().is_some());
        let start = match what {
            What::Panel(id) => self.layout.iter().position(|item| item.id == *id),
            What::Widget(_) => Some(count),
        };
        let Some(start) = start else {
            return;
        };
        let step = |from: usize| from.checked_add_signed(by).filter(|to| *to <= count);
        let picks = matches!(stroke.key.as_str(), "enter" | "space");
        let next = match (&picked, stroke.key.as_str()) {
            (Some((_, at)), _) if by != 0 => Some((what.clone(), step(*at).unwrap_or(*at))),
            (Some((_, at)), _) if picks => {
                if *at != start || what.moved().is_none() {
                    self.put(what, *at, window, cx);
                }
                None
            }
            (Some(_), "escape") => None,
            (None, _) if by != 0 && what.moved().is_some() => {
                if let Some(to) = step(start) {
                    self.put(what, to, window, cx);
                }
                None
            }
            (None, "enter") if what.moved().is_none() => return,
            (None, _) if picks => Some((what.clone(), start)),
            _ => return,
        };
        cx.stop_propagation();
        self.state.update(cx, |state, cx| {
            state.picked = next;
            cx.notify();
        });
    }

    fn carried(&self, what: What, label: SharedString) -> Carried {
        Carried {
            of: self.id.clone(),
            what,
            label,
        }
    }

    /// Makes `el` what a drag of `carried` starts from.
    fn dragged(&self, el: Stateful<Div>, carried: Carried) -> Stateful<Div> {
        let state = self.state.clone();
        let (desk, what) = (self.clone(), carried.what.clone());
        el.on_drag(carried, move |carried, offset, window, cx| {
            let place = state.update(cx, |state, cx| {
                state.dragged = Some(carried.what.clone());
                state.picked = None;
                state.aim = None;
                cx.notify();
                let id = carried.what.moved()?;
                state.boxes.borrow().get(id).copied()
            });
            // gpui draws it where the grip was: a panel's card goes back to the panel's corner
            let (shift, size) = match place {
                Some(place) => (place.origin - (window.mouse_position() - offset), Some(place.size)),
                None => (offset + point(px(12.0), px(12.0)), None),
            };
            let label = carried.label.clone();
            cx.new(|_| Preview { label, shift, size })
        })
        .capture_key_down(move |event, window, cx| desk.key(&what, event, window, cx))
    }
}

/// The card that follows the pointer: a panel's name in its size, a widget's beside the pointer.
struct Preview {
    label: SharedString,
    shift: Point<Pixels>,
    size: Option<Size<Pixels>>,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        div().relative().left(self.shift.x).top(self.shift.y).child(
            div()
                .min_h(px(40.0))
                .map(|el| match self.size {
                    Some(size) => el.w(size.width).h(size.height),
                    None => el.max_w(px(320.0)),
                })
                .px(px(12.0))
                .py(px(10.0))
                .border_1()
                .rounded(t.radius("surface"))
                .elevation(&t, "pop")
                .paint(t.paint("dashboard-arrange.base.rest.preview"))
                .text_color(t.color("card-foreground"))
                .text_role(&t, TextRole::Sm)
                .weight(&t, Weight::Medium)
                .truncate()
                .child(self.label.clone()),
        )
    }
}

/// What every arranged panel's tools are made of.
#[derive(Clone)]
struct Tools {
    desk: Desk,
    spans: Vec<PanelSpan>,
    removable: bool,
    configure: Option<Configures>,
}

impl Tools {
    fn draw(&self, item: &DashboardItem, ink: Option<Hsla>, window: &mut Window, cx: &mut App) -> AnyElement {
        let (desk, label) = (&self.desk, (self.desk.label)(item));
        let id = ElementId::from((desk.id.clone(), item.id.clone()));
        let named = |word: &str| {
            phrase(
                cx,
                &format!("dashboardArrange.{word}"),
                &[("panel", label.clone().into())],
            )
        };
        let (moves, configures, sizes, removes) = (named("move"), named("configure"), named("size"), named("remove"));
        let carried = desk.carried(What::Panel(item.id.clone()), label.clone());
        let button = |name: &'static str, icon: Icon, words: SharedString| {
            IconButton::new((id.clone(), name), icon, words)
                .size(ControlSize::Xs)
                .ink(ink)
        };

        let configure = self.configure.clone().map(|configure| {
            let item = item.clone();
            button("configure", icons::SETTINGS_2, configures)
                .on_click(move |_, window, cx| configure(&item, window, cx))
        });
        let size = (!self.spans.is_empty()).then(|| {
            let rows: Vec<MenuItem> = self
                .spans
                .iter()
                .map(|span| {
                    let (desk, id, span) = (desk.clone(), item.id.clone(), *span);
                    let words = word(cx, &format!("dashboardArrange.spans.{}", span.name()));
                    MenuItem::radio(words, span == item.span, move |_, window, cx| {
                        let mut layout = desk.layout.to_vec();
                        if let Some(item) = layout.iter_mut().find(|item| item.id == id) {
                            item.span = span;
                        }
                        desk.set(&layout, window, cx);
                    })
                })
                .collect();
            let trigger = button("size", icons::STRETCH_HORIZONTAL, sizes);
            Menu::new((id.clone(), "sizes"), rows)
                .align(Align::End)
                .trigger(move |menu, _, cx| trigger.menu(menu.is_open(cx)).on_click(menu.toggles()))
        });
        let remove = self.removable.then(|| {
            let (desk, id) = (desk.clone(), item.id.clone());
            button("remove", icons::X, removes)
                .destructive()
                .on_click(move |_, window, cx| {
                    let layout: Vec<_> = desk.layout.iter().filter(|item| item.id != id).cloned().collect();
                    desk.set(&layout, window, cx);
                })
        });
        row()
            .flex_none()
            .gap(px(2.0))
            .child(self.grip((id.clone(), "grip").into(), moves, carried, ink, window, cx))
            .children(configure)
            .children(size)
            .children(remove)
            .into_any_element()
    }

    fn grip(
        &self,
        id: ElementId,
        name: SharedString,
        carried: Carried,
        ink: Option<Hsla>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = &tokens(window, cx);
        let paint = |state: &str| t.paint(&format!("dashboard-panel.base.{state}.tool"));
        let (mut rest, hover) = (paint("rest"), paint("hover"));
        rest.ink = ink.or(rest.ink);
        let radius = ControlSize::Xs.radius(t);
        let (face, focus) = pressable(id.clone(), name.clone(), window, cx);
        let picked = self.desk.state.read(cx).picked.as_ref();
        let held = picked.is_some_and(|(what, _)| *what == carried.what);
        let face = face
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(t.target(ControlSize::Xs.height(t)))
            // a finger's room around a mark no wider than the tools beside it
            .when(t.phone, |el| el.mr(px(-8.0)))
            .cursor_grab()
            .rounded(radius)
            .paint(if held { hover } else { rest })
            .hover(move |el| el.paint(hover))
            .child(icons::GRIP_VERTICAL.size(px(12.0)))
            .when_some(paint("focus").outline.filter(|_| focus.visible), |el, outline| {
                el.child(ring(outline, radius, px(0.0)))
            });
        Tooltip::new(name)
            .on(
                (id, "words"),
                focus.visible && !held,
                self.desk.dragged(face, carried),
                window,
                cx,
            )
            .into_any_element()
    }
}

/// A widget of the palette: dragged to a place, or pressed to add it at the end.
fn chip(desk: &Desk, at: usize, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
    let widget = &desk.palette[at];
    let paint = |state: &str| t.paint(&format!("dashboard-arrange.base.{state}.widget"));
    let hover = paint("hover");
    let radius = t.radius("control");
    let id = ElementId::from((desk.id.clone(), SharedString::from(format!("widget {}", widget.id))));
    let name = phrase(cx, "dashboardArrange.add", &[("widget", widget.label.clone().into())]);
    let (face, focus) = pressable(id.clone(), name.clone(), window, cx);
    let adds = desk.clone();
    let face = face
        .flex()
        .flex_none()
        .items_center()
        .h(t.target(px(32.0)))
        .px(px(10.0))
        .gap(px(6.0))
        .border_1()
        .rounded(radius)
        .cursor_grab()
        .text_role(t, TextRole::Sm)
        .paint(paint("rest"))
        .hover(move |el| el.paint(hover))
        .children(
            widget
                .icon
                .map(|icon| icon.size(px(16.0)).ink(t.color("muted-foreground"))),
        )
        .child(widget.label.clone())
        .when_some(paint("focus").outline.filter(|_| focus.visible), |el, outline| {
            el.child(ring(outline, radius, px(1.0)))
        })
        .on_click(move |_, window, cx| adds.put(&What::Widget(at), adds.layout.len(), window, cx));
    let carried = desk.carried(What::Widget(at), widget.label.clone());
    Tooltip::new(name)
        .on((id, "words"), false, desk.dragged(face, carried), window, cx)
        .into_any_element()
}

impl RenderOnce for DashboardArrange {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = window.use_keyed_state((self.id.clone(), "carrying"), cx, |_, _| Carrying::default());
        let desk = Desk {
            id: self.id.clone(),
            layout: self.layout.clone(),
            palette: self.palette.clone(),
            label: self.label.clone(),
            state,
            change: self.change.clone(),
            add: self.add.clone(),
        };
        let paint = |state: &str, piece: &str| t.paint(&format!("dashboard-arrange.base.{state}.{piece}"));
        let showing = self.arranging && !self.palette.is_empty();
        let chips: Vec<AnyElement> = if showing {
            (0..self.palette.len())
                .map(|at| chip(&desk, at, &t, window, cx))
                .collect()
        } else {
            Vec::new()
        };

        // a panel let go outside the dashboard drops on nothing that would say so
        if !cx.has_active_drag() && desk.state.read(cx).dragged.is_some() {
            desk.state.update(cx, |state, _| {
                state.dragged = None;
                state.aim = None;
            });
        }
        let now = desk.state.read(cx);
        let dragged = now.dragged.clone();
        let (carried, aim) = match (&dragged, &now.picked) {
            (Some(what), _) => (Some(what.clone()), now.aim.clone()),
            (None, Some((what, at))) => (Some(what.clone()), aim_at(&self.layout, what.moved(), *at)),
            (None, None) => (None, None),
        };
        let said = now.said.clone();

        let tools = Tools {
            desk: desk.clone(),
            spans: self.spans.clone(),
            removable: self.removable,
            configure: self.configure.clone(),
        };
        let mut grid = DashboardGrid::new((self.id.clone(), "grid")).dense(self.dense);
        for item in self.layout.iter() {
            let mut panel = (self.draw)(item, window, cx);
            let mut place = div()
                .id((self.id.clone(), SharedString::from(format!("place {}", item.id))))
                .relative()
                .flex()
                .flex_1()
                .min_w_0();
            if self.arranging {
                let mut tools = tools.clone();
                tools.configure = tools.configure.filter(|_| (self.configurable)(item));
                let held = item.clone();
                panel = within(
                    Arranged {
                        draw: Rc::new(move |ink, window, cx| tools.draw(&held, ink, window, cx)),
                        drawn: Rc::default(),
                    },
                    panel,
                )
                .into_any_element();
                let (boxes, key) = (desk.state.read(cx).boxes.clone(), item.id.clone());
                let stands = canvas(
                    move |bounds, _, _| {
                        boxes.borrow_mut().insert(key, bounds);
                    },
                    |_, _, _, _| {},
                );
                let (follows, id) = (desk.clone(), item.id.clone());
                let lost = carried.as_ref().and_then(What::moved) == Some(&item.id);
                let line = aim.as_ref().filter(|aim| aim.beside.as_ref() == Some(&item.id));
                let outline = paint("arranging", "place").outline;
                place = place
                    .child(stands.absolute().inset_0())
                    .on_drag_move(move |event, _, cx| follows.follow(Some(id.clone()), event, cx))
                    .when(lost, |el| el.opacity(0.4))
                    .when_some(outline, |el, outline| {
                        el.child(ring(outline, t.radius("surface"), px(0.0)).border_dashed())
                    })
                    .children(line.map(|aim| {
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .w(px(2.0))
                            .map(|el| {
                                if aim.after {
                                    el.right(px(-6.0))
                                } else {
                                    el.left(px(-6.0))
                                }
                            })
                            .rounded(px(1.0))
                            .paint(paint("aimed", "aim"))
                    }));
            }
            grid = grid.panel(item.span, place.child(panel));
        }
        if showing {
            let aimed = aim.as_ref().is_some_and(|aim| aim.beside.is_none());
            let follows = desk.clone();
            grid = grid.panel(
                PanelSpan::Full,
                row()
                    .id((self.id.clone(), "end"))
                    .flex_1()
                    .min_h(px(56.0))
                    .justify_center()
                    .gap(px(6.0))
                    .border_1()
                    .border_dashed()
                    .rounded(t.radius("surface"))
                    .text_role(&t, TextRole::Sm)
                    .paint(paint(if aimed { "aimed" } else { "rest" }, "end"))
                    .on_drag_move(move |event, _, cx| follows.follow(None, event, cx))
                    .child(icons::PLUS.size(px(16.0)))
                    .child(self.end.unwrap_or_else(|| word(cx, "dashboardArrange.end"))),
            );
        }
        // what is picked up is put back once the focus goes elsewhere
        let around = focus((self.id.clone(), "around"), window, cx).handle;
        if desk.state.read(cx).picked.is_some() && !around.contains_focused(window, cx) {
            let state = desk.state.clone();
            window.defer(cx, move |_, cx| {
                state.update(cx, |state, cx| {
                    state.picked = None;
                    cx.notify();
                })
            });
        }
        let lands = desk;
        col()
            .id(self.id)
            .track_focus(&around)
            .w_full()
            .min_w_0()
            .gap(px(12.0))
            .when(self.arranging, |el| {
                el.on_drop(move |carried: &Carried, window, cx| lands.land(carried, window, cx))
            })
            .when(showing, |el| {
                el.child(
                    row()
                        .id("palette")
                        .role(Role::List)
                        .aria_label(
                            self.palette_label
                                .unwrap_or_else(|| word(cx, "dashboardArrange.palette")),
                        )
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(chips),
                )
            })
            .child(grid)
            .child(spoken("said", said))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Vec<DashboardItem> {
        ["runs", "queue", "latency"]
            .map(|id| DashboardItem::new(id, PanelSpan::Third))
            .to_vec()
    }

    fn ids(layout: &[DashboardItem]) -> Vec<&str> {
        layout.iter().map(|item| item.id.as_ref()).collect()
    }

    #[test]
    fn a_panel_dropped_beside_itself_goes_nowhere() {
        let (layout, runs) = (layout(), SharedString::from("runs"));
        let land = |beside: &str, after| landing(&layout, Some(&runs), Some(&beside.to_owned().into()), after);
        assert_eq!(land("queue", false), None);
        assert_eq!(land("queue", true), Some(1));
        assert_eq!(land("latency", true), Some(2));
        assert_eq!(land("gone", true), None);
        assert_eq!(landing(&layout, Some(&"latency".into()), None, true), None);
    }

    #[test]
    fn a_widget_lands_among_every_panel() {
        let layout = layout();
        assert_eq!(landing(&layout, None, Some(&"runs".into()), false), Some(0));
        assert_eq!(landing(&layout, None, Some(&"runs".into()), true), Some(1));
        assert_eq!(landing(&layout, None, None, true), Some(3));
    }

    #[test]
    fn what_the_keyboard_carries_aims_before_the_panel_there() {
        let (layout, runs) = (layout(), SharedString::from("runs"));
        let beside = |moved, at| aim_at(&layout, moved, at).map(|aim| (aim.beside, aim.after));
        assert_eq!(beside(Some(&runs), 0), None);
        assert_eq!(beside(Some(&runs), 1), Some((Some("latency".into()), false)));
        assert_eq!(beside(Some(&runs), 2), Some((Some("latency".into()), true)));
        assert_eq!(beside(None, 3), Some((None, true)));
    }

    #[test]
    fn a_moved_panel_takes_its_new_place() {
        assert_eq!(ids(&move_item(&layout(), 0, 2)), ["queue", "latency", "runs"]);
        assert_eq!(ids(&move_item(&layout(), 2, 0)), ["latency", "runs", "queue"]);
    }
}
