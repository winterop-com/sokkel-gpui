//! The new position of a clip after a drag or a key. The position snaps, does not overlap other
//! clips, and stays inside the source.

use gpui::SharedString;

use super::model::{ClipChange, NEAR, TimelineClip, TimelineTrack, nearest, place_clip};

/// Which part of a clip a drag carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grip {
    Move,
    Start,
    End,
}

/// Where a drag would put a clip, or a thing from outside.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Landing {
    pub track: SharedString,
    pub start: f64,
    /// Unknown for a thing from outside that does not say.
    pub duration: Option<f64>,
    pub in_point: f64,
    /// False when it would cover another clip.
    pub fits: bool,
    /// The time an edge snapped to.
    pub snapped: Option<f64>,
}

/// The edit as it stands.
pub(super) struct Edit<'a> {
    pub tracks: &'a [TimelineTrack],
    pub clips: &'a [TimelineClip],
    pub playhead: f64,
    pub fps: f64,
    pub snap: bool,
    /// How many seconds an edge snaps over at this zoom.
    pub reach: f64,
}

impl Edit<'_> {
    pub fn frame(&self) -> f64 {
        1.0 / self.fps.round().max(1.0)
    }

    pub fn to_frame(&self, time: f64) -> f64 {
        let rate = self.fps.round().max(1.0);
        (time * rate).round() / rate
    }

    fn track(&self, id: &str) -> Option<&TimelineTrack> {
        self.tracks.iter().find(|track| track.id == id)
    }

    pub fn locked(&self, clip: &TimelineClip) -> bool {
        self.track(&clip.track).is_some_and(|track| track.locked)
    }

    /// The times an edge snaps to: 0, the playhead and every other clip's ends.
    fn targets(&self, except: Option<&str>) -> Vec<f64> {
        if !self.snap {
            return Vec::new();
        }
        let others = self.clips.iter().filter(|clip| Some(clip.id.as_ref()) != except);
        let edges = others.flat_map(|clip| [clip.start, clip.end()]);
        [0.0, self.playhead].into_iter().chain(edges).collect()
    }

    fn neighbors(&self, track: &str, except: Option<&str>) -> Vec<(f64, f64)> {
        let own = self.clips.iter().filter(|clip| clip.track == track);
        own.filter(|clip| Some(clip.id.as_ref()) != except)
            .map(|clip| (clip.start, clip.duration))
            .collect()
    }

    /// The earliest a clip can start and the latest it can end, by its source and its neighbors.
    fn limits(&self, clip: &TimelineClip) -> (f64, f64) {
        let others = self.neighbors(&clip.track, Some(&clip.id));
        let source_end = clip
            .source_duration
            .map_or(f64::INFINITY, |length| clip.start + length - clip.in_point);
        let before = others
            .iter()
            .map(|(start, length)| start + length)
            .filter(|end| *end <= clip.start + NEAR);
        let after = others
            .iter()
            .map(|(start, _)| *start)
            .filter(|start| *start >= clip.end() - NEAR);
        (
            before.fold((clip.start - clip.in_point).max(0.0), f64::max),
            after.fold(source_end, f64::min),
        )
    }

    /// Where a span asked to start at `asked` lands on a track, snapped by whichever end comes nearer
    /// a target.
    fn land(&self, asked: f64, duration: Option<f64>, track: &TimelineTrack, except: Option<&str>) -> Landing {
        let targets = self.targets(except);
        let length = duration.unwrap_or(0.0);
        let by_start = nearest(asked, &targets, self.reach).map(|at| (at, at));
        let by_end = duration.and_then(|_| nearest(asked + length, &targets, self.reach));
        let by_end = by_end.map(|at| (at - length, at));
        let away = |(start, _): &(f64, f64)| (start - asked).abs();
        let snap = [by_start, by_end]
            .into_iter()
            .flatten()
            .min_by(|a, b| away(a).total_cmp(&away(b)));
        let start = snap.map_or_else(|| self.to_frame(asked), |(start, _)| start).max(0.0);
        let placed = match duration {
            Some(length) => place_clip(start, length, &self.neighbors(&track.id, except)),
            None => Some(start),
        };
        let as_asked = placed.is_some_and(|at| (at - start).abs() < NEAR);
        Landing {
            track: track.id.clone(),
            start: placed.unwrap_or(start),
            duration,
            in_point: 0.0,
            fits: placed.is_some(),
            snapped: snap.map(|(_, at)| at).filter(|_| as_asked),
        }
    }

    /// Where a thing from outside would land, the pointer at `time`.
    pub fn arrive(&self, time: f64, duration: Option<f64>, track: &TimelineTrack) -> Landing {
        self.land(time, duration.filter(|length| *length > 0.0), track, None)
    }

    /// Where a drag would put its clip, the edge it carries at `asked`, over a track's lane.
    pub fn carry(&self, clip: &TimelineClip, grip: Grip, asked: f64, over: Option<&TimelineTrack>) -> Option<Landing> {
        let home = self.track(&clip.track)?;
        if grip == Grip::Move {
            let track = over
                .filter(|over| over.kind == home.kind && !over.locked)
                .unwrap_or(home);
            let landing = self.land(asked, Some(clip.duration), track, Some(&clip.id));
            return Some(Landing {
                in_point: clip.in_point,
                ..landing
            });
        }
        let snapped = nearest(asked, &self.targets(Some(&clip.id)), self.reach);
        let at = snapped.unwrap_or_else(|| self.to_frame(asked));
        Some(self.trimmed(clip, grip, at, snapped))
    }

    /// A clip with one end moved to `at`, or as near as its limits let it.
    fn trimmed(&self, clip: &TimelineClip, grip: Grip, at: f64, snapped: Option<f64>) -> Landing {
        let (first, last) = self.limits(clip);
        let (start, end) = if grip == Grip::Start {
            (at.max(first).min(clip.end() - self.frame()), clip.end())
        } else {
            (clip.start, at.min(last).max(clip.start + self.frame()))
        };
        let edge = if grip == Grip::Start { start } else { end };
        Landing {
            track: clip.track.clone(),
            start,
            duration: Some(end - start),
            in_point: clip.in_point + start - clip.start,
            fits: true,
            snapped: snapped.filter(|at| (edge - at).abs() < NEAR),
        }
    }

    /// What a landing changes of its clip, or `None` when nothing.
    pub fn change(&self, clip: &TimelineClip, to: &Landing) -> Option<ClipChange> {
        if !to.fits {
            return None;
        }
        let moved = |new: f64, old: f64| ((new - old).abs() > NEAR).then_some(new);
        let change = ClipChange {
            id: clip.id.clone(),
            start: moved(to.start, clip.start),
            duration: to.duration.and_then(|length| moved(length, clip.duration)),
            in_point: moved(to.in_point, clip.in_point),
            track: (to.track != clip.track).then(|| to.track.clone()),
        };
        let none = ClipChange {
            id: clip.id.clone(),
            ..Default::default()
        };
        (change != none).then_some(change)
    }

    /// The chosen clips a step along their tracks: all of them, or none when one has no room, which
    /// is told.
    pub fn nudge<'b>(&self, chosen: &[&'b TimelineClip], by: f64) -> Result<Vec<ClipChange>, &'b TimelineClip> {
        let step = |clip: &&'b TimelineClip| {
            let start = self.to_frame(clip.start + by);
            // the other chosen ones go along, so they are not in its way
            let stays =
                |other: &&TimelineClip| other.track == clip.track && chosen.iter().all(|chosen| chosen.id != other.id);
            let others: Vec<_> = self.clips.iter().filter(stays).map(|c| (c.start, c.duration)).collect();
            let free = start > -NEAR && place_clip(start, clip.duration, &others) == Some(start.max(0.0));
            let change = ClipChange {
                id: clip.id.clone(),
                start: Some(start.max(0.0)),
                ..Default::default()
            };
            if free && !self.locked(clip) {
                Ok(change)
            } else {
                Err(*clip)
            }
        };
        chosen.iter().map(step).collect()
    }

    /// The chosen clips with one end at the playhead, or as near as their limits let it; those the
    /// playhead stands beyond stay put.
    pub fn trim_to_playhead(&self, chosen: &[&TimelineClip], grip: Grip) -> Vec<ClipChange> {
        let at = self.to_frame(self.playhead);
        let trims = chosen.iter().filter(|clip| {
            let within = if grip == Grip::Start {
                at < clip.end() - NEAR
            } else {
                at > clip.start + NEAR
            };
            within && !self.locked(clip)
        });
        trims
            .filter_map(|clip| self.change(clip, &self.trimmed(clip, grip, at, None)))
            .collect()
    }

    /// Those of the chosen clips a cut at the playhead goes through.
    pub fn split<'b>(&self, chosen: &[&'b TimelineClip]) -> Vec<&'b TimelineClip> {
        let at = self.to_frame(self.playhead);
        let cut = |clip: &&&TimelineClip| !self.locked(clip) && at > clip.start + NEAR && at < clip.end() - NEAR;
        chosen.iter().filter(cut).copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::ClipTrackKind;
    use super::*;

    fn tracks() -> Vec<TimelineTrack> {
        vec![
            TimelineTrack::new("V1", "Picture", ClipTrackKind::Video),
            TimelineTrack::new("V2", "Over", ClipTrackKind::Video),
            TimelineTrack::new("A1", "Sound", ClipTrackKind::Audio),
        ]
    }

    fn clips() -> Vec<TimelineClip> {
        vec![
            TimelineClip::new("a", "V1", 0.0, 8.0, "Dawn")
                .in_point(2.0)
                .source_duration(24.0),
            TimelineClip::new("b", "V1", 10.0, 4.0, "Beam")
                .in_point(1.0)
                .source_duration(6.0),
        ]
    }

    fn edit<'a>(tracks: &'a [TimelineTrack], clips: &'a [TimelineClip], playhead: f64) -> Edit<'a> {
        Edit {
            tracks,
            clips,
            playhead,
            fps: 30.0,
            snap: true,
            reach: 0.2,
        }
    }

    #[test]
    fn a_moved_clip_snaps_by_its_nearer_end_and_keeps_off_its_neighbors() {
        let (tracks, clips) = (tracks(), clips());
        let edit = edit(&tracks, &clips, 20.0);
        // its end comes to the playhead
        let to = edit.carry(&clips[1], Grip::Move, 15.9, None).unwrap();
        assert_eq!((to.start, to.snapped), (16.0, Some(20.0)));
        // over the first one: beside it
        let to = edit.carry(&clips[1], Grip::Move, 6.0, None).unwrap();
        assert_eq!((to.start, to.fits, to.snapped), (8.0, true, None));
        // onto another track of its kind, but not of another
        let over = edit.carry(&clips[1], Grip::Move, 3.0, Some(&tracks[1])).unwrap();
        assert_eq!((over.track.as_ref(), over.start), ("V2", 3.0));
        let not = edit.carry(&clips[1], Grip::Move, 10.0, Some(&tracks[2])).unwrap();
        assert_eq!(edit.change(&clips[1], &not), None);
    }

    #[test]
    fn a_trim_stops_at_the_source_and_the_neighbor() {
        let (tracks, clips) = (tracks(), clips());
        let edit = edit(&tracks, &clips, 30.0);
        let end = |to: Landing| to.start + to.duration.unwrap();
        assert_eq!(end(edit.carry(&clips[0], Grip::End, 14.0, None).unwrap()), 10.0);
        // its source has 5 s from its in point
        assert_eq!(end(edit.carry(&clips[1], Grip::End, 40.0, None).unwrap()), 15.0);
        let start = edit.carry(&clips[1], Grip::Start, 2.0, None).unwrap();
        assert_eq!((start.start, start.in_point), (9.0, 0.0));
    }

    #[test]
    fn keys_trim_and_nudge_the_chosen_all_or_none() {
        let (mut tracks, clips) = (tracks(), clips());
        let all: Vec<_> = clips.iter().collect();
        let at = edit(&tracks, &clips, 5.0);
        let trims = at.trim_to_playhead(&all, Grip::Start);
        assert_eq!(trims.len(), 2);
        assert_eq!((trims[0].start, trims[0].in_point), (Some(5.0), Some(7.0)));
        // the second starts no earlier than its source, nor over the first
        assert_eq!(trims[1].start, Some(9.0));
        assert_eq!(at.split(&all).len(), 1);
        // the first stands at 0 and cannot go back, so neither does
        assert_eq!(at.nudge(&all, -at.frame()).unwrap_err().id, "a");
        assert_eq!(at.nudge(&all, at.frame()).unwrap().len(), 2);
        // side by side, they go together, and neither is in the other's way
        let mut beside = clips.clone();
        beside[1].start = 8.0;
        let both: Vec<_> = beside.iter().collect();
        assert_eq!(edit(&tracks, &beside, 5.0).nudge(&both, at.frame()).unwrap().len(), 2);
        assert!(edit(&tracks, &beside, 5.0).nudge(&both[..1], at.frame()).is_err());
        tracks[0].locked = true;
        assert!(edit(&tracks, &clips, 5.0).trim_to_playhead(&all, Grip::End).is_empty());
    }
}
