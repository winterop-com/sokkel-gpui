//! The order of the groups of tracks in a console.

use sokkel_gpui::TrackAffiliation;

use crate::Track;

/// The order of the groups of tracks, with the most urgent first.
pub const AFFILIATION_ORDER: [TrackAffiliation; 5] = [
    TrackAffiliation::Hostile,
    TrackAffiliation::Unknown,
    TrackAffiliation::Pending,
    TrackAffiliation::Neutral,
    TrackAffiliation::Friend,
];

/// The tracks in groups by affiliation, in [`AFFILIATION_ORDER`]. The tracks in a group keep their order. There is no
/// group for an affiliation without tracks.
pub fn group_by_affiliation(tracks: &[Track]) -> Vec<(TrackAffiliation, Vec<&Track>)> {
    AFFILIATION_ORDER
        .into_iter()
        .map(|affiliation| {
            let members = tracks.iter().filter(|track| track.affiliation == affiliation);
            (affiliation, members.collect::<Vec<_>>())
        })
        .filter(|(_, members)| !members.is_empty())
        .collect()
}

/// Sorts tracks by affiliation, in [`AFFILIATION_ORDER`]. The tracks of one affiliation keep their
/// order.
pub fn sort_by_affiliation(tracks: &mut [Track]) {
    tracks.sort_by_key(|track| AFFILIATION_ORDER.iter().position(|each| *each == track.affiliation));
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::TrackKind;

    use super::*;
    use TrackAffiliation::*;

    fn track(id: &'static str, affiliation: TrackAffiliation) -> Track {
        Track {
            affiliation,
            ..Track::new(id, TrackKind::Vessel, (0.0, 0.0))
        }
    }

    #[test]
    fn the_most_pressing_come_first() {
        let mut tracks = [
            ("a", Friend),
            ("b", Hostile),
            ("c", Friend),
            ("d", Unknown),
            ("e", Hostile),
        ]
        .map(|(id, affiliation)| track(id, affiliation));
        sort_by_affiliation(&mut tracks);
        assert_eq!(tracks.map(|one| one.id), ["b", "e", "d", "a", "c"]);
    }

    #[test]
    fn groups_leave_out_an_affiliation_without_tracks() {
        let tracks = [track("a", Neutral), track("b", Pending), track("c", Neutral)];
        let groups = group_by_affiliation(&tracks);
        let ids = groups
            .iter()
            .map(|(of, members)| (*of, members.iter().map(|one| one.id.as_ref()).collect()));
        assert_eq!(
            ids.collect::<Vec<(_, Vec<&str>)>>(),
            [(Pending, vec!["b"]), (Neutral, vec!["a", "c"])]
        );
        assert!(group_by_affiliation(&[]).is_empty());
    }
}
