//! The layout of a network, done one time by stress. The distance between two nodes follows the
//! number of links between them. Thus linked things are near each other, and the others are farther
//! away.
//!
//! Each separate part has its own layout, and the parts are side by side. The nodes without a link
//! are in a row below them. It is the same as the stress layout of elk for the web.

use crate::force::{ForceBody, ForceSimulation};

/// How long a link is, from dot to dot, and one with words to write on it.
pub(crate) const LINK: f64 = 130.0;
pub(crate) const LABELED_LINK: f64 = LINK * 1.6;
/// The gap between two parts of a network, and between two nodes in a row.
const PART_GAP: f64 = 40.0;
const NODE_GAP: f64 = 20.0;
/// How much wider than tall the parts are packed.
const ASPECT: f64 = 1.6;
/// The largest part placed so, as its distances grow with its square; the forces place a larger one.
const LARGEST: usize = 1_500;
/// The most rounds, and the most pairs all of them together look at.
const ROUNDS: usize = 200;
const PAIRS: usize = 60_000_000;
/// The ticks of the forces that untangle a part first.
const UNTANGLING: usize = 120;
/// A round that moves nothing farther than this is the last.
const STILL: f64 = 0.1;

/// The box a node takes around its middle.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    pub half: f64,
    pub above: f64,
    pub below: f64,
}

type Spot = (f64, f64);

/// Where the middle of each node stands.
pub(crate) fn place(rooms: &[Room], links: &[(usize, usize)], length: f64) -> Vec<Spot> {
    let n = rooms.len();
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (a, b) in links {
        beside[*a].push(*b);
        beside[*b].push(*a);
    }
    let mut spots = vec![(0.0, 0.0); n];
    let mut seen = vec![false; n];
    let mut parts: Vec<Vec<usize>> = Vec::new();
    for start in 0..n {
        if seen[start] || beside[start].is_empty() {
            continue;
        }
        seen[start] = true;
        let mut part = vec![start];
        let mut at = 0;
        while at < part.len() {
            for &next in &beside[part[at]] {
                if !std::mem::replace(&mut seen[next], true) {
                    part.push(next);
                }
            }
            at += 1;
        }
        part.sort_unstable();
        for (v, spot) in part.iter().zip(part_placed(&part, &beside, rooms, length)) {
            spots[*v] = spot;
        }
        parts.push(part);
    }

    // the parts side by side, the largest first, in rows about as wide as `ASPECT` asks
    let taken = |part: &[usize], spots: &[Spot]| {
        let start = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        part.iter().fold(start, |(x0, y0, x1, y1), &v| {
            let ((x, y), room) = (spots[v], rooms[v]);
            (
                x0.min(x - room.half),
                y0.min(y - room.above),
                x1.max(x + room.half),
                y1.max(y + room.below),
            )
        })
    };
    let mut boxes: Vec<_> = parts.iter().map(|part| taken(part, &spots)).collect();
    let mut order: Vec<usize> = (0..parts.len()).collect();
    let area = |nth: &usize| (boxes[*nth].2 - boxes[*nth].0) * (boxes[*nth].3 - boxes[*nth].1);
    order.sort_by(|a, b| area(b).total_cmp(&area(a)));
    let widest = boxes.iter().map(|at| at.2 - at.0).fold(0.0, f64::max);
    let limit = widest.max((order.iter().map(area).sum::<f64>() * ASPECT).sqrt());
    let mut row = Row::default();
    for nth in order {
        let (x0, y0, x1, y1) = boxes[nth];
        let (x, y) = row.put(x1 - x0, y1 - y0, limit, PART_GAP);
        for v in &parts[nth] {
            spots[*v].0 += x - x0;
            spots[*v].1 += y - y0;
        }
        boxes[nth] = (x, y, x + x1 - x0, y + y1 - y0);
    }

    // the nodes with no link in the order given
    let alone: Vec<usize> = (0..n).filter(|v| beside[*v].is_empty()).collect();
    let whole = |v: usize| (rooms[v].half * 2.0, rooms[v].above + rooms[v].below);
    let squares = alone
        .iter()
        .map(|v| whole(*v))
        .map(|(w, h)| (w + NODE_GAP) * (h + NODE_GAP));
    let limit = row.widest.max((squares.sum::<f64>() * ASPECT).sqrt());
    row.next(PART_GAP);
    for v in alone {
        let (width, height) = whole(v);
        let (x, y) = row.put(width, height, limit, NODE_GAP);
        spots[v] = (x + rooms[v].half, y + rooms[v].above);
    }
    spots
}

/// Boxes put side by side, a new row under the last where one has no more room.
#[derive(Default)]
struct Row {
    x: f64,
    y: f64,
    tall: f64,
    widest: f64,
}

impl Row {
    fn put(&mut self, width: f64, height: f64, limit: f64, gap: f64) -> Spot {
        if self.x > 0.0 && self.x + width > limit {
            self.next(gap);
        }
        let at = (self.x, self.y);
        self.widest = self.widest.max(self.x + width);
        self.x += width + gap;
        self.tall = self.tall.max(height);
        at
    }

    fn next(&mut self, gap: f64) {
        if self.x > 0.0 {
            (self.x, self.y, self.tall) = (0.0, self.y + self.tall + gap, 0.0);
        }
    }
}

/// One part of linked nodes, around no place in particular: from where the forces put it, which
/// untangles it, each node moved round by round to where its distances ask it to stand.
fn part_placed(part: &[usize], beside: &[Vec<usize>], rooms: &[Room], length: f64) -> Vec<Spot> {
    let n = part.len();
    let own = |v: usize| part.binary_search(&v).unwrap_or_default();
    let bodies = part.iter().enumerate();
    let bodies = bodies.map(|(nth, v)| ForceBody::new(nth.to_string(), rooms[*v].half / 2.0));
    let mut links = Vec::new();
    for (nth, v) in part.iter().enumerate() {
        let others = beside[*v].iter().map(|other| own(*other)).filter(|other| nth < *other);
        links.extend(others.map(|other| (nth.to_string(), other.to_string())));
    }
    let mut simulation = ForceSimulation::new(bodies.collect(), &links);
    simulation.settle(UNTANGLING);
    let mut spots: Vec<Spot> = simulation.bodies().iter().map(|body| (body.x, body.y)).collect();
    if n > LARGEST {
        return spots;
    }

    // how many links lie between every two
    let mut far = vec![0u16; n * n];
    let mut queue = Vec::with_capacity(n);
    for from in 0..n {
        let row = &mut far[from * n..(from + 1) * n];
        queue.clear();
        queue.push(from);
        let mut at = 0;
        while at < queue.len() {
            let v = queue[at];
            for other in beside[part[v]].iter().map(|other| own(*other)) {
                if row[other] == 0 && other != from {
                    row[other] = row[v] + 1;
                    queue.push(other);
                }
            }
            at += 1;
        }
    }
    // what each number of links weighs, and the pull it has at a distance
    let asked: Vec<(f64, f64)> = (0..n)
        .map(|links| 1.0 / links.max(1) as f64)
        .map(|share| (share * share, share * length))
        .collect();
    for _ in 0..ROUNDS.min(PAIRS / (n * n)).max(1) {
        let mut most = 0.0f64;
        for i in 0..n {
            let (x, y) = spots[i];
            let (mut sum, mut weights) = ((0.0, 0.0), 0.0);
            for (j, &(ox, oy)) in spots.iter().enumerate() {
                if i == j {
                    continue;
                }
                let (weight, reach) = asked[usize::from(far[i * n + j])];
                let (dx, dy) = (x - ox, y - oy);
                let pull = reach / (dx * dx + dy * dy).sqrt().max(1e-6);
                sum.0 += weight * ox + dx * pull;
                sum.1 += weight * oy + dy * pull;
                weights += weight;
            }
            let to = (sum.0 / weights, sum.1 / weights);
            most = most.max((to.0 - x).hypot(to.1 - y));
            spots[i] = to;
        }
        if most < STILL {
            break;
        }
    }
    spots
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Room = Room {
        half: 60.0,
        above: 6.0,
        below: 25.0,
    };

    #[test]
    fn linked_nodes_stand_a_link_apart_and_the_rest_in_a_row_under_them() {
        // a path of four, a pair, and two with no link
        let links = [(0, 1), (1, 2), (2, 3), (5, 6)];
        let spots = place(&[ROOM; 8], &links, LINK);
        let apart = |a: usize, b: usize| (spots[a].0 - spots[b].0).hypot(spots[a].1 - spots[b].1);
        for (a, b) in links {
            assert!((apart(a, b) - LINK).abs() < 2.0, "{a} to {b}: {}", apart(a, b));
        }
        assert!((apart(0, 3) - 3.0 * LINK).abs() < 6.0, "a path is straight");
        let lowest = [0, 1, 2, 3, 5, 6]
            .map(|v| spots[v].1)
            .into_iter()
            .fold(f64::MIN, f64::max);
        assert_eq!(spots[4].1, spots[7].1);
        assert!(spots[4].1 >= lowest + ROOM.below + PART_GAP);
        assert_eq!(spots[7].0 - spots[4].0, 2.0 * ROOM.half + NODE_GAP);
    }

    #[test]
    fn every_node_has_a_place_whatever_its_links() {
        assert!(place(&[], &[], LINK).is_empty());
        assert_eq!(place(&[ROOM], &[], LINK).len(), 1);
        // the same two linked twice, and once more the other way
        let spots = place(&[ROOM; 2], &[(0, 1), (0, 1), (1, 0)], LINK);
        assert!(spots.iter().all(|(x, y)| x.is_finite() && y.is_finite()));
    }

    /// `cargo test --release -p sokkel-gpui-graph -- --ignored --nocapture places_take`
    #[test]
    #[ignore = "a measurement"]
    fn places_take() {
        for n in [60usize, 300, 1_000, 1_500, 3_000] {
            let links: Vec<_> = (1..n)
                .flat_map(|v| [(v, v / 3), (v, (v * 7) % v)])
                .filter(|(a, b)| a != b)
                .collect();
            let began = std::time::Instant::now();
            place(&vec![ROOM; n], &links, LINK);
            println!("{n} nodes: {:?}", began.elapsed());
        }
    }
}
