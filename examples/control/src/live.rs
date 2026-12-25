//! How the live sources are asked, by the rules of the web's proxy: each at its one fixed address,
//! no more often than its own limit allows, under the app's name and with nothing of the person. An
//! answer is kept and given again until the source may be asked anew, and while it does not answer.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use futures_channel::oneshot;
use gpui::{App, SharedString, Task};
use serde::{Deserialize, Serialize};
use sokkel_gpui::now;
use sokkel_gpui_tracking::{
    ADSB_LOL, CELESTRAK_STATIONS, CheckResponse, Feed, FeedRequest, GDACS_EVENTS, MET_WARNINGS, STATION_POSITION,
    USGS_QUAKES, flights_near,
};

use crate::sources::FLIGHT_POINT;

/// How the app names itself to every source.
pub const USER_AGENT: &str = "tidevann-control-example/0.1 (sokkel-gpui example)";

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

/// The longest an answer's own `Expires` may put off the next request.
const MOST_EXPIRES: i64 = HOUR;

/// An answer to give again at the next start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Copy {
    pub at: i64,
    pub body: String,
}

/// An answer kept, and when the source gave it.
struct Good {
    at: i64,
    answer: CheckResponse,
}

#[derive(Default)]
struct Held {
    good: Option<Good>,
    /// Until when `good` is given without asking.
    fresh_until: i64,
    /// Until when the source is not asked, whatever is kept.
    hold_until: i64,
    /// When it was asked in the last day, for a source with a budget.
    asked: VecDeque<i64>,
    /// Those who wait for the request on its way; none while there is none.
    waiting: Vec<oneshot::Sender<CheckResponse>>,
}

/// One source as it is asked.
pub struct Line {
    /// The source's name, for what is said of it.
    who: &'static str,
    address: SharedString,
    /// How long after a request the source is asked again.
    every: i64,
    /// The same after a request that failed.
    retry: i64,
    /// Whether the answer's `Expires` puts the next request off, and its `Last-Modified` is sent back.
    conditional: bool,
    /// How long an answer stands in while the source does not answer; for good without one.
    stands_in: Option<i64>,
    /// The most requests in any 24 hours.
    a_day: usize,
    held: RefCell<Held>,
}

/// What comes of asking a source now.
enum Step {
    /// This is given at once.
    Given(CheckResponse),
    /// A request is on its way already.
    Wait,
    /// It is asked, with the `Last-Modified` of the answer kept.
    Ask(Option<SharedString>),
}

fn failed(at: i64, why: String) -> CheckResponse {
    CheckResponse {
        at,
        error: Some(why.into()),
        ..CheckResponse::default()
    }
}

fn seconds(wait: i64) -> String {
    match (wait + 999).div_euclid(1000).max(1) {
        1 => "1 second".into(),
        whole => format!("{whole} seconds"),
    }
}

impl Line {
    fn new(who: &'static str, feed: &Feed) -> Self {
        let every = feed.interval.as_millis() as i64;
        Self {
            who,
            address: feed.address.into(),
            every,
            retry: every,
            conditional: false,
            stands_in: None,
            a_day: usize::MAX,
            held: RefCell::default(),
        }
    }

    /// The source's answer, asked for now or kept from before.
    pub fn ask(self: &Rc<Self>, at: i64, cx: &mut App) -> Task<CheckResponse> {
        let step = self.step(at);
        if let Step::Given(answer) = step {
            return Task::ready(answer);
        }
        let (tell, told) = oneshot::channel();
        self.held.borrow_mut().waiting.push(tell);
        if let Step::Ask(modified) = step {
            let request = FeedRequest::new(self.address.clone()).user_agent(USER_AGENT);
            let request = match modified {
                Some(modified) => request.header("If-Modified-Since", modified),
                None => request,
            };
            let answer = request.send(at, cx);
            let line = self.clone();
            // on its own, so that a source switched off and on meets its answer and asks no more
            cx.spawn(async move |cx| {
                let answer = answer.await;
                let answered = cx.update(|cx| now(cx));
                let given = line.landed(at, answered, answer);
                let waiting = std::mem::take(&mut line.held.borrow_mut().waiting);
                for tell in waiting {
                    tell.send(given.clone()).ok();
                }
            })
            .detach();
        }
        cx.spawn(async move |_| {
            told.await
                .unwrap_or_else(|_| failed(at, "The request was dropped.".into()))
        })
    }

    fn step(&self, at: i64) -> Step {
        let mut held = self.held.borrow_mut();
        if !held.waiting.is_empty() {
            return Step::Wait;
        }
        while held.asked.front().is_some_and(|asked| at - asked >= 24 * HOUR) {
            held.asked.pop_front();
        }
        if at < held.fresh_until
            && let Some(answer) = held.stand_in(at, None)
        {
            return Step::Given(answer);
        }
        let spent = held.asked.len() >= self.a_day;
        let until = match held.asked.front().filter(|_| spent) {
            Some(first) => held.hold_until.max(first + 24 * HOUR),
            None => held.hold_until,
        };
        if at < until {
            let wait = seconds(until - at);
            let why = if spent {
                let (who, most) = (self.who, self.a_day);
                format!("{who} has been asked {most} times in the last 24 hours. It is asked again in {wait}.")
            } else {
                format!("{} is not asked again for {wait}.", self.who)
            };
            return Step::Given(held.stand_in(at, self.stands_in).unwrap_or_else(|| failed(at, why)));
        }
        // it is left alone from here, whatever comes of the request
        held.hold_until = at + self.every;
        if self.a_day < usize::MAX {
            held.asked.push_back(at);
        }
        let modified = held.good.as_ref().and_then(|good| good.answer.modified.clone());
        Step::Ask(modified.filter(|_| self.conditional))
    }

    /// Takes the answer to a request made at `at`, and gives what those who wait are to hear.
    fn landed(&self, at: i64, answered: i64, answer: CheckResponse) -> CheckResponse {
        let mut held = self.held.borrow_mut();
        let held = &mut *held;
        let expires = answer.expires;
        match (answer.status, &mut held.good) {
            (Some(200), good) => *good = Some(Good { at: answered, answer }),
            // still what it was
            (Some(304), Some(good)) => {
                good.at = answered;
                good.answer.latency = answer.latency;
            }
            _ => {
                held.hold_until = at + self.retry;
                let said = match answer.error.as_deref() {
                    Some(FeedRequest::LATE) => failed(at, format!("{} did not answer within 15 seconds.", self.who)),
                    Some(_) => failed(at, format!("{} could not be reached.", self.who)),
                    None => answer,
                };
                return held.stand_in(answered, self.stands_in).unwrap_or(said);
            }
        }
        let fresh = at + self.every;
        held.fresh_until = match expires.filter(|_| self.conditional) {
            Some(expires) => expires.min(answered + MOST_EXPIRES).max(fresh),
            None => fresh,
        };
        held.hold_until = held.fresh_until;
        held.stand_in(at, None)
            .unwrap_or_else(|| failed(at, "Nothing is kept.".into()))
    }

    /// The answer it keeps, to be given at the next start.
    pub fn copy(&self) -> Option<Copy> {
        let held = self.held.borrow();
        let good = held.good.as_ref()?;
        let body = good.answer.body.clone()?;
        Some(Copy { at: good.at, body })
    }

    /// Puts back an answer kept at the last start.
    pub fn put_back(&self, copy: Copy, now: i64) {
        let mut held = self.held.borrow_mut();
        let until = copy.at + self.every;
        if held.good.is_some() || copy.at > now || until <= now {
            return;
        }
        (held.fresh_until, held.hold_until) = (until, until);
        held.good = Some(Good {
            at: copy.at,
            answer: CheckResponse {
                at: copy.at,
                status: Some(200),
                json: serde_json::from_str(&copy.body).ok(),
                body: Some(copy.body),
                latency: Some(Duration::ZERO),
                ..CheckResponse::default()
            },
        });
    }
}

impl Held {
    /// The answer kept, as one to a request made at `at`, unless it is older than `most`.
    fn stand_in(&self, at: i64, most: Option<i64>) -> Option<CheckResponse> {
        let good = self.good.as_ref()?;
        let young = most.is_none_or(|most| at - good.at < most);
        young.then(|| CheckResponse {
            at,
            ..good.answer.clone()
        })
    }
}

/// The line to each source that is read live. They outlive a reset of the demo, as a source's limit
/// does.
pub struct Lines {
    pub quakes: Rc<Line>,
    pub disasters: Rc<Line>,
    pub warnings: Rc<Line>,
    pub flights: Rc<Line>,
    pub satellites: Rc<Line>,
    pub station: Rc<Line>,
}

impl Default for Lines {
    fn default() -> Self {
        let line = |who, feed| Line::new(who, &feed);
        let (point, miles) = FLIGHT_POINT;
        Self {
            quakes: line("The USGS", USGS_QUAKES).into(),
            disasters: line("GDACS", GDACS_EVENTS).into(),
            warnings: Rc::new(Line {
                conditional: true,
                ..line("MET Norway", MET_WARNINGS)
            }),
            flights: Rc::new(Line {
                address: flights_near(point, miles).into(),
                stands_in: Some(10 * MINUTE),
                a_day: 480,
                ..line("adsb.lol", ADSB_LOL)
            }),
            satellites: Rc::new(Line {
                retry: 15 * MINUTE,
                ..line("CelesTrak", CELESTRAK_STATIONS)
            }),
            station: line("wheretheiss.at", STATION_POSITION).into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(at: i64, status: u16) -> CheckResponse {
        CheckResponse {
            at,
            status: Some(status),
            body: Some(format!("read at {at}")),
            latency: Some(Duration::from_millis(80)),
            ..CheckResponse::default()
        }
    }

    /// What a source asked at `at` says: the body or the error, and whether it was asked.
    fn ask(line: &Line, at: i64, status: u16) -> (String, bool) {
        let (given, asked) = match line.step(at) {
            Step::Given(given) => (given, false),
            Step::Ask(_) => (line.landed(at, at + 80, answer(at, status)), true),
            Step::Wait => panic!("no request is on its way"),
        };
        let said = given.error.map(String::from).or(given.body);
        (said.unwrap_or_default(), asked)
    }

    #[test]
    fn a_source_is_asked_no_more_often_than_it_allows() {
        let quakes = Lines::default().quakes;
        assert_eq!(ask(&quakes, 0, 200), ("read at 0".into(), true));
        assert_eq!(ask(&quakes, 59_000, 200), ("read at 0".into(), false));
        assert_eq!(ask(&quakes, MINUTE, 200), ("read at 60000".into(), true));
        // the answer kept stands in while the source fails
        assert_eq!(ask(&quakes, 2 * MINUTE, 503), ("read at 60000".into(), true));
        assert_eq!(ask(&quakes, 2 * MINUTE + 5000, 200), ("read at 60000".into(), false));
    }

    #[test]
    fn a_source_that_failed_with_nothing_kept_says_why() {
        let satellites = Lines::default().satellites;
        let Step::Ask(None) = satellites.step(0) else {
            panic!("it is asked")
        };
        let unreached = failed(0, "no route".into());
        let said = satellites.landed(0, 100, unreached).error;
        assert_eq!(said.as_deref(), Some("CelesTrak could not be reached."));
        let (said, asked) = ask(&satellites, 14 * MINUTE + 59_500, 200);
        assert_eq!(
            (said.as_str(), asked),
            ("CelesTrak is not asked again for 1 second.", false)
        );
        assert!(ask(&satellites, 15 * MINUTE, 200).1);
        assert!(!ask(&satellites, 2 * HOUR, 200).1, "one download for each update");
    }

    #[test]
    fn the_warnings_are_left_alone_until_their_answer_expires() {
        let warnings = Lines::default().warnings;
        let Step::Ask(None) = warnings.step(0) else {
            panic!("it is asked")
        };
        let first = CheckResponse {
            expires: Some(4 * MINUTE),
            modified: Some("Wed, 18 Nov 2026 08:40:11 GMT".into()),
            ..answer(0, 200)
        };
        warnings.landed(0, 80, first);
        assert!(!ask(&warnings, 3 * MINUTE, 200).1);
        let Step::Ask(Some(modified)) = warnings.step(4 * MINUTE) else {
            panic!("it is asked whether anything changed")
        };
        assert_eq!(modified, "Wed, 18 Nov 2026 08:40:11 GMT");
        let same = CheckResponse {
            expires: Some(100 * HOUR),
            ..answer(4 * MINUTE, 304)
        };
        let given = warnings.landed(4 * MINUTE, 4 * MINUTE, same);
        assert_eq!((given.status, given.body.as_deref()), (Some(200), Some("read at 0")));
        assert!(!ask(&warnings, HOUR + 3 * MINUTE, 200).1);
        assert!(ask(&warnings, HOUR + 4 * MINUTE, 200).1, "an hour at the most");
    }

    #[test]
    fn the_flights_have_a_budget_for_a_day_and_an_old_answer_does_not_stand_in() {
        let flights = Lines::default().flights;
        assert_eq!(flights.address, "https://api.adsb.lol/v2/point/60.20/5.20/250");
        for minute in 0..480 {
            assert!(ask(&flights, minute * MINUTE, 200).1);
        }
        assert_eq!(ask(&flights, 480 * MINUTE, 200), ("read at 28740000".into(), false));
        let (said, asked) = ask(&flights, 500 * MINUTE, 200);
        assert!(
            !asked && said.starts_with("adsb.lol has been asked 480 times"),
            "{said}"
        );
        assert!(ask(&flights, 24 * HOUR, 200).1);
    }

    #[test]
    fn the_elements_kept_at_the_last_start_are_not_asked_for_again() {
        let before = Lines::default().satellites;
        ask(&before, HOUR, 200);
        let copy = before.copy().expect("an answer is kept");
        let line = Lines::default().satellites;
        line.put_back(copy.clone(), 2 * HOUR);
        assert_eq!(ask(&line, 2 * HOUR, 200), (format!("read at {HOUR}"), false));
        let late = Lines::default().satellites;
        late.put_back(copy, 4 * HOUR);
        assert!(ask(&late, 4 * HOUR, 200).1);
    }
}
