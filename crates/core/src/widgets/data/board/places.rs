//! The positions of a board's cards and columns, and the place where a dragged one drops.

use gpui::{Bounds, Pixels, Point, SharedString};

/// A zone that holds cards: a column's, or with lanes a column's in one lane.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct BoardSpot {
    pub column: SharedString,
    pub lane: Option<SharedString>,
}

/// One zone as it was last drawn.
#[derive(Clone, Debug)]
pub(super) struct ZonePlace {
    pub spot: BoardSpot,
    /// Whether cards land in it at all.
    pub open: bool,
    pub bounds: Bounds<Pixels>,
    pub cards: Vec<(SharedString, Bounds<Pixels>)>,
}

impl ZonePlace {
    fn others<'a>(&'a self, card: &'a str) -> impl Iterator<Item = &'a (SharedString, Bounds<Pixels>)> {
        self.cards.iter().filter(move |(id, _)| id != card)
    }

    /// The place level with `y`: past every other card whose middle is above it.
    fn level(&self, card: &str, y: Pixels) -> usize {
        self.others(card).filter(|(_, at)| at.center().y < y).count()
    }
}

/// Which way an arrow key carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The zone and the place in it, counted among its other cards, that the pointer is over; none
/// where `takes` refuses it.
pub(super) fn landing(
    zones: &[ZonePlace],
    card: &str,
    at: Point<Pixels>,
    takes: &dyn Fn(&BoardSpot, usize) -> bool,
) -> Option<(BoardSpot, usize)> {
    let zone = zones.iter().find(|zone| zone.open && zone.bounds.contains(&at))?;
    let index = zone.level(card, at.y);
    takes(&zone.spot, index).then(|| (zone.spot.clone(), index))
}

/// The keyboard's next place for a carried card that `takes` does not refuse: Up and Down along its
/// zone's places, past the first to the open zone above and past the last to the one below; Left
/// and Right to the nearest open zone that way, at the place level with where it stands.
pub(super) fn steer(
    zones: &[ZonePlace],
    card: &str,
    spot: &BoardSpot,
    index: usize,
    way: Way,
    takes: &dyn Fn(&BoardSpot, usize) -> bool,
) -> (BoardSpot, usize) {
    let stay = (spot.clone(), index);
    let Some(zone) = zones.iter().find(|zone| zone.spot == *spot) else {
        return stay;
    };
    let count = zone.others(card).count();
    let index = index.min(count);
    let (from, own) = (zone.bounds, zone.bounds.center());
    let along = |at: &usize| takes(spot, *at);
    let inside = match way {
        Way::Up => (0..index).rev().find(along),
        Way::Down => (index + 1..=count).find(along),
        Way::Left | Way::Right => None,
    };
    if let Some(at) = inside {
        return (spot.clone(), at);
    }
    let y = zone.line(card, index);
    let place = |z: &ZonePlace| match way {
        Way::Up => z.others(card).count(),
        Way::Down => 0,
        Way::Left | Way::Right => z.level(card, y),
    };
    let lies = |z: &&ZonePlace| match way {
        Way::Up | Way::Down => {
            let over = z.bounds.left() < from.right() && z.bounds.right() > from.left();
            let past = match way {
                Way::Up => z.bounds.bottom() <= from.top(),
                _ => z.bounds.top() >= from.bottom(),
            };
            over && past
        }
        Way::Left | Way::Right => {
            let beside = z.bounds.top() < from.bottom() && z.bounds.bottom() > from.top();
            beside && (z.bounds.center().x < own.x) == (way == Way::Left)
        }
    };
    let far = |z: &ZonePlace| match way {
        Way::Up | Way::Down => (z.bounds.center().y - own.y).abs(),
        Way::Left | Way::Right => (z.bounds.center().x - own.x).abs(),
    };
    zones
        .iter()
        .filter(|z| z.open && z.spot != *spot)
        .filter(lies)
        .filter(|z| takes(&z.spot, place(z)))
        .min_by(|a, b| far(a).cmp(&far(b)))
        .map_or(stay, |z| (z.spot.clone(), place(z)))
}

impl ZonePlace {
    /// How far down the card stands at `index` among the others: at its own top while it is in its
    /// place, else at the top of the one it lands before.
    fn line(&self, card: &str, index: usize) -> Pixels {
        let next = self.others(card).nth(index).map(|(id, _)| id);
        let at = match next {
            Some(next) => self.cards.iter().position(|(id, _)| id == next).unwrap_or(0),
            None => self.cards.len(),
        };
        let before = at.checked_sub(1).and_then(|at| self.cards.get(at));
        match (before, self.cards.get(at)) {
            (Some((id, own)), _) if id == card => own.top(),
            (_, Some((_, next))) => next.top(),
            (Some((_, last)), None) => last.bottom(),
            (None, None) => self.bounds.top(),
        }
    }
}

/// Whether the column at `from` may move to `to`, counted among the others: it is not locked, and
/// crosses no locked one.
pub(super) fn column_lands(locked: &[bool], from: usize, to: usize) -> bool {
    if to == from || from.max(to) >= locked.len() || locked[from] {
        return false;
    }
    let crossed = if from < to {
        &locked[from + 1..=to]
    } else {
        &locked[to..from]
    };
    !crossed.contains(&true)
}

#[cfg(test)]
mod tests {
    use gpui::{bounds, point, px, size};

    use super::*;

    fn spot(column: &str, lane: Option<&str>) -> BoardSpot {
        BoardSpot {
            column: column.to_owned().into(),
            lane: lane.map(|lane| lane.to_owned().into()),
        }
    }

    /// Three columns of 100, 12 apart, their cards 40 tall; the last one closed.
    fn columns() -> Vec<ZonePlace> {
        let column = |nth: usize, name: &str, cards: &[&str], open| {
            let left = px(112.0) * nth as f32;
            ZonePlace {
                spot: spot(name, None),
                open,
                bounds: bounds(point(left, px(0.0)), size(px(100.0), px(400.0))),
                cards: cards
                    .iter()
                    .enumerate()
                    .map(|(nth, card)| {
                        let at = bounds(point(left, px(48.0) * nth as f32), size(px(100.0), px(40.0)));
                        (SharedString::from((*card).to_owned()), at)
                    })
                    .collect(),
            }
        };
        vec![
            column(0, "ready", &["a", "b", "c"], true),
            column(1, "doing", &["d"], true),
            column(2, "held", &["e"], false),
        ]
    }

    #[test]
    fn the_pointer_lands_by_the_cards_middles() {
        let zones = columns();
        let at = |x: f32, y: f32| landing(&zones, "a", point(px(x), px(y)), &|_, _| true);
        assert_eq!(at(150.0, 10.0), Some((spot("doing", None), 0)));
        assert_eq!(at(150.0, 30.0), Some((spot("doing", None), 1)));
        assert_eq!(
            at(50.0, 30.0),
            Some((spot("ready", None), 0)),
            "the carried card counts for nothing"
        );
        assert_eq!(at(250.0, 30.0), None, "a closed zone takes nothing");
        assert_eq!(at(106.0, 30.0), None);
    }

    #[test]
    fn the_arrows_carry_along_and_across() {
        let zones = columns();
        let go = |zone: &str, index, way| steer(&zones, "b", &spot(zone, None), index, way, &|_, _| true);
        assert_eq!(go("ready", 1, Way::Up), (spot("ready", None), 0));
        assert_eq!(go("ready", 1, Way::Down), (spot("ready", None), 2));
        assert_eq!(go("ready", 2, Way::Down), (spot("ready", None), 2), "nothing below");
        assert_eq!(
            go("ready", 1, Way::Right),
            (spot("doing", None), 1),
            "level with where it stood"
        );
        assert_eq!(
            go("doing", 0, Way::Right),
            (spot("doing", None), 0),
            "a closed zone is passed by"
        );
        assert_eq!(go("doing", 0, Way::Left), (spot("ready", None), 0));
    }

    #[test]
    fn a_place_the_app_refuses_is_passed_by() {
        let zones = columns();
        // nothing lands first in Ready, nor anywhere in Doing
        let takes = |to: &BoardSpot, index: usize| to.column != "doing" && index > 0;
        let over = |x: f32, y: f32| landing(&zones, "b", point(px(x), px(y)), &takes);
        assert_eq!(over(50.0, 10.0), None);
        assert_eq!(over(50.0, 30.0), Some((spot("ready", None), 1)));
        assert_eq!(over(150.0, 30.0), None);
        let up = steer(&zones, "b", &spot("ready", None), 1, Way::Up, &takes);
        assert_eq!(up, (spot("ready", None), 1));
        let right = steer(&zones, "b", &spot("ready", None), 1, Way::Right, &takes);
        assert_eq!(right, (spot("ready", None), 1));
    }

    #[test]
    fn past_a_lanes_end_comes_the_next_lane() {
        let lane = |name: &str, top: f32, cards: &[&str]| ZonePlace {
            spot: spot("ready", Some(name)),
            open: true,
            bounds: bounds(point(px(0.0), px(top)), size(px(100.0), px(100.0))),
            cards: cards
                .iter()
                .map(|card| {
                    let at = bounds(point(px(0.0), px(top)), size(px(100.0), px(40.0)));
                    (SharedString::from((*card).to_owned()), at)
                })
                .collect(),
        };
        let zones = [lane("harbor", 0.0, &["a"]), lane("juniper", 140.0, &["b", "c"])];
        assert_eq!(
            steer(&zones, "a", &spot("ready", Some("harbor")), 0, Way::Down, &|_, _| true),
            (spot("ready", Some("juniper")), 0)
        );
        assert_eq!(
            steer(&zones, "b", &spot("ready", Some("juniper")), 0, Way::Up, &|_, _| true),
            (spot("ready", Some("harbor")), 1)
        );
    }

    #[test]
    fn no_column_crosses_a_locked_one() {
        let locked = [false, false, true, false];
        assert!(column_lands(&locked, 0, 1));
        assert!(!column_lands(&locked, 0, 0));
        assert!(!column_lands(&locked, 1, 2));
        assert!(!column_lands(&locked, 3, 2));
        assert!(!column_lands(&locked, 2, 0));
        assert!(!column_lands(&locked, 4, 0), "a column that is gone");
        assert!(!column_lands(&[], 0, 0));
    }
}
