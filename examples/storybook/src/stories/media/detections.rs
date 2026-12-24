use gpui::{AnyView, App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::detections::{DetectionTiming, detection_at};
use sokkel_gpui::{TextExt, TextRole, TrackAffiliation, col, row, tokens};
use sokkel_gpui_media::{
    DetectionGallery, DetectionLook, DetectionOverlay, DetectionTimeline, Sighting, VideoFollow, VideoPicture,
};

use super::street;
use crate::{Story, still};

fn looks(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let looks = [
        ("Box", DetectionLook::Box, None),
        ("Brackets, one selected", DetectionLook::Brackets, Some("p-17".into())),
        ("Marker, one selected", DetectionLook::Marker, Some("p-23".into())),
    ];
    row()
        .w_full()
        .gap(px(16.0))
        .children(looks.map(|(name, look, selected)| {
            let overlay = DetectionOverlay::new((name, 1_usize), &street::seen(), 4.0)
                .look(look)
                .selected(selected);
            col()
                .flex_1()
                .min_w_0()
                .gap(px(6.0))
                .child(VideoPicture::new(name, street::frame(&t, 4.0)).layer(overlay))
                .child(
                    div()
                        .text_role(&t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .child(name),
                )
        }))
}

/// The clip with a moment, a detection picked in it and the one followed.
struct Clip {
    time: f64,
    picked: Option<SharedString>,
    followed: Option<&'static str>,
}

impl Render for Clip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let seen = street::seen();
        let pick = cx.listener(|this, id: &Option<SharedString>, _, cx| {
            this.picked = id.clone();
            cx.notify();
        });
        let seek = cx.listener(|this, time: &f64, _, cx| {
            this.time = *time;
            cx.notify();
        });
        let overlay = DetectionOverlay::new("seen", &seen, self.time)
            .ids()
            .trail(2.0)
            .selected(self.picked.clone())
            .on_select(pick);
        let follow = self.followed.and_then(|id| seen.iter().find(|one| one.id == id));
        let follow = follow.map(|one| {
            VideoFollow::new("follow", one, self.time).on_release(cx.listener(|this, _, _, cx| {
                this.followed = None;
                cx.notify();
            }))
        });
        crate::page().child(
            col()
                .w_full()
                .gap(px(12.0))
                .child(
                    VideoPicture::new("clip", street::frame(&t, self.time))
                        .layer(overlay)
                        .follow(follow),
                )
                .child(
                    DetectionTimeline::new("timeline", street::spans())
                        .duration(street::LENGTH)
                        .time(self.time)
                        .on_seek(seek),
                ),
        )
    }
}

fn clip(cx: &mut App, followed: Option<&'static str>) -> AnyView {
    cx.new(|_| Clip {
        time: 4.5,
        picked: followed.map(Into::into),
        followed,
    })
    .into()
}

fn sightings(window: &mut Window, cx: &mut App) -> Vec<Sighting> {
    let t = tokens(window, cx);
    let mut all = Vec::new();
    for (nth, time) in [2.0, 4.0, 6.0, 9.0].into_iter().enumerate() {
        for one in street::seen() {
            let Some(found) = detection_at(&one, time, DetectionTiming { hold: 0.0, gap: 0.0 }) else {
                continue;
            };
            let sighting = Sighting::new(
                format!("{}@{time}", one.id),
                format!("14:02:0{time}"),
                street::frame(&t, time),
            )
            .label(one.label.clone().unwrap_or_default())
            .affiliation(one.affiliation)
            .place(["Harbor gate", "Juniper yard"][nth % 2])
            .found(found)
            .preview(street::frame(&t, time + 0.5))
            .alert(one.affiliation == Some(TrackAffiliation::Unknown));
            all.push(sighting);
        }
    }
    all
}

fn gallery(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let all = sightings(window, cx);
    DetectionGallery::new("gallery", all)
        .selected(SharedString::from("p-17@4"))
        .on_select(|_, _, _| {})
}

fn lanes(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    col()
        .w_full()
        .gap(px(24.0))
        .child(
            DetectionTimeline::new("read", street::spans())
                .duration(street::LENGTH)
                .time(4.0),
        )
        .child(
            DetectionTimeline::new("one", street::spans())
                .duration(street::LENGTH)
                .labels(["vehicle"])
                .on_seek(|_, _, _| {}),
        )
}

const VEHICLE: &str = "vehicle v-4";

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Detection overlay", "looks", (960.0, 230.0), |_, cx| still(cx, looks)),
        Story::new("Detection overlay", "clip", (560.0, 440.0), |_, cx| clip(cx, None))
            .act("selected", |s| s.click(VEHICLE))
            .act("focus", |s| s.keys("tab")),
        Story::new("Video follow", "following", (560.0, 440.0), |_, cx| {
            clip(cx, Some("p-23"))
        })
        .act("lost", |s| s.keys("tab tab tab tab tab tab tab tab tab right")),
        Story::new("Detection timeline", "clip", (560.0, 440.0), |_, cx| clip(cx, None))
            .light_only()
            .act("scrubbed", |s| {
                let at = s.find("Time shown").center();
                s.drag(at, at + gpui::point(px(120.0), px(0.0)));
            })
            .act("sought", |s| s.click("Go to person p-23 at 0:06")),
        Story::new("Detection timeline", "lanes", (560.0, 240.0), |_, cx| still(cx, lanes)),
        Story::new("Detection timeline", "phone", (375.0, 420.0), |_, cx| clip(cx, None))
            .phone()
            .light_only(),
        Story::new("Detection gallery", "sightings", (680.0, 420.0), |_, cx| {
            still(cx, gallery)
        })
        .act("hover", |s| s.hover("Go to person at 14:02:02"))
        .act("focus", |s| s.keys("tab")),
    ]
}
