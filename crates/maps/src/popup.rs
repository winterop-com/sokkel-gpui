//! A card that points at a place on the map, as `MapPopup` of sokkel-ui.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Hsla, PathBuilder, Pixels, Point, Role, SharedString, Size, Window,
    canvas, div, point, prelude::*, px, relative, size,
};
use sokkel_gpui::{
    Button, ButtonVariant, ControlSize, IconButton, PaintExt, TextExt, TextRole, Tokens, Weight, col, icons, probe,
    row, word,
};

use crate::{Drawn, MapColor, MapFeature, MapFrame, MapPart, Position};

/// The gap between the place and the card, the tip within it.
const GAP: f32 = 10.0;
/// How close the card comes to the map's edge.
const EDGE: f32 = 8.0;
/// How close the tip comes to the card's sides.
const CORNER: f32 = 14.0;
/// Half the diagonal of the tip's square, which is 10 to a side.
const TIP: f32 = 7.07;
const WIDTH: f32 = 256.0;

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

struct Row {
    label: SharedString,
    value: SharedString,
    color: Option<MapColor>,
}

/// A card on top of the map, with a title, rows of names and values, and an action. It is above its
/// place, or below it when there is no room above. It stays inside the map when the map moves. It
/// does not show while its place is out of view.
pub struct MapPopup {
    title: SharedString,
    description: Option<SharedString>,
    at: Option<Position>,
    rows: Vec<Row>,
    child: Option<AnyElement>,
    action: Option<(SharedString, Act)>,
    close: Option<Act>,
}

impl MapPopup {
    pub fn new(title: impl Into<SharedString>, at: Position) -> Self {
        Self {
            title: title.into(),
            description: None,
            at: Some(at),
            rows: Vec::new(),
            child: None,
            action: None,
            close: None,
        }
    }

    /// A card that points at a feature. In an area, it points at the middle. The card is not drawn
    /// when the feature has no position.
    pub fn of(title: impl Into<SharedString>, feature: &MapFeature) -> Self {
        Self {
            at: feature.anchor(),
            ..Self::new(title, (0.0, 0.0))
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds a row with the name of a value and the value.
    pub fn row(mut self, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.rows.push(Row {
            label: label.into(),
            value: value.into(),
            color: None,
        });
        self
    }

    /// The same as `row`, with the color of the value on the map.
    pub fn keyed_row(
        mut self,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        color: impl Into<MapColor>,
    ) -> Self {
        self.rows.push(Row {
            label: label.into(),
            value: value.into(),
            color: Some(color.into()),
        });
        self
    }

    /// Adds an element below the rows.
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.child = Some(child.into_any_element());
        self
    }

    pub fn action(mut self, label: impl Into<SharedString>, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.action = Some((label.into(), Rc::new(act)));
        self
    }

    /// Adds a button that closes the card. Escape also closes it.
    pub fn on_close(mut self, close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }

    fn card(self, width: Pixels, t: &Tokens, cx: &App) -> AnyElement {
        let muted = t.color("muted-foreground");
        let snug = relative(1.375);
        let ring = t.color_at("foreground", 0.1);
        let close = self.close.map(|close| {
            IconButton::new("close", icons::X, word(cx, "mapPopup.close"))
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Xs)
                .on_click(move |_, window, cx| close(window, cx))
        });
        let head = row()
            .items_start()
            .gap(px(8.0))
            .py(px(8.0))
            .pl(px(12.0))
            .pr(px(6.0))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .py(px(2.0))
                    .child(probe(self.title.clone()))
                    .child(
                        div()
                            .weight(t, Weight::Medium)
                            .line_height(snug)
                            .child(self.title.clone()),
                    )
                    .children(self.description.map(|words| {
                        div()
                            .text_role(t, TextRole::Xs)
                            .line_height(snug)
                            .text_color(muted)
                            .child(words)
                    })),
            )
            .children(close);
        let rows = (!self.rows.is_empty()).then(|| {
            col()
                .gap(px(4.0))
                .px(px(12.0))
                .pb(px(10.0))
                .text_role(t, TextRole::Xs)
                .children(self.rows.into_iter().map(|line| {
                    row()
                        .gap(px(16.0))
                        .justify_between()
                        .child(div().flex_none().text_color(muted).child(line.label))
                        .child(
                            row()
                                .min_w_0()
                                .gap(px(6.0))
                                .weight(t, Weight::Medium)
                                .tabular()
                                .children(line.color.map(|color| {
                                    div()
                                        .flex_none()
                                        .square(px(10.0))
                                        .rounded(t.length("radius-mini"))
                                        .bg(color.resolve(t))
                                        .border_1()
                                        .border_color(t.color_at("foreground", 0.15))
                                }))
                                .child(probe(line.value.clone()))
                                .child(div().min_w_0().text_right().child(line.value)),
                        )
                }))
        });
        let action = self.action.map(|(label, act)| {
            div().border_t_1().border_color(t.color("border")).p(px(4.0)).child(
                Button::new("action", label)
                    .ghost()
                    .size(ControlSize::Sm)
                    .leading()
                    .on_click(move |_, window, cx| act(window, cx)),
            )
        });
        let radius = t.radius("surface");
        col()
            .id("popup")
            .role(Role::Dialog)
            .aria_label(self.title)
            .relative()
            .w(width)
            .rounded(radius)
            .bg(t.color("popover"))
            .text_color(t.color("popover-foreground"))
            .text_role(t, TextRole::Body)
            .elevation(t, "pop")
            .occlude()
            .child(head)
            .children(rows)
            .children(self.child)
            .children(action)
            .child(
                div()
                    .absolute()
                    .inset(px(-1.0))
                    .rounded(radius + px(1.0))
                    .border_1()
                    .border_color(ring),
            )
            .into_any_element()
    }
}

/// Where a card stands: its corner, how far along it the tip is, and whether it is above its place.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    origin: Point<Pixels>,
    tip: Pixels,
    above: bool,
}

/// A card of `card`'s size for a place `at`, inside the map's box.
fn placed(at: Point<Pixels>, card: Size<Pixels>, map: Bounds<Pixels>) -> Place {
    let (gap, edge, corner) = (px(GAP), px(EDGE), px(CORNER));
    let over = at.y - gap - card.height >= map.top() + edge;
    let under = at.y + gap + card.height <= map.bottom() - edge;
    let above = over || !under;
    let least = map.left() + edge;
    let left = (at.x - card.width / 2.0)
        .max(least)
        .min((map.right() - card.width - edge).max(least));
    Place {
        origin: point(left, if above { at.y - gap - card.height } else { at.y + gap }),
        tip: (at.x - left).max(corner).min(card.width - corner),
        above,
    }
}

/// The tip, over the card's edge, so the two read as one.
fn paint_tip(card: Bounds<Pixels>, place: Place, ground: Hsla, line: Hsla, window: &mut Window) {
    let (edge, out) = if place.above {
        (card.bottom(), 1.0)
    } else {
        (card.top(), -1.0)
    };
    let x = card.left() + place.tip;
    let corners = |grown: f32| {
        [
            point(x - px(TIP + grown), edge - px(out * 0.5)),
            point(x, edge + px(out * (TIP + grown))),
            point(x + px(TIP + grown), edge - px(out * 0.5)),
        ]
    };
    let mut paint = |[a, b, c]: [Point<Pixels>; 3], color: Hsla| {
        let mut path = PathBuilder::fill();
        path.move_to(a);
        path.line_to(b);
        path.line_to(c);
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    paint(corners(1.0), line);
    // from a hair inside the card, where it covers the line round it
    let [mut a, b, mut c] = corners(0.0);
    a.y = edge - px(out);
    c.y = edge - px(out);
    paint([a, b, c], ground);
}

impl MapPart for MapPopup {
    fn draw(self: Box<Self>, frame: &mut MapFrame, _: &mut Window, cx: &mut App) -> Drawn {
        let map = frame.map;
        let seen = self.at.filter(|at| map.sees(*at)).map(|at| map.at(at));
        let Some(at) = seen.filter(|at| map.bounds.contains(at)) else {
            return Drawn::new();
        };
        let t = frame.t.clone();
        let width = px(WIDTH).min(map.bounds.size.width - px(EDGE * 2.0));
        let close = self.close.clone();
        let mut card = self.card(width, &t, cx);
        let line = t.color_at("foreground", 0.1);
        let ground = t.color("popover");
        let popup = canvas(
            move |_, window, cx| {
                let room = size(AvailableSpace::Definite(width), AvailableSpace::MaxContent);
                let measured = card.layout_as_root(room, window, cx);
                let place = placed(at, measured, map.bounds);
                card.prepaint_at(place.origin, window, cx);
                (card, Bounds::new(place.origin, measured), place)
            },
            move |_, (mut card, bounds, place), window, cx| {
                card.paint(window, cx);
                paint_tip(bounds, place, ground, line, window);
            },
        )
        .absolute()
        .inset_0();
        let drawn = Drawn::new().top(popup);
        match close {
            Some(close) => drawn.keys(move |key, window, cx| {
                let ours = key == "escape";
                if ours {
                    close(window, cx);
                }
                ours
            }),
            None => drawn,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> Bounds<Pixels> {
        Bounds::new(point(px(100.0), px(50.0)), size(px(600.0), px(400.0)))
    }

    #[test]
    fn a_card_stands_above_its_place_while_there_is_room() {
        let card = size(px(200.0), px(120.0));
        let place = placed(point(px(400.0), px(300.0)), card, map());
        assert_eq!(
            (place.origin, place.tip, place.above),
            (point(px(300.0), px(170.0)), px(100.0), true)
        );
        let low = placed(point(px(400.0), px(100.0)), card, map());
        assert_eq!((low.origin.y, low.above), (px(110.0), false));
        // where it fits neither way it stays above
        assert!(placed(point(px(400.0), px(200.0)), size(px(200.0), px(380.0)), map()).above);
    }

    #[test]
    fn a_card_stays_inside_the_map_and_its_tip_on_the_card() {
        let card = size(px(200.0), px(120.0));
        let place = placed(point(px(105.0), px(300.0)), card, map());
        assert_eq!((place.origin.x, place.tip), (px(108.0), px(14.0)));
        let place = placed(point(px(699.0), px(300.0)), card, map());
        assert_eq!((place.origin.x, place.tip), (px(492.0), px(186.0)));
        // on a map narrower than the card it starts at the left
        let narrow = Bounds::new(point(px(0.0), px(0.0)), size(px(150.0), px(400.0)));
        assert_eq!(placed(point(px(75.0), px(300.0)), card, narrow).origin.x, px(8.0));
    }
}
