//! A field for a position, to which the map flies (sokkel-design `parts/map-go-to`).

use std::rc::Rc;

use gpui::{App, Context, Entity, Focusable as _, Role, SharedString, Subscription, Window, div, prelude::*, px};
use sokkel_gpui::{
    Field, Fielded, IconButton, Input, InputEvent, InputState, IssuePlacement, PaintExt, TextExt, TextRole, icons,
    name_input, probe, row, spoken, style_input, word,
};

use crate::control::{Heard, plate};
use crate::{Drawn, MapCorner, MapFrame, MapPart, MapState, Position, parse_coordinates};

type Parse = Rc<dyn Fn(&str) -> Option<Position>>;

/// A field in a corner of the map for a latitude and a longitude. On Enter, the map flies to the
/// position and stays there.
#[derive(Clone)]
pub struct MapGoTo {
    corner: MapCorner,
    zoom: f64,
    parse: Parse,
    placeholder: Option<SharedString>,
    invalid: Option<SharedString>,
    go: Option<Heard<Position>>,
}

impl Default for MapGoTo {
    fn default() -> Self {
        Self::new()
    }
}

impl MapGoTo {
    pub fn new() -> Self {
        Self {
            corner: MapCorner::TopLeft,
            zoom: 10.0,
            parse: Rc::new(parse_coordinates),
            placeholder: None,
            invalid: None,
            go: None,
        }
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// The zoom at the position, unless the map is already zoomed in more.
    pub fn zoom(mut self, zoom: f64) -> Self {
        self.zoom = zoom;
        self
    }

    /// Reads the typed text in place of latitude and longitude, for another reference system.
    pub fn parse(mut self, parse: impl Fn(&str) -> Option<Position> + 'static) -> Self {
        self.parse = Rc::new(parse);
        self
    }

    /// The text in the empty field, when it accepts other text than latitude and longitude.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The text for an input that the field cannot read.
    pub fn invalid(mut self, words: impl Into<SharedString>) -> Self {
        self.invalid = Some(words.into());
        self
    }

    /// Called with each position to which the map goes.
    pub fn on_go(mut self, go: impl Fn(&Position, &mut Window, &mut App) + 'static) -> Self {
        self.go = Some(Rc::new(go));
        self
    }
}

/// What the field holds between frames. `asked` is the part as it was last drawn.
struct Typed {
    input: Entity<InputState>,
    map: Entity<MapState>,
    asked: MapGoTo,
    invalid: bool,
    _heard: Subscription,
}

impl Typed {
    fn new(asked: MapGoTo, map: Entity<MapState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let heard = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change if this.invalid => {
                this.invalid = false;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.go(window, cx),
            _ => {}
        });
        Self {
            input,
            map,
            asked,
            invalid: false,
            _heard: heard,
        }
    }

    fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = (self.asked.parse)(&self.input.read(cx).value());
        self.invalid = at.is_none();
        cx.notify();
        let Some(at) = at else {
            return;
        };
        let zoom = self.asked.zoom;
        self.map.update(cx, |map, cx| {
            let zoom = map.camera().zoom.max(zoom);
            map.fly_to(at, Some(zoom), cx);
        });
        if let Some(go) = self.asked.go.clone() {
            go(&at, window, cx);
        }
    }
}

impl MapPart for MapGoTo {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let corner = self.corner;
        let typed = {
            let (asked, map) = ((*self).clone(), frame.state.clone());
            window.use_keyed_state("typed", cx, |window, cx| Typed::new(asked, map, window, cx))
        };
        let placeholder = self
            .placeholder
            .clone()
            .unwrap_or_else(|| word(cx, "mapGoTo.placeholder"));
        let said = self.invalid.clone().unwrap_or_else(|| word(cx, "mapGoTo.invalid"));
        let input = typed.update(cx, |typed, _| {
            typed.asked = *self;
            typed.input.clone()
        });
        input.update(cx, |input, cx| input.set_placeholder(placeholder, window, cx));
        let invalid = typed.read(cx).invalid;
        let t = &frame.t;
        let label: SharedString = word(cx, "mapGoTo.label");
        // the issue is said under the whole card, not in the field
        let field = Field::new("position", label.clone())
            .error(invalid.then(|| said.clone()))
            .issue_placement(IssuePlacement::Below);
        let focused = input.focus_handle(cx).is_focused(window);
        style_input(
            &input,
            t.paint(&format!("text-field.base.{}.control", field.state(focused))),
            t,
            cx,
        );
        name_input(&input, Role::TextInput, label.clone(), cx);
        let card = plate(t.paint("map-go-to.base.rest.container"), t.radius("surface"), t)
            .id("go-to")
            .role(Role::Search)
            .aria_label(label.clone())
            .w(px(224.0))
            .p(px(4.0))
            .child(
                row()
                    .gap(px(4.0))
                    .child(
                        field
                            .control(focused, t)
                            .flex_1()
                            .tabular()
                            .child(div().flex_1().min_w_0().child(Input::new(&input)))
                            .child(probe(label)),
                    )
                    .child(
                        IconButton::new("go", icons::CORNER_DOWN_LEFT, word(cx, "mapGoTo.go"))
                            .on_click(move |_, window, cx| typed.update(cx, |typed, cx| typed.go(window, cx))),
                    ),
            )
            .when(invalid, |card| {
                card.child(
                    div()
                        .px(px(4.0))
                        .pt(px(4.0))
                        .text_role(t, TextRole::Help)
                        .paint(t.paint("map-go-to.base.rest.issue"))
                        .child(spoken("issue", said.clone()).urgent(true).around(said)),
                )
            });
        Drawn::new().corner(corner, card)
    }
}
