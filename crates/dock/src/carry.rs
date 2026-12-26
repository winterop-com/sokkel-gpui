//! A panel during its drag from one place to another. The module gives the places where it can go,
//! and the place for the pointer or for an arrow key.

use gpui::{Bounds, Entity, Pixels, Point, SharedString, point, px};
use sokkel_gpui::{DragPreview, parts::nearest_toward};

use crate::layout::DockSide;

/// Where a carried panel would land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Before the tab at this place of a pane.
    Before(DockSide, usize),
    /// At the end of a pane, by its strip or its drop edge too.
    End(DockSide),
}

impl Target {
    pub fn side(self) -> DockSide {
        match self {
            Self::Before(side, _) | Self::End(side) => side,
        }
    }

    /// The place among the pane's panels, none for its end.
    pub fn at(self) -> Option<usize> {
        match self {
            Self::Before(_, at) => Some(at),
            Self::End(_) => None,
        }
    }
}

/// A panel being carried.
pub struct Carry {
    pub panel: SharedString,
    /// The copy of its title the arrows carry; the pointer's is gpui's own.
    pub copy: Option<Entity<DragPreview>>,
    pub over: Option<Target>,
}

/// What gpui drags while the pointer carries a panel.
pub struct Carried;

/// A place this frame drew.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub target: Target,
    pub bounds: Bounds<Pixels>,
}

/// The smallest place under the pointer: a tab before the pane it is in.
pub fn under(places: &[Place], at: Point<Pixels>) -> Option<Target> {
    let area = |place: &Place| place.bounds.size.width * f32::from(place.bounds.size.height);
    places
        .iter()
        .filter(|place| place.bounds.contains(&at))
        .min_by(|a, b| f32::from(area(a)).total_cmp(&f32::from(area(b))))
        .map(|place| place.target)
}

/// Where the arrows aim at a place: its middle, but for a pane with tabs the room after the last.
fn aim(places: &[Place], place: &Place) -> Point<Pixels> {
    let Target::End(side) = place.target else {
        return place.bounds.center();
    };
    let last = places
        .iter()
        .filter(|tab| matches!(tab.target, Target::Before(on, _) if on == side))
        .max_by(|a, b| f32::from(a.bounds.right()).total_cmp(&f32::from(b.bounds.right())));
    match last {
        Some(tab) => point((tab.bounds.right() + place.bounds.right()) / 2.0, tab.bounds.center().y),
        None => place.bounds.center(),
    }
}

/// The place `from` stands at on the screen, for the copy the arrows carry.
pub fn spot(places: &[Place], target: Target) -> Option<Point<Pixels>> {
    let place = places.iter().find(|place| place.target == target)?;
    Some(aim(places, place))
}

/// The nearest place from `from` the way of `toward`, a step of one along an axis.
pub fn step(places: &[Place], from: Target, toward: Point<f32>) -> Option<Target> {
    let here = spot(places, from)?.map(f32::from);
    let others = places.iter().filter(|place| place.target != from);
    nearest_toward(
        here,
        toward,
        others.map(|place| (place.target, aim(places, place).map(f32::from))),
    )
}

/// The most a side pane or the bottom one takes, leaving the documents 160.
pub fn most(side: DockSide, room: gpui::Size<Pixels>) -> Pixels {
    let least = px(crate::layout::dock_pane_min(side));
    let most = match side {
        DockSide::Bottom => room.height - px(160.0),
        DockSide::Left | DockSide::Right => room.width / 2.0 - px(80.0),
    };
    most.max(least)
}

#[cfg(test)]
mod tests {
    use gpui::{bounds, size};

    use super::*;

    /// Two tabs on the left, one on the right, the bottom empty with its drop edge.
    fn places() -> Vec<Place> {
        let place = |target, x: f32, y: f32, w: f32, h: f32| Place {
            target,
            bounds: bounds(point(px(x), px(y)), size(px(w), px(h))),
        };
        vec![
            place(Target::End(DockSide::Left), 0.0, 0.0, 280.0, 600.0),
            place(Target::Before(DockSide::Left, 0), 4.0, 0.0, 70.0, 32.0),
            place(Target::Before(DockSide::Left, 1), 76.0, 0.0, 60.0, 32.0),
            place(Target::End(DockSide::Right), 700.0, 0.0, 300.0, 600.0),
            place(Target::Before(DockSide::Right, 0), 704.0, 0.0, 50.0, 32.0),
            place(Target::End(DockSide::Bottom), 280.0, 568.0, 420.0, 32.0),
        ]
    }

    #[test]
    fn the_pointer_means_the_smallest_place() {
        let at = |x: f32, y: f32| under(&places(), point(px(x), px(y)));
        assert_eq!(at(100.0, 10.0), Some(Target::Before(DockSide::Left, 1)));
        assert_eq!(at(100.0, 300.0), Some(Target::End(DockSide::Left)));
        assert_eq!(at(400.0, 580.0), Some(Target::End(DockSide::Bottom)));
        // the documents take nothing
        assert_eq!(at(400.0, 300.0), None);
    }

    #[test]
    fn the_arrows_go_to_the_nearest_place_that_way() {
        let places = places();
        let right = |from| step(&places, from, point(1.0, 0.0));
        assert_eq!(
            right(Target::Before(DockSide::Left, 0)),
            Some(Target::Before(DockSide::Left, 1))
        );
        assert_eq!(
            right(Target::Before(DockSide::Left, 1)),
            Some(Target::End(DockSide::Left))
        );
        assert_eq!(
            right(Target::End(DockSide::Left)),
            Some(Target::Before(DockSide::Right, 0))
        );
        assert_eq!(right(Target::End(DockSide::Right)), None);
        let down = step(&places, Target::End(DockSide::Left), point(0.0, 1.0));
        assert_eq!(down, Some(Target::End(DockSide::Bottom)));
        let up = step(&places, Target::End(DockSide::Bottom), point(0.0, -1.0));
        assert!(up.is_some());
    }

    #[test]
    fn a_pane_leaves_the_documents_their_room() {
        let room = size(px(1000.0), px(600.0));
        assert_eq!(most(DockSide::Left, room), px(420.0));
        assert_eq!(most(DockSide::Bottom, room), px(440.0));
        assert_eq!(most(DockSide::Right, size(px(390.0), px(600.0))), px(160.0));
    }
}
