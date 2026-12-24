use gpui::{Context, IntoElement, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{
    Agenda, CalendarEvent, Day, KindColor, RunTimeline, TextExt, TextRole, TimelineLane, TimelineRun, col, scroll_area,
    tokens,
};

use super::NOW;
use crate::{Story, page, still};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Every `every` from `first` hours before now, `lasting` minutes each, the ones to come without a
/// state.
fn runs(job: &str, first: i64, every: i64, lasting: i64, failed: &[usize], shifted: i64) -> Vec<TimelineRun> {
    (0..)
        .map(|nth| (nth, NOW - first * HOUR + nth as i64 * every * HOUR))
        .take_while(|(_, at)| *at < NOW + 11 * HOUR)
        .map(|(nth, at)| {
            let id = format!("{job}-{nth}");
            if at > NOW {
                return TimelineRun::new(id, at + shifted);
            }
            let end = at + lasting * MINUTE;
            let run = TimelineRun::new(id, at);
            if end > NOW {
                run.end(NOW).status("running")
            } else {
                let status = if failed.contains(&nth) { "failed" } else { "succeeded" };
                if lasting > 0 {
                    run.end(end).status(status)
                } else {
                    run.status(status)
                }
            }
        })
        .collect()
}

fn lanes(shifted: &[(SharedString, i64)]) -> Vec<TimelineLane> {
    let by = |job: &str| {
        let moved = shifted.iter().filter(|(lane, _)| lane.as_ref() == job);
        moved.map(|(_, by)| by).sum()
    };
    let lane = |job: &'static str, detail: &'static str, first, every, lasting, failed: &[usize]| {
        TimelineLane::new(job, job, runs(job, first, every, lasting, failed, by(job))).detail(detail)
    };
    vec![
        lane("nightly-export", "every 6 hours, harbor", 11, 6, 52, &[]),
        lane("sync-inventory", "every hour, juniper", 11, 1, 0, &[3, 4]),
        lane("rebuild-index", "every 4 hours, larkspur", 8, 4, 95, &[0]),
        TimelineLane::new("total", "All jobs", runs("total", 11, 2, 0, &[1], 0))
            .detail("18 runs, 3 failed")
            .total(),
    ]
}

struct Shifts {
    chosen: Option<SharedString>,
    shifted: Vec<(SharedString, i64)>,
}

impl Render for Shifts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let timeline = RunTimeline::new("runs", NOW - 12 * HOUR, NOW + 12 * HOUR, lanes(&self.shifted))
            .now(NOW)
            .selected(self.chosen.clone())
            .on_select(cx.listener(|this, lane: &SharedString, _, cx| {
                this.chosen = Some(lane.clone());
                cx.notify();
            }))
            .on_shift({
                let this = cx.entity().downgrade();
                move |shift, _, cx| {
                    this.update(cx, |this, cx| {
                        this.shifted.push((shift.lane.clone(), shift.by));
                        cx.notify();
                    })
                    .ok();
                }
            });
        page().child(timeline)
    }
}

fn events() -> Vec<CalendarEvent> {
    let day = NOW.div_euclid(DAY) * DAY;
    let at = |days: i64, hour: i64, minute: i64| day + days * DAY + hour * HOUR + minute * MINUTE;
    vec![
        CalendarEvent::new("freeze", "Change freeze", at(0, 0, 0), at(1, 0, 0))
            .all_day()
            .color(KindColor::Pink),
        CalendarEvent::new("standup", "Morning watch", at(0, 9, 0), at(0, 9, 15))
            .detail("ada, grace, linus")
            .color(KindColor::Green),
        CalendarEvent::new("cutover", "Harbor cutover", at(0, 13, 0), at(0, 15, 30))
            .detail("The scheduler stops first, and grace starts it again once the archive has answered twice")
            .color(KindColor::Violet),
        CalendarEvent::new("review", "Run review", at(0, 16, 0), at(0, 16, 45)).detail("margaret"),
        CalendarEvent::new("declined", "Budget", at(1, 10, 0), at(1, 11, 0)).muted(),
        CalendarEvent::new("rebuild", "Rebuild index", at(1, 22, 0), at(2, 2, 0))
            .detail("larkspur")
            .color(KindColor::Teal),
        CalendarEvent::new("retro", "Look back on the week", at(4, 14, 0), at(4, 15, 0)).color(KindColor::Jade),
    ]
}

fn agenda(id: &'static str) -> Agenda {
    let today = Day::from_ymd(2026, 12, 3);
    Agenda::new(id, (0..6).map(|days| today.plus(days)), events()).now(NOW)
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("RunTimeline", "Jobs", (980.0, 350.0), |_, cx| {
            cx.new(|_| Shifts {
                chosen: Some("nightly-export".into()),
                shifted: Vec::new(),
            })
            .into()
        })
        .act("focus_name", |s| s.keys("tab"))
        .act("focus_handle", |s| s.keys("tab tab"))
        .act("shifted_by_key", |s| s.keys("tab tab right right"))
        .act("lane_hover", |s| s.hover("sync-inventory"))
        .act("lane_pressed", |s| s.click("sync-inventory"))
        .act("dragging", |s| {
            let from = s.find("Upcoming runs of nightly-export").center();
            s.drag_and_hold(from, from + point(px(90.0), px(10.0)));
        })
        .act("dropped", |s| {
            let from = s.find("Upcoming runs of nightly-export").center();
            s.drag(from, from + point(px(90.0), px(10.0)));
        })
        .act("before_now", |s| {
            let from = s.find("Upcoming runs of nightly-export").center();
            s.drag_and_hold(from, from - point(px(300.0), px(0.0)));
        })
        .act("put_back", |s| {
            let from = s.find("Upcoming runs of nightly-export").center();
            s.drag_and_hold(from, from + point(px(90.0), px(10.0)));
            s.keys("escape");
        }),
        Story::new("RunTimeline", "Narrow", (460.0, 350.0), |_, cx| {
            still(cx, |_, _| {
                RunTimeline::new("runs", NOW - 6 * HOUR, NOW + 2 * HOUR, lanes(&[]))
                    .now(NOW)
                    .on_select(|_, _, _| {})
            })
        }),
        Story::new("RunTimeline", "Past days", (980.0, 260.0), |_, cx| {
            still(cx, |_, _| {
                RunTimeline::new("runs", NOW - 9 * DAY, NOW, lanes(&[]).into_iter().take(3)).no_legend()
            })
        })
        .light_only(),
        Story::new("Agenda", "Days", (560.0, 720.0), |_, cx| {
            still(cx, |_, _| agenda("days").on_select(|_, _, _| {}))
        })
        .act("hover", |s| s.hover("09:00 09:15, Morning watch, ada, grace, linus"))
        .act("focus", |s| s.keys("tab tab")),
        Story::new("Agenda", "Scrolled", (560.0, 320.0), |_, cx| {
            still(cx, |window, cx| {
                let list = agenda("days").show_empty_days().detail(|event, window, cx| {
                    let t = tokens(window, cx);
                    col()
                        .gap(px(4.0))
                        .child(div().text_role(&t, TextRole::Action).child(event.title.clone()))
                        .children(event.detail.clone())
                });
                col()
                    .w_full()
                    .h(px(272.0))
                    .child(scroll_area("scrolls", window, cx, |el| el.child(list)))
            })
        })
        .act("stuck", |s| {
            s.scroll(
                point(px(200.0), px(150.0)),
                point(px(0.0), px(-120.0)),
                Default::default(),
            );
        })
        .act("pushed", |s| {
            s.scroll(
                point(px(200.0), px(150.0)),
                point(px(0.0), px(-318.0)),
                Default::default(),
            );
        })
        .act("details", |s| s.click("09:00 09:15, Morning watch, ada, grace, linus")),
        Story::new("Agenda", "Nothing", (560.0, 120.0), |_, cx| {
            still(cx, |_, _| {
                Agenda::new(
                    "none",
                    (0..6).map(|days| Day::from_ymd(2026, 12, 3).plus(days)),
                    Vec::new(),
                )
            })
        })
        .light_only(),
    ]
}
