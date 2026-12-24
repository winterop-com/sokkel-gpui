use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Context, Entity, ImageSource, RenderImage, Window, div, point, prelude::*, px};
use sokkel_gpui::{
    ChipTone, Filter, FilterOperator, RosterTrack, Sort, TrackAffiliation, TrackCard, TrackKind, TrackRoster,
    TrackState, col, row,
};
use sokkel_gpui_maps::{MapControls, MapState, MapView, TrackLayer};

use super::fleet::{routes, watch_at};
use super::scene::coast;
use crate::{Story, still};

/// The moment every freshness counts from.
const NOW: i64 = 1_780_000_000_000;

fn harbor_picture() -> ImageSource {
    // gpui holds a picture's colors as blue, green, red
    let pixels = image::RgbaImage::from_fn(80, 80, |x, y| {
        image::Rgba(match (x, y) {
            (0..=38, _) if y > 30 => [59, 84, 61, 255],
            (39.., _) if y > 30 => [178, 150, 36, 255],
            _ => [210, 196, 168, 255],
        })
    });
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])).into()
}

/// The watch's own tracks, as a list says them.
fn listed() -> Vec<RosterTrack> {
    watch_at(0.0, false, &routes())
        .into_iter()
        .enumerate()
        .map(|(i, track)| {
            let heard = [1, 20, 45, 2, 540, 12, 95, 1][i % 8];
            let states: &[TrackState] = match i % 5 {
                0 => &[TrackState::new("Tasked", ChipTone::Info)],
                2 => &["Simulated".into()],
                _ => &[],
            };
            let heading = track.heading.unwrap_or(0.0);
            let name = track.label.unwrap_or_else(|| track.id.clone());
            let listed = RosterTrack::new(track.id, name, track.kind, track.affiliation)
                .states(states.to_vec())
                .updated_at(NOW - heard * 1000);
            match track.kind {
                TrackKind::Sensor => listed.thumbnail(harbor_picture()),
                _ => listed
                    .heading(heading)
                    .detail(format!("{} kn · {heading:03.0}°", 8 + i * 3)),
            }
        })
        .collect()
}

fn hostile_or_unknown() -> Filter {
    Filter::new("affiliation", FilterOperator::OneOf, ["hostile", "unknown"])
}

/// A roster beside a map, one selection between them.
struct Watch {
    map: Entity<MapState>,
}

impl Render for Watch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picked = self.map.read(cx).selected().cloned();
        let map = self.map.clone();
        let roster = TrackRoster::new("roster", "Tracks", listed())
            .now(NOW)
            .selected(picked)
            .default_folded_groups(["neutral"])
            .on_select(move |id, _, cx| {
                map.update(cx, |map, cx| map.select(Some(id.clone()), cx));
            });
        crate::page().child(
            row()
                .size_full()
                .gap(px(12.0))
                .child(div().w(px(360.0)).h_full().child(roster))
                .child(
                    div().flex_1().h_full().child(
                        MapView::new(&self.map, "Harbor watch")
                            .basemap(coast())
                            .controls(MapControls::none())
                            .with(TrackLayer::new(watch_at(0.0, false, &routes()))),
                    ),
                ),
        )
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Track card", "cards", (420.0, 520.0), |_, cx| {
            let judged = Rc::new(RefCell::new(TrackAffiliation::Pending));
            still(cx, move |_, _| {
                let card = |id: &'static str, name: &'static str, kind, of| TrackCard::new(id, name, kind, of).now(NOW);
                let to = judged.clone();
                let of = *judged.borrow();
                col()
                    .w_full()
                    .gap(px(12.0))
                    .child(
                        card("new", "New 33", TrackKind::Vessel, of)
                            .code(Some("new-33".into()))
                            .heading(330.0)
                            .detail(Some("9 kn · 330°".into()))
                            .updated_at(Some(NOW - 6_000))
                            .on_select(|_, _, _| {})
                            .on_affiliation_change(move |judged, window, _| {
                                *to.borrow_mut() = *judged;
                                window.refresh();
                            }),
                    )
                    .child(
                        card("contact", "Contact 14", TrackKind::Vessel, TrackAffiliation::Hostile)
                            .code(Some("contact-14".into()))
                            .heading(110.0)
                            .states([TrackState::new("Tasked", ChipTone::Info), "Simulated".into()])
                            .detail(Some("16 kn · 110°".into()))
                            .updated_at(Some(NOW - 540_000))
                            .selected(true)
                            .on_select(|_, _, _| {}),
                    )
                    .child(
                        card("radar", "Harbor radar", TrackKind::Sensor, TrackAffiliation::Friend)
                            .thumbnail(harbor_picture())
                            .states([TrackState::new("Live", ChipTone::Good)])
                            .updated_at(None),
                    )
                    .child(
                        card(
                            "long",
                            "Survey aircraft of the harbor district, northern leg",
                            TrackKind::Aircraft,
                            TrackAffiliation::Neutral,
                        )
                        .code(Some("survey-aircraft-northern-leg".into()))
                        .heading(45.0)
                        .updated_at(Some(NOW - 45_000)),
                    )
                    .child(
                        card("row", "Pass 4", TrackKind::Satellite, TrackAffiliation::Unknown)
                            .code(Some("Pass 4".into()))
                            .unframed(),
                    )
            })
        })
        .act("menu", |s| s.click("Affiliation: Pending. Change"))
        .act("judged", |s| {
            s.click("Affiliation: Pending. Change");
            s.click("Hostile");
        })
        .act("hover", |s| s.hover("New 33"))
        .act("focus", |s| s.keys("tab")),
        Story::new("Track roster", "beside a map", (900.0, 640.0), |_, cx| {
            let map = cx.new(|_| MapState::at((60.6, 5.0), 5.0));
            cx.new(|_| Watch { map }).into()
        })
        .act("picked", |s| s.click("Pilot 2"))
        .act("picked on the map", |s| {
            s.click("Friend");
            s.press_at(point(px(618.0), px(339.0)), 1);
        })
        .act("typed", |s| {
            s.keys("/");
            s.type_text("contact");
        })
        .act("sorts", |s| s.click("Name")),
        Story::new("Track roster", "filtered", (480.0, 420.0), |_, cx| {
            still(cx, |_, _| {
                TrackRoster::new("roster", "Tracks", listed())
                    .now(NOW)
                    .default_filters([hostile_or_unknown()])
                    .default_sort(Sort::up("updated"))
                    .on_affiliation_change(|_, _, _| {})
            })
        })
        .act("empty", |s| {
            s.keys("/");
            s.type_text("harbor radar");
        }),
        Story::new("Track roster", "phone", (390.0, 560.0), |_, cx| {
            still(cx, |_, _| {
                TrackRoster::new("roster", "Tracks", listed())
                    .now(NOW)
                    .on_affiliation_change(|_, _, _| {})
                    .on_select(|_, _, _| {})
            })
        })
        .phone()
        .light_only(),
    ]
}
