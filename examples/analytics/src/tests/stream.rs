//! The live stream sends what the web's sends, when it sends it: each event below is what bun reads
//! from the web's own backend.ts, its random source seeded at 2026-11-18 09:00 UTC.

use crate::model::{ChangeKind, Pace, Plan};
use crate::stream::Stream;
use crate::world::{Base, Kept, build};
use sokkel_gpui::Zone;

const NOW: i64 = 1_794_992_400_000;

#[test]
fn the_first_events_are_the_webs() {
    let base = Base::new(NOW, Zone::utc());
    let mut kept = Kept::default();
    let mut stream = Stream::new(NOW, Pace::Fast);
    for _ in 0..4 {
        let at = stream.next;
        let world = build(&base, &kept, at);
        stream.tick(&world, &mut kept, Pace::Fast, at);
    }
    let names: Vec<_> = kept.teams.iter().map(|team| team.name.as_str()).collect();
    assert_eq!(names, ["Slategate Audio", "Onyxford Florists"]);
    let sent: Vec<_> = kept
        .changes
        .iter()
        .map(|one| {
            (
                one.at,
                one.kind,
                one.id.as_str(),
                one.team.as_str(),
                one.seats,
                one.plan,
            )
        })
        .collect();
    let first = [
        (
            1_804,
            ChangeKind::Signup,
            "c-mwlw4pe4-2",
            "live-mwlw4pe4-1",
            2,
            Plan::Free,
        ),
        (
            3_863,
            ChangeKind::Signup,
            "c-mwlw4qzb-4",
            "live-mwlw4qzb-3",
            4,
            Plan::Free,
        ),
        (5_262, ChangeKind::Seats, "c-mwlw4s26-5", "t20715-9", 8, Plan::Team),
        (7_144, ChangeKind::Churn, "c-mwlw4tig-6", "t20532-13", 0, Plan::Team),
    ];
    assert_eq!(
        sent,
        first.map(|(at, kind, id, team, seats, plan)| (NOW + at, kind, id, team, seats, plan))
    );
}
