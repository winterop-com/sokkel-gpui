//! The motion of tracks between their reports. A track continues along its heading, or moves
//! smoothly to its new position.

use std::collections::{HashMap, HashSet};

use gpui::SharedString;

use crate::Track;
use crate::coverage::readable;
use crate::geodesy::{EARTH_RADIUS, bearing, distance, run_on};

/// How a layer moves its tracks between reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackMotion {
    /// The time that a track continues from its last report, in seconds.
    pub coast: f64,
    /// The time that a moving track needs to reach the position of a new report, in seconds.
    pub blend: f64,
}

impl Default for TrackMotion {
    fn default() -> Self {
        Self {
            coast: 60.0,
            blend: 1.0,
        }
    }
}

/// A track's course from one report: where the report put it, how it goes on from there, and how
/// far from that course it was drawn when the report came, which it sheds as it settles, in
/// seconds.
#[derive(Clone, Copy, Debug)]
struct Course {
    from: (f64, f64),
    bearing: f64,
    /// Meters a second on along `along`; 0 for a track that is not moved on.
    pace: f64,
    along: f64,
    ahead: f64,
    aside: f64,
    turned: f64,
    hold: bool,
    settle: f64,
}

/// Where a track is drawn at one moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub lon: f64,
    pub lat: f64,
    pub heading: f64,
    /// Gone past where its report put it, on along its heading.
    pub past: bool,
    pub resting: bool,
}

/// One track as a layer holds it between frames.
#[derive(Clone, Debug)]
pub(crate) struct Mover {
    pub report: Track,
    course: Course,
    /// When its report came, and when it first appeared, on the map's clock.
    at: f64,
    pub born: f64,
    pub ripples: bool,
    pub spot: Spot,
}

impl Mover {
    /// Where its report put it, as longitude and latitude.
    pub fn reported(&self) -> (f64, f64) {
        self.course.from
    }
}

/// How long a new track's ripple takes to spread, in seconds.
pub(crate) const RIPPLE: f64 = 1.8;

/// The tracks of a layer, each on its course.
#[derive(Debug, Default)]
pub(crate) struct Movers {
    all: HashMap<SharedString, Mover>,
    pub started: Option<f64>,
}

impl Movers {
    pub fn get(&self, id: &str) -> Option<&Mover> {
        self.all.get(id)
    }

    /// Takes the tracks as they are reported now and moves each to where it is drawn at `now`:
    /// new ones appear, gone ones leave, and each changed one is set on its new course. True while
    /// any is on its way.
    pub fn report(&mut self, tracks: &[Track], now: f64, pace: Pace, ripples: bool) -> bool {
        let started = *self.started.get_or_insert(now);
        let mut seen = HashSet::new();
        for track in tracks {
            if !readable(track.position) || !seen.insert(track.id.clone()) {
                continue;
            }
            match self.all.get_mut(&track.id) {
                Some(mover) if mover.report == *track => {}
                Some(mover) => {
                    let was = Was {
                        lon: mover.spot.lon,
                        lat: mover.spot.lat,
                        heading: mover.report.heading.map(|_| mover.spot.heading),
                        pace: mover.course.pace,
                    };
                    mover.course = plot_course(track, Some(was), pace);
                    mover.report = track.clone();
                    mover.at = now;
                }
                None => {
                    let course = plot_course(track, None, pace);
                    let mover = Mover {
                        report: track.clone(),
                        spot: follow(&course, 0.0, pace.coast),
                        course,
                        at: now,
                        born: now,
                        ripples: ripples && now > started,
                    };
                    self.all.insert(track.id.clone(), mover);
                }
            }
        }
        self.all.retain(|id, _| seen.contains(id));
        let mut busy = false;
        for mover in self.all.values_mut() {
            mover.spot = follow(&mover.course, now - mover.at, pace.coast);
            mover.ripples &= now - mover.born < RIPPLE;
            busy |= !mover.spot.resting || mover.ripples;
        }
        busy
    }
}

/// What a layer's next course is reckoned with: whether it moves tracks on, for how long, and
/// how long each settles, in seconds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pace {
    pub moving: bool,
    pub coast: f64,
    pub blend: f64,
    pub transition: f64,
}

/// Where a track was drawn when a report came, with the pace it had.
#[derive(Clone, Copy, Debug)]
struct Was {
    lon: f64,
    lat: f64,
    heading: Option<f64>,
    pace: f64,
}

/// The shortest turn from one heading to another, in degrees, from -180 to 180.
fn turn(from: f64, to: f64) -> f64 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

/// The course a report sets a track on: a track with a speed and a
/// heading goes on along its heading at its speed; any other stands where the report put it. It
/// starts as far off as `was` and sheds that over the blend (or the transition); a moving track
/// drawn ahead of its report waits for its course to reach it rather than move back.
fn plot_course(track: &Track, was: Option<Was>, pace: Pace) -> Course {
    let lat = track.position.0;
    let mut lon = was.map_or(track.position.1, |was| run_on(was.lon, track.position.1));
    if lon.abs() > 270.0 {
        lon -= lon.signum() * 360.0;
    }
    let speed = track.speed.unwrap_or(f64::NAN);
    let headed = track.heading.is_some_and(f32::is_finite);
    let reckoned = pace.moving && headed && speed.is_finite() && speed > 0.0;
    let bearing_now = if headed {
        f64::from(track.heading.unwrap_or(0.0))
    } else {
        0.0
    };
    let along = if reckoned { bearing_now } else { 0.0 };
    let pace_now = if reckoned { speed } else { 0.0 };
    let settle = if reckoned { pace.blend } else { pace.transition };
    let (mut ahead, mut aside, mut turned) = (0.0, 0.0, 0.0);
    if let Some(was) = was
        && settle > 0.0
    {
        let away = distance((lat, lon), (was.lat, was.lon));
        let toward = if away == 0.0 {
            0.0
        } else {
            (bearing((lat, lon), (was.lat, was.lon)) - along).to_radians()
        };
        ahead = away * toward.cos();
        aside = away * toward.sin();
        turned = match (headed, was.heading) {
            (true, Some(heading)) => turn(bearing_now, heading),
            _ => 0.0,
        };
    }
    let most = pace_now.max(was.map_or(0.0, |w| w.pace));
    let hold = reckoned && ahead > 0.0 && ahead <= most * pace.coast;
    let off = ahead != 0.0 || aside != 0.0 || turned != 0.0;
    Course {
        from: (lon, lat),
        bearing: bearing_now,
        pace: pace_now,
        along,
        ahead,
        aside,
        turned,
        hold,
        settle: if off { settle } else { 0.0 },
    }
}

/// Where a course has brought its track `elapsed` seconds after its report: on along its heading for at most `coast`, and as much nearer its course as it has
/// settled, easing out.
fn follow(course: &Course, elapsed: f64, coast: f64) -> Spot {
    let since = elapsed.max(0.0);
    let run = course.pace * since.min(coast);
    let left = if since < course.settle {
        (1.0 - since / course.settle).powi(2)
    } else {
        0.0
    };
    let mut ahead = run + course.ahead * left;
    if course.hold && ahead < course.ahead {
        ahead = course.ahead;
    }
    let aside = course.aside * left;
    let far = ahead.hypot(aside);
    let (lon, lat) = if far == 0.0 {
        course.from
    } else {
        let toward = course.along.to_radians() + aside.atan2(ahead);
        let start = course.from.1.to_radians();
        let angle = far / EARTH_RADIUS;
        let sine = (start.sin() * angle.cos() + start.cos() * angle.sin() * toward.cos()).clamp(-1.0, 1.0);
        let turned = (toward.sin() * angle.sin() * start.cos()).atan2(angle.cos() - start.sin() * sine);
        (course.from.0 + turned.to_degrees(), sine.asin().to_degrees())
    };
    let heading = if left == 0.0 {
        course.bearing
    } else {
        (course.bearing + course.turned * left).rem_euclid(360.0)
    };
    Spot {
        lon,
        lat,
        heading,
        past: course.pace > 0.0 && ahead > 0.0,
        resting: left == 0.0 && (course.pace == 0.0 || since >= coast),
    }
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::{TrackAffiliation, TrackKind};

    use super::*;

    fn pace() -> Pace {
        Pace {
            moving: true,
            coast: 60.0,
            blend: 1.0,
            transition: 0.6,
        }
    }

    #[test]
    fn a_track_with_a_speed_and_a_heading_coasts_then_stops() {
        let track = Track::new("a", (60.0, 5.0), TrackAffiliation::Friend, TrackKind::Vessel)
            .heading(90.0)
            .speed(10.0);
        let course = plot_course(&track, None, pace());
        let ten = follow(&course, 10.0, 60.0);
        assert!((distance((60.0, 5.0), (ten.lat, ten.lon)) - 100.0).abs() < 0.5);
        assert!(ten.lon > 5.0 && !ten.resting);
        let late = follow(&course, 120.0, 60.0);
        assert!((distance((60.0, 5.0), (late.lat, late.lon)) - 600.0).abs() < 1.0);
        assert!(late.resting);
    }

    #[test]
    fn a_track_drawn_ahead_of_its_report_waits_for_it() {
        let track = Track::new("a", (60.0, 5.0), TrackAffiliation::Friend, TrackKind::Vessel)
            .heading(0.0)
            .speed(10.0);
        // drawn 50 m north of where the report puts it
        let was = Was {
            lon: 5.0,
            lat: 60.0 + 50.0 / 111_195.0,
            heading: Some(0.0),
            pace: 10.0,
        };
        let course = plot_course(&track, Some(was), pace());
        assert!(course.hold);
        let soon = follow(&course, 0.5, 60.0);
        assert!(soon.lat >= was.lat - 1e-9, "it never moves back");
    }

    #[test]
    fn a_still_track_glides_to_its_report() {
        let track = Track::new("a", (60.0, 5.0), TrackAffiliation::Neutral, TrackKind::Other);
        let was = Was {
            lon: 4.9,
            lat: 60.0,
            heading: None,
            pace: 0.0,
        };
        let course = plot_course(&track, Some(was), pace());
        let start = follow(&course, 0.0, 60.0);
        assert!((start.lon - 4.9).abs() < 1e-6);
        let end = follow(&course, 0.6, 60.0);
        assert!((end.lon - 5.0).abs() < 1e-9 && end.resting);
    }

    #[test]
    fn a_turn_is_the_short_way_round() {
        assert_eq!(turn(350.0, 10.0), 20.0);
        assert_eq!(turn(10.0, 350.0), -20.0);
    }

    #[test]
    fn only_a_track_new_since_the_start_ripples() {
        let track = |id: &'static str| Track::new(id, (60.0, 5.0), TrackAffiliation::Friend, TrackKind::Vessel);
        let mut movers = Movers::default();
        movers.report(&[track("a")], 0.0, pace(), true);
        assert!(movers.report(&[track("a"), track("b")], 1.0, pace(), true));
        assert!(!movers.all["a"].ripples && movers.all["b"].ripples);
        assert!(!movers.report(&[track("b")], 1.1 + RIPPLE, pace(), true));
        assert!(movers.get("a").is_none() && !movers.all["b"].ripples);
    }
}
