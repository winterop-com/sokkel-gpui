//! The map: its background, its parts, its corners with the controls, and how the pointer, the
//! wheel and the keyboard move it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, CursorStyle, DispatchPhase, ElementId, Entity, Hitbox, HitboxBehavior, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, Role, ScrollDelta,
    ScrollEvent, SharedString, Size, Window, canvas, div, point, prelude::*, px,
};
use sokkel_gpui::parts::{nearest_toward, pressable};
use sokkel_gpui::{
    Align, Button, ControlSize, Layer, Lead, Menu, MenuItem, PaintExt, Side, TextExt, TextRole, Tokens, col, focus,
    focus_inside, focus_outline, held_focus, icons, in_the_dark, open_link, over_window, phrase, probe, ring, row,
    spinner, spoken, tokens, word,
};

use crate::control::{Heard, Joined};
use crate::geodesy::joined_bounds;
use crate::layer::{Crowd, Drawn, MapFrame, MapPress};
use crate::paint::Brush;
use crate::state::{Press, is_drag};
use crate::streets::Look;
use crate::tiles::Standing;
use crate::{
    Basemap, Credit, MapButton, MapCorner, MapHit, MapImage, MapPart, MapState, MapStop, Position, PressPhase,
    Projection, ZoomPitch,
};

/// The controls that a map shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapControls {
    pub zoom: bool,
    pub fit: bool,
    pub full_screen: bool,
    /// The button that changes the flat map to a globe and back.
    pub globe: bool,
    /// The button that saves a picture of the map, with the name from [`MapView::file`].
    pub export: bool,
}

impl Default for MapControls {
    fn default() -> Self {
        Self {
            zoom: true,
            fit: true,
            full_screen: true,
            globe: false,
            export: false,
        }
    }
}

impl MapControls {
    pub fn none() -> Self {
        Self {
            zoom: false,
            fit: false,
            full_screen: false,
            globe: false,
            export: false,
        }
    }
}

/// A map that fills its container. The app holds its [`MapState`]. [`MapView::with`] adds the parts
/// on the map, which are drawn in the order of the calls.
#[derive(IntoElement)]
pub struct MapView {
    state: Entity<MapState>,
    label: SharedString,
    basemaps: Vec<Basemap>,
    fallback: Option<Basemap>,
    basemap_opacity: f32,
    label_scale: f32,
    lean: Option<ZoomPitch>,
    parts: Vec<Box<dyn MapPart>>,
    controls: MapControls,
    notes: Vec<SharedString>,
    unreadable: usize,
    height: Option<Pixels>,
    framed: bool,
    interactive: bool,
    turns: bool,
    file: SharedString,
    pressed: Option<Heard<Position>>,
}

impl MapView {
    /// A map. `label` tells a screen reader what the map shows.
    pub fn new(state: &Entity<MapState>, label: impl Into<SharedString>) -> Self {
        Self {
            state: state.clone(),
            label: label.into(),
            basemaps: Vec::new(),
            fallback: None,
            basemap_opacity: 1.0,
            label_scale: 1.0,
            lean: None,
            parts: Vec::new(),
            controls: MapControls::default(),
            notes: Vec::new(),
            unreadable: 0,
            height: None,
            framed: true,
            interactive: true,
            turns: true,
            file: "map".into(),
            pressed: None,
        }
    }

    pub fn state(&self) -> &Entity<MapState> {
        &self.state
    }

    /// Adds a basemap to choose from. The first one shows until the user chooses another. Without a
    /// basemap, the map shows the countries of the world.
    pub fn basemap(mut self, basemap: Basemap) -> Self {
        self.basemaps.push(basemap);
        self
    }

    /// The basemap in place of the chosen one while none of its tiles are available, such as
    /// [`Basemap::world`], which needs no network.
    pub fn fallback(mut self, basemap: Basemap) -> Self {
        self.fallback = Some(basemap);
        self
    }

    /// Gives the map more pitch at a higher zoom. `ZoomPitch::default()` is from zoom 10 to 14.
    /// Without it, the view is from directly above. The tiles of a map with pitch are slightly less
    /// sharp, as on a turned map.
    pub fn pitch_with_zoom(mut self, pitch: impl Into<Option<ZoomPitch>>) -> Self {
        self.lean = pitch.into();
        self
    }

    /// The opacity of the basemap above the background, from 0 to 1. At 0, the map requests no
    /// tiles and shows no credits.
    pub fn basemap_opacity(mut self, opacity: f32) -> Self {
        self.basemap_opacity = opacity.clamp(0.0, 1.0);
        self
    }

    /// The scale of the place names on a street map, where 1 is the usual size. Use a larger scale
    /// on a wall display that people read from a distance.
    pub fn label_scale(mut self, scale: f32) -> Self {
        self.label_scale = if scale.is_finite() { scale.clamp(0.5, 4.0) } else { 1.0 };
        self
    }

    pub fn with(mut self, part: impl MapPart) -> Self {
        self.parts.push(Box::new(part));
        self
    }

    pub fn controls(mut self, controls: MapControls) -> Self {
        self.controls = controls;
        self
    }

    /// A line below the map about its content.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// The number of things that the app could not read. The line below the map shows it together
    /// with those of the layers.
    pub fn unreadable(mut self, count: usize) -> Self {
        self.unreadable = count;
        self
    }

    /// The height of the map. Without it, the map fills its parent.
    pub fn height(mut self, height: impl Into<Pixels>) -> Self {
        self.height = Some(height.into());
        self
    }

    /// Whether the map has its own border and corners.
    pub fn framed(mut self, framed: bool) -> Self {
        self.framed = framed;
        self
    }

    /// Whether the pointer and the keys move the map.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// The file name of a saved picture, without the extension. The default is "map".
    pub fn file(mut self, name: impl Into<SharedString>) -> Self {
        self.file = name.into();
        self
    }

    /// Called with the position of a press on the map, with or without a thing there. It is not
    /// called when a tool takes the presses.
    pub fn on_press(mut self, press: impl Fn(&Position, &mut Window, &mut App) + 'static) -> Self {
        self.pressed = Some(Rc::new(press));
        self
    }

    /// Whether a drag with the right button, or with Control, turns the map.
    pub fn turns(mut self, turns: bool) -> Self {
        self.turns = turns;
        self
    }
}

impl RenderOnce for MapView {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = self.state.clone();
        if self.basemaps.is_empty() {
            self.basemaps.push(Basemap::world());
        }
        let chosen = state.read(cx).basemap().cloned();
        let shown = chosen
            .and_then(|id| self.basemaps.iter().position(|one| one.id == id))
            .unwrap_or(0);
        // the chosen ground is still asked for, and comes back when a tile of it does
        let gone = |state: &MapState| {
            let (one, map) = (&self.basemaps[shown], state.projection()?);
            Some(state.tiles.standing(&one.id, &map, one.deepest()?) == Standing::Failed)
        };
        if gone(state.read(cx)) != Some(true) {
            self.fallback = None;
        }
        let dark = self.fallback.as_ref().unwrap_or(&self.basemaps[shown]).is_dark();
        let full = state.read(cx).is_full();
        let height = self.height;
        let radius = t.radius("surface");
        let framed = self.framed && !full;

        let mut lines = self.notes.clone();
        let unreadable = self.unreadable + self.parts.iter().map(|part| part.unreadable()).sum::<usize>();
        if unreadable > 0 {
            lines.push(phrase(cx, "map.unreadable", &[("count", unreadable.into())]));
        }
        let id = ElementId::from(("map", state.entity_id()));
        let label = self.label.clone();
        let full_state = state.clone();
        let map = self;
        let ground = over_box(move |bounds, window, cx| {
            // under a dark ground that covers less than the map, as outlines do, it is dark too
            let under = dark.then(|| tokens(window, cx).color("card"));
            let ground = map.ground(shown, bounds, window, cx);
            div()
                .size_full()
                .when_some(under, |under, color| under.bg(color))
                .child(ground)
        });
        let map = col()
            .id(id.clone())
            .role(Role::Region)
            .aria_label(label)
            .relative()
            .size_full()
            .when(height.is_none(), |map| map.min_h(px(256.0)))
            .bg(t.color("card"))
            .when(framed, |map| {
                map.border_1().border_color(t.color("border")).rounded(radius)
            })
            .overflow_hidden()
            .child(div().relative().flex_1().min_h_0().w_full().child(if dark {
                in_the_dark(ground, cx).into_any_element()
            } else {
                ground.into_any_element()
            }))
            .when(!lines.is_empty(), |map| {
                map.child(
                    col()
                        .flex_none()
                        .gap(px(2.0))
                        .border_t_1()
                        .border_color(t.color("border"))
                        .px(px(12.0))
                        .py(px(6.0))
                        .text_role(&t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .children(lines.into_iter().map(|line| div().child(line))),
                )
            });
        let place = div().w_full().map(|place| match height {
            Some(height) => place.h(height).flex_none(),
            None => place.h_full(),
        });
        if full {
            let state = full_state;
            place.child(over_window(Layer::Dialog, move |size, window, cx| {
                let held = held_focus(id.clone(), window, cx);
                state.update(cx, |state, _| state.held = Some(held.clone()));
                let map = map.w(size.width).h(size.height).occlude();
                focus_inside(id, &held, map)
            }))
        } else {
            place.child(map)
        }
    }
}

/// An element built once its box on the screen is known, and filling it.
fn over_box<E: IntoElement>(
    build: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> E + 'static,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let mut child = build(bounds, window, cx).into_any_element();
            child.layout_as_root(bounds.size.map(gpui::AvailableSpace::Definite), window, cx);
            child.prepaint_at(bounds.origin, window, cx);
            child
        },
        |_, mut child: AnyElement, window, cx| child.paint(window, cx),
    )
    .size_full()
}

/// What the map's own presses need of the frame they fall on.
struct Reach {
    state: Entity<MapState>,
    hits: Vec<Rc<dyn Fn(Point<Pixels>) -> Option<MapHit>>>,
    takes: Option<Rc<dyn Fn(&MapPress, &mut Window, &mut App)>>,
    tap: Option<Rc<dyn Fn(Position, &mut Window, &mut App)>>,
    pressed: Option<Heard<Position>>,
    watches: bool,
    turns: bool,
    map: Projection,
    focus: gpui::FocusHandle,
}

impl Reach {
    fn hit(&self, at: Point<Pixels>) -> Option<MapHit> {
        if self.takes.is_some() || self.tap.is_some() {
            return None;
        }
        self.hits.iter().find_map(|hit| hit(at))
    }

    /// A press at `at`: what lies there acts or is selected.
    fn choose(&self, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
        match self.hit(at) {
            Some(MapHit { act: Some(act), .. }) => act(window, cx),
            hit => self.state.update(cx, |state, cx| {
                state.select(hit.map(|hit| hit.group.unwrap_or(hit.id)), cx)
            }),
        }
    }
}

impl MapView {
    fn ground(
        self,
        shown: usize,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let state = self.state;
        let still = cx.reduce_motion();
        let data = joined_bounds(self.parts.iter().filter_map(|part| part.bounds()));
        let chosen = self.basemaps[shown].clone();
        let basemap = self.fallback.clone().unwrap_or_else(|| chosen.clone());
        let look = Look::new(&t, window.scale_factor());
        let (moving, now) = state.update(cx, |state, cx| {
            state.lean = self.lean;
            let moving = state.step(bounds, data, still, cx);
            if self.basemap_opacity > 0.0 {
                state.ask(&chosen, &look, window, cx);
            }
            (moving, state.now(cx))
        });
        let map = state.read(cx).projection();
        let map = map.unwrap_or_else(|| Projection::new(state.read(cx).camera(), bounds));
        let mut frame = MapFrame {
            map,
            t: t.clone(),
            state: state.clone(),
            selected: state.read(cx).selected().cloned(),
            hovered: state.read(cx).hovered.clone(),
            pointer: state.read(cx).pointer,
            now,
            still,
            labels: Crowd::default(),
            moving,
        };

        // a part is drawn after those whose labels its own keep clear of, and stands where it was given
        let mut parts: Vec<_> = self.parts.into_iter().enumerate().collect();
        parts.sort_by_key(|(_, part)| part.rank());
        let mut drawn: Vec<(usize, Drawn)> = parts
            .into_iter()
            .map(|(i, part)| {
                let drawn = window.with_id(("part", i), |window| part.draw(&mut frame, window, cx));
                (i, drawn)
            })
            .collect();
        drawn.sort_by_key(|(i, _)| *i);
        let named = basemap
            .streets_deepest()
            .filter(|_| self.basemap_opacity > 0.0)
            .map(|deepest| {
                let streets = state.read(cx).streets.clone();
                streets.named(deepest, self.label_scale, &mut frame, &look, window)
            });
        // what it followed is no longer there to follow
        frame.moving |= state.update(cx, |state, cx| state.unfollow(cx));
        if frame.moving {
            window.request_animation_frame();
        }

        let mut under = Vec::new();
        let mut over = Vec::new();
        let mut elements = Vec::new();
        let mut top = Vec::new();
        let mut hits = Vec::new();
        let mut stops = Vec::new();
        let mut takes = None;
        let mut tap = None;
        let mut heard = Vec::new();
        let mut watches = false;
        let mut corners: [Vec<AnyElement>; 4] = Default::default();
        if let Some(controls) = controls(&state, self.controls, &self.file, cx) {
            corners[MapCorner::TopRight as usize].extend(controls);
        }
        if self.basemaps.len() > 1 {
            let switcher = switcher(&state, &self.basemaps, &chosen.id, cx);
            corners[MapCorner::TopRight as usize].push(switcher.into_any_element());
        }
        for (_, part) in drawn {
            under.push((part.ink, part.paint));
            over.extend(part.over);
            elements.extend(part.elements);
            top.extend(part.top);
            hits.extend(part.hit);
            stops.extend(part.stops);
            takes = part.press.or(takes);
            tap = part.tap.or(tap);
            heard.extend(part.keys);
            watches |= part.watches;
            for (corner, element) in part.corners {
                corners[corner as usize].push(element);
            }
        }
        hits.reverse();

        let opacity = self.basemap_opacity;
        let bare = opacity <= 0.0;
        let credits = if bare { Vec::new() } else { basemap.credits().to_vec() };
        let standing = basemap
            .deepest()
            .filter(|_| !bare)
            .map(|deepest| state.read(cx).tiles.standing(&basemap.id, &map, deepest));
        let focus = focus("map", window, cx);
        let held = state.update(cx, |state, _| state.held.take());
        if held.is_some_and(|held| held.is_focused(window)) {
            // over the whole window the keys are the map's from the start
            window.focus(&focus.handle, cx);
        }
        let reach = Rc::new(Reach {
            state: state.clone(),
            hits,
            takes,
            tap,
            pressed: self.pressed.clone(),
            watches,
            turns: self.turns,
            map,
            focus: focus.handle.clone(),
        });
        let interactive = self.interactive;
        stops.retain(|stop: &MapStop| bounds.contains(&stop.at));
        let stop = keyboard_stop(
            stops,
            &reach,
            bounds,
            self.turns && interactive,
            interactive,
            &t,
            window,
            cx,
        );
        let ground = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            {
                let (state, t) = (state.clone(), t.clone());
                let said: Vec<_> = credits.iter().map(|credit| credit.label.clone()).collect();
                move |_, hitbox, window, cx| {
                    let (mut tiles, land) =
                        state.update(cx, |state, _| (std::mem::take(&mut state.tiles), state.land.clone()));
                    let asked = state.update(cx, |state, _| std::mem::take(&mut state.asked_for));
                    let mut brush = Brush::new(window, cx);
                    brush.kept = (!asked.is_empty()).then(Vec::new);
                    basemap.paint(&map, opacity, &mut tiles, &land, &t, &mut brush);
                    state.update(brush.cx, |state, _| state.tiles = tiles);
                    for (ink, paint) in under {
                        if let Some(ink) = ink {
                            ink(&mut brush);
                        }
                        if let Some(paint) = paint {
                            paint(brush.window, brush.cx);
                        }
                    }
                    if let Some(marks) = brush.kept.take() {
                        let image = MapImage::new(&marks, map.bounds, &said, &t, window);
                        for one in asked {
                            one.send(image.clone()).ok();
                        }
                    }
                    if let Some(named) = named {
                        named(window, cx);
                    }
                    for paint in over {
                        paint(window, cx);
                    }
                    listen(reach, hitbox, interactive, window, cx);
                }
            },
        )
        .absolute()
        .inset_0();

        let keys_of = state.clone();
        let turns = self.turns;
        let own = focus.handle.clone();
        let keys = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let key = event.keystroke.key.as_str();
            let here = own.is_focused(window);
            let left = (here || key == "escape") && heard.iter().rev().any(|take| take(key, window, cx));
            if key == "escape" {
                let full = !left && keys_of.read(cx).is_full();
                if full {
                    keys_of.update(cx, |state, cx| state.set_full(false, cx));
                }
                if left || full {
                    cx.stop_propagation();
                }
                return;
            }
            if left || (interactive && here && keys_of.update(cx, |state, cx| pressed(event, state, turns, cx))) {
                cx.stop_propagation();
            }
        };

        let bottom = px(if credits.is_empty() { 12.0 } else { 28.0 });
        let credits: Vec<_> = credits
            .into_iter()
            .map(|credit| written(credit, &t, window, cx))
            .collect();
        let reaches: Rc<Cell<[Option<Size<Pixels>>; 4]>> = Rc::default();
        // after the corners are laid out, so the next frame's fit keeps clear of them
        let told = {
            let (reaches, state) = (reaches.clone(), state.clone());
            let tell = move |_: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                let corners = reaches.get();
                window.defer(cx, move |_, cx| {
                    state.update(cx, |state, cx| {
                        if state.hold_corners(corners) {
                            cx.notify();
                        }
                    });
                });
            };
            canvas(tell, |_, _, _, _| {}).absolute().size_0()
        };
        let widest = (bounds.size.width - px(24.0)).max(px(0.0));
        div()
            .id("ground")
            .role(Role::Application)
            .aria_label(self.label)
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(t.color("foreground"))
            .text_role(&t, TextRole::Body)
            .track_focus(&focus.handle.clone().tab_stop(interactive))
            .on_key_down(keys)
            .child(ground)
            .children(stop)
            .children(elements)
            .children(standing.and_then(|standing| waiting(standing, &state, &t, cx)))
            .children(MapCorner::ALL.map(|corner| {
                let elements = std::mem::take(&mut corners[corner as usize]);
                let reaches = reaches.clone();
                let measure = move |held: Bounds<Pixels>, _: &mut Window, _: &mut App| {
                    let wide = if corner.left() {
                        held.right() - bounds.left()
                    } else {
                        bounds.right() - held.left()
                    };
                    let tall = if corner.top() {
                        held.bottom() - bounds.top()
                    } else {
                        bounds.bottom() - held.top()
                    };
                    let mut all = reaches.get();
                    all[corner as usize] = Some(gpui::size(wide, tall));
                    reaches.set(all);
                };
                let ruler = canvas(measure, |_, _, _, _| {}).absolute().inset_0();
                col()
                    .absolute()
                    .gap(px(8.0))
                    .max_w(widest)
                    .map(|c| {
                        if corner.top() {
                            c.top(px(12.0))
                        } else {
                            c.bottom(bottom)
                        }
                    })
                    .map(|c| {
                        if corner.left() {
                            c.left(px(12.0)).items_start()
                        } else {
                            c.right(px(12.0)).items_end()
                        }
                    })
                    .when(!elements.is_empty(), |c| c.child(ruler))
                    .children(elements)
            }))
            .child(told)
            .when(!credits.is_empty(), |map| {
                map.child(
                    row()
                        .absolute()
                        .right_0()
                        .bottom_0()
                        .max_w_full()
                        .gap(px(4.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .rounded_tl(t.length("radius-sm"))
                        .bg(t.color_at("card", 0.85))
                        .px(px(6.0))
                        .py(px(2.0))
                        .text_role(&t, TextRole::TwoXs)
                        .text_color(t.color("muted-foreground"))
                        .children(credits),
                )
            })
            .children(top)
            .when(focus.visible, |map| {
                // drawn inside, since the map cuts what lies past its edge
                let mut outline = focus_outline(&t);
                outline.offset = -outline.width;
                map.child(ring(outline, t.radius("surface"), px(0.0)))
            })
    }
}

/// Who a map's data comes from, a link when there is somewhere to go.
fn written(credit: Credit, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
    let label = credit.label;
    let Some(href) = credit.href else {
        return div().child(label).into_any_element();
    };
    let ink = t.color("foreground");
    let focus = focus(label.clone(), window, cx);
    div()
        .id(label.clone())
        .role(Role::Link)
        .aria_label(label.clone())
        .relative()
        .occlude()
        .cursor_pointer()
        .track_focus(&focus.handle.clone().tab_stop(true))
        .hover(move |one| one.text_color(ink).underline())
        .on_click(move |_, window, cx| open_link(&href, window, cx))
        .child(probe(label.clone()))
        .child(label)
        .when(focus.visible, |one| {
            // the line cuts what lies past it
            let mut outline = focus_outline(t);
            outline.offset = -outline.width;
            one.child(ring(outline, t.length("radius-sm"), px(0.0)))
        })
        .into_any_element()
}

/// What the ground says while nothing of it is there.
fn waiting(standing: Standing, state: &Entity<MapState>, t: &Tokens, cx: &App) -> Option<AnyElement> {
    let middle = || {
        col()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .text_color(t.color("muted-foreground"))
    };
    match standing {
        Standing::Shown => None,
        Standing::Waiting => Some(
            middle()
                .child(spoken("loading", word(cx, "map.loading")).around(spinner("spinner", px(16.0))))
                .into_any_element(),
        ),
        Standing::Failed => {
            let state = state.clone();
            Some(
                middle()
                    .text_role(t, TextRole::Sm)
                    .child(word(cx, "map.failed"))
                    .child(
                        Button::new("retry", word(cx, "map.retry"))
                            .outline()
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                state.update(cx, |state, cx| {
                                    state.tiles.retry();
                                    cx.notify();
                                })
                            }),
                    )
                    .into_any_element(),
            )
        }
    }
}

type Do = fn(&mut MapState, &mut gpui::Context<MapState>);

fn controls(state: &Entity<MapState>, shown: MapControls, file: &SharedString, cx: &App) -> Option<Vec<AnyElement>> {
    let t_of = state.clone();
    let button = |id: &'static str, label: SharedString, icon, act: Do| {
        let state = t_of.clone();
        MapButton::new(id, label, icon).on_click(move |_, _, cx| state.update(cx, act))
    };
    let mut group = Vec::new();
    if shown.zoom {
        group.push(button("zoom-in", word(cx, "map.zoomIn"), icons::PLUS, |state, cx| {
            state.zoom_by(1.0, cx)
        }));
        group.push(button(
            "zoom-out",
            word(cx, "map.zoomOut"),
            icons::MINUS,
            |state, cx| state.zoom_by(-1.0, cx),
        ));
    }
    if shown.fit {
        group.push(button("fit", word(cx, "map.fit"), icons::LOCATE_FIXED, |state, cx| {
            state.fit(cx)
        }));
    }
    let last = group.len().saturating_sub(1);
    let mut all = Vec::new();
    if last > 0 {
        all.push(
            Group(
                group
                    .into_iter()
                    .enumerate()
                    .map(|(i, button)| {
                        button.joined(match i {
                            0 => Joined::First,
                            i if i == last => Joined::Last,
                            _ => Joined::Middle,
                        })
                    })
                    .collect(),
            )
            .into_any_element(),
        );
    } else {
        all.extend(group.into_iter().map(IntoElement::into_any_element));
    }
    if shown.globe {
        let (label, icon) = if state.read(cx).is_globe() {
            ("map.flat", icons::MAP)
        } else {
            ("map.globe", icons::GLOBE)
        };
        all.push(
            button("globe", word(cx, label), icon, |state, cx| {
                state.set_globe(!state.is_globe(), cx)
            })
            .into_any_element(),
        );
    }
    if shown.full_screen {
        let (label, icon) = if state.read(cx).is_full() {
            ("map.exitFullscreen", icons::SHRINK)
        } else {
            ("map.fullscreen", icons::EXPAND)
        };
        all.push(
            button("full-screen", word(cx, label), icon, |state, cx| {
                state.set_full(!state.is_full(), cx)
            })
            .into_any_element(),
        );
    }
    if shown.export {
        let (state, file) = (state.clone(), file.clone());
        let save = MapButton::new("export", word(cx, "map.export"), icons::DOWNLOAD).on_click(move |_, _, cx| {
            let (picture, file) = (state.update(cx, |state, cx| state.picture(cx)), file.clone());
            cx.spawn(async move |cx| {
                let saved = match picture.await {
                    Ok(picture) => cx.update(|cx| picture.save(&file, cx)).await,
                    Err(error) => Err(error),
                };
                if let Err(error) = saved {
                    log::warn!("the picture of the map was not saved: {error:#}");
                }
            })
            .detach();
        });
        all.push(save.into_any_element());
    }
    (!all.is_empty()).then_some(all)
}

/// Buttons set against each other, with one shadow.
#[derive(IntoElement)]
struct Group(Vec<MapButton>);

impl RenderOnce for Group {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        col()
            .rounded(t.radius("control").min(px(12.0)))
            .elevation(&t, "surface")
            .children(self.0)
    }
}

fn switcher(
    state: &Entity<MapState>,
    basemaps: &[Basemap],
    shown: &SharedString,
    cx: &App,
) -> impl IntoElement + use<> {
    let label = word(cx, "map.basemap");
    let mut items = vec![MenuItem::label(label.clone())];
    items.extend(basemaps.iter().map(|one| {
        let (state, id, look) = (state.clone(), one.id.clone(), one.clone());
        MenuItem::radio(one.name.clone(), one.id == *shown, move |_, _, cx| {
            state.update(cx, |state, cx| state.choose_basemap(id.clone(), cx))
        })
        .lead(Lead::picture(move || Swatch(look.clone())))
    }));
    Menu::new("basemap", items)
        .side(Side::Left)
        .align(Align::Start)
        .trigger(move |menu, _, cx| {
            MapButton::new("basemap-button", label, icons::LAYERS)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

#[derive(IntoElement)]
struct Swatch(Basemap);

impl RenderOnce for Swatch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.swatch(&tokens(window, cx))
    }
}

/// The side of what the keyboard is at a thing on the map by.
const STOP: f32 = 28.0;

/// What the keyboard comes to the things on the map by: one stop in the tab order after the map
/// itself, at the thing it was at last or the one nearest the middle, which the arrows take on to the
/// next that way. With none that way they move the map, as they do on the map itself.
#[allow(clippy::too_many_arguments)]
fn keyboard_stop(
    stops: Vec<MapStop>,
    reach: &Rc<Reach>,
    bounds: Bounds<Pixels>,
    turns: bool,
    moves: bool,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Option<impl IntoElement + use<>> {
    if reach.takes.is_some() || reach.tap.is_some() {
        return None;
    }
    let state = reach.state.clone();
    let place = |stop: &MapStop| stop.at.map(f32::from);
    let middle = bounds.center().map(f32::from);
    let far = |stop: &&MapStop| {
        let by = place(stop) - middle;
        by.x.hypot(by.y)
    };
    let last = state.read(cx).stop.clone();
    let now = stops
        .iter()
        .find(|stop| last.as_ref() == Some(&stop.id))
        .or_else(|| stops.iter().min_by(|a, b| far(a).total_cmp(&far(b))))?
        .clone();
    let (el, focus) = pressable("stop", now.name.clone(), window, cx);
    let selected = state.read(cx).selected() == Some(&now.id);
    let corner = now.at - bounds.origin - point(px(STOP / 2.0), px(STOP / 2.0));
    let (here, at) = (reach.clone(), now.at);
    let el = el
        .aria_selected(selected)
        .cursor_default()
        .absolute()
        .left(corner.x)
        .top(corner.y)
        .size(px(STOP))
        // the ground hears the pointer
        .on_click(move |event, window, cx| {
            if event.is_keyboard() {
                here.choose(at, window, cx);
            }
        })
        .when(focus.visible, |el| {
            el.child(ring(focus_outline(t), px(STOP / 2.0), px(0.0)))
        });
    let map = reach.focus.clone();
    Some(el.on_key_down(move |event: &KeyDownEvent, window, cx| {
        let way = match event.keystroke.key.as_str() {
            _ if event.keystroke.modifiers.modified() => None,
            "left" => Some(point(-1.0, 0.0)),
            "right" => Some(point(1.0, 0.0)),
            "up" => Some(point(0.0, -1.0)),
            "down" => Some(point(0.0, 1.0)),
            "escape" => {
                window.focus(&map, cx);
                cx.stop_propagation();
                return;
            }
            _ => None,
        };
        let others = stops.iter().filter(|stop| stop.id != now.id);
        let next = way.and_then(|way| nearest_toward(place(&now), way, others.map(|stop| (&stop.id, place(stop)))));
        let heard = state.update(cx, |state, cx| match next {
            Some(next) => {
                state.stop = Some(next.clone());
                cx.notify();
                true
            }
            None => {
                state.stop = Some(now.id.clone());
                moves && pressed(event, state, turns, cx)
            }
        });
        if heard {
            cx.stop_propagation();
        }
    }))
}

/// What a key does to the map; false for one it does not know.
fn pressed(event: &KeyDownEvent, state: &mut MapState, turns: bool, cx: &mut gpui::Context<MapState>) -> bool {
    const STEP: f32 = 100.0;
    let held = event.keystroke.modifiers;
    if held.control || held.platform || held.alt {
        return false;
    }
    let step = |x: f32, y: f32| point(px(x * STEP), px(y * STEP));
    match event.keystroke.key.as_str() {
        "left" if held.shift && turns => state.turn_by(15.0, cx),
        "right" if held.shift && turns => state.turn_by(-15.0, cx),
        "left" => state.nudge(step(1.0, 0.0), cx),
        "right" => state.nudge(step(-1.0, 0.0), cx),
        "up" => state.nudge(step(0.0, 1.0), cx),
        "down" => state.nudge(step(0.0, -1.0), cx),
        "+" | "=" => state.zoom_by(1.0, cx),
        "-" => state.zoom_by(-1.0, cx),
        _ => return false,
    }
    true
}

/// How far one turn of the wheel, or one stroke on a trackpad, brings the map in.
fn wheel_zoom(event: &ScrollEvent) -> (f64, f64) {
    let (by, rate, seconds) = match event.delta {
        ScrollDelta::Pixels(by) => (by.y.to_f64(), 1.0 / 100.0, 0.0),
        ScrollDelta::Lines(by) => (f64::from(by.y) * 40.0, 1.0 / 450.0, 0.15),
    };
    let steps = (2.0 / (1.0 + (-(by * rate).abs()).exp())).log2();
    (steps.copysign(by), seconds)
}

fn listen(reach: Rc<Reach>, hitbox: Hitbox, interactive: bool, window: &mut Window, cx: &App) {
    let state = reach.state.read(cx);
    let crosshair = reach.takes.is_some() || reach.tap.is_some();
    // a thing to take by hand
    let loose = state
        .pointer
        .and_then(|at| reach.hit(at))
        .is_some_and(|hit| hit.grab.is_some());
    let cursor = match (&state.press, crosshair, &state.hovered) {
        (Some(Press::Pan { dragged: true, .. } | Press::Taken { by: Some(_), .. }), ..) => CursorStyle::ClosedHand,
        (_, true, _) => CursorStyle::Crosshair,
        _ if loose => CursorStyle::OpenHand,
        (_, _, Some(_)) => CursorStyle::PointingHand,
        _ if interactive => CursorStyle::OpenHand,
        _ => CursorStyle::Arrow,
    };
    window.set_cursor_style(cursor, &hitbox);

    let press = |phase, at: Point<Pixels>, dragged, modifiers, map: &Projection| MapPress {
        phase,
        at,
        position: map.position(at),
        dragged,
        modifiers,
    };

    let (here, over) = (reach.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase: DispatchPhase, window, cx| {
        if !phase.bubble() || !over.is_hovered(window) {
            return;
        }
        let turning =
            event.button == MouseButton::Right || (event.button == MouseButton::Left && event.modifiers.control);
        if turning {
            if interactive && here.turns {
                window.capture_pointer(over.id);
                here.state.update(cx, |state, _| {
                    state.stop();
                    state.press = Some(Press::Turn {
                        at: event.position,
                        from: state.camera().bearing,
                    });
                });
            }
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&here.focus, cx);
        window.capture_pointer(over.id);
        let grabbed = here
            .hit(event.position)
            .and_then(|hit| hit.grab)
            .filter(|_| interactive);
        if let Some(takes) = here.takes.as_ref().or(grabbed.as_ref()) {
            here.state.update(cx, |state, _| {
                state.stop();
                state.press = Some(Press::Taken {
                    at: event.position,
                    dragged: false,
                    by: grabbed.clone(),
                });
            });
            let start = press(PressPhase::Start, event.position, false, event.modifiers, &here.map);
            takes(&start, window, cx);
            return;
        }
        let now = cx.background_executor().now();
        here.state.update(cx, |state, _| state.press_pan(event.position, now));
    });

    let (here, over) = (reach.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase: DispatchPhase, window, cx| {
        if !phase.bubble() {
            return;
        }
        let at = event.position;
        let taken = here.state.update(cx, |state, cx| match &mut state.press {
            Some(Press::Taken { at: from, dragged, by }) => {
                *dragged |= is_drag(*from, at);
                let taken = (*dragged, by.clone());
                state.point_at(Some(at), None, here.watches, cx);
                Some(taken)
            }
            _ => None,
        });
        if let Some((dragged, by)) = taken
            && let Some(takes) = by.as_ref().or(here.takes.as_ref())
        {
            takes(
                &press(PressPhase::Move, at, dragged, event.modifiers, &here.map),
                window,
                cx,
            );
            return;
        }
        if here.state.read(cx).press.is_some() {
            if interactive {
                let now = cx.background_executor().now();
                here.state.update(cx, |state, cx| state.drag(at, now, cx));
            }
            return;
        }
        let inside = over.is_hovered(window);
        let hit = inside.then(|| here.hit(at)).flatten();
        here.state.update(cx, |state, cx| {
            state.point_at(inside.then_some(at), hit.map(|hit| hit.id), here.watches, cx)
        });
    });

    let here = reach.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase: DispatchPhase, window, cx| {
        if !phase.capture() || here.state.read(cx).press.is_none() {
            return;
        }
        let at = event.position;
        if let Some(Press::Taken { dragged, by, .. }) = here.state.read(cx).press.clone() {
            here.state.update(cx, |state, cx| {
                state.press = None;
                cx.notify();
            });
            if let Some(takes) = by.as_ref().or(here.takes.as_ref()) {
                takes(
                    &press(PressPhase::End, at, dragged, event.modifiers, &here.map),
                    window,
                    cx,
                );
            }
            if by.is_some() && !dragged {
                here.choose(at, window, cx);
            }
            return;
        }
        let now = cx.background_executor().now();
        if !here.state.update(cx, |state, cx| state.release(at, now, cx)) {
            return;
        }
        if let Some(tap) = &here.tap {
            tap(here.map.position(at), window, cx);
            return;
        }
        if event.click_count == 2 {
            if interactive {
                let steps = if event.modifiers.shift { -1.0 } else { 1.0 };
                here.state.update(cx, |state, cx| state.zoom_at(at, steps, 0.3, cx));
            }
            return;
        }
        if let Some(pressed) = here.pressed.as_ref().filter(|_| here.map.on_earth(at)) {
            pressed(&here.map.position(at), window, cx);
        }
        here.choose(at, window, cx);
    });

    if !interactive {
        return;
    }
    let (here, over) = (reach.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &ScrollEvent, phase: DispatchPhase, window, cx| {
        if phase.bubble() && over.should_handle_scroll(window) {
            cx.stop_propagation();
            let (steps, seconds) = wheel_zoom(event);
            if steps != 0.0 {
                here.state
                    .update(cx, |state, cx| state.zoom_at(event.position, steps, seconds, cx));
            }
        }
    });
    window.on_mouse_event(move |event: &PinchEvent, phase: DispatchPhase, window, cx| {
        if phase.bubble() && hitbox.should_handle_scroll(window) {
            cx.stop_propagation();
            let steps = f64::from(1.0 + event.delta).max(0.1).log2();
            reach
                .state
                .update(cx, |state, cx| state.zoom_at(event.position, steps, 0.0, cx));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_comes_in_as_far_as_it_backs_out() {
        let turned = |y: f32| {
            wheel_zoom(&ScrollEvent {
                delta: ScrollDelta::Lines(point(0.0, y)),
                ..ScrollEvent::default()
            })
            .0
        };
        assert!(turned(3.0) > 0.0 && turned(3.0) < 1.0);
        assert_eq!(turned(3.0), -turned(-3.0));
    }
}
