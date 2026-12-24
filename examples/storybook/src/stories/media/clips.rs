use gpui::{AnyView, App, Context, Modifiers, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{Button, DragData, DragPreview, KindColor, col, row};
use sokkel_gpui_media::{
    ClipChange, ClipDelete, ClipDrop, ClipSplit, ClipTimeline, ClipTrackChange, ClipTrackKind, TimelineClip,
    TimelineTrack, TrackChange, clip_zoom_step,
};

use crate::Story;

/// The harbor project's edit, and what is held of it.
struct Editor {
    tracks: Vec<TimelineTrack>,
    clips: Vec<TimelineClip>,
    playhead: f64,
    selected: Vec<SharedString>,
    zoom: Option<f32>,
    fit: f32,
    bin: bool,
}

/// How loud surf is: swells over a low roar.
fn surf() -> Vec<f32> {
    let loud = |nth: usize| {
        let x = nth as f32;
        let swell = (x * 0.11).sin().abs() * 0.7;
        let grain = ((x * 7.3).sin() * 43.7).fract().abs() * 0.3;
        (0.1 + swell * (0.7 + grain)).min(1.0)
    };
    (0..240).map(loud).collect()
}

fn editor(cx: &mut App, change: impl FnOnce(&mut Editor)) -> AnyView {
    let source = |id: &'static str, track, start, length, from, name, whole, color| {
        TimelineClip::new(id, track, start, length, name)
            .in_point(from)
            .source_duration(whole)
            .color(color)
    };
    let mut editor = Editor {
        tracks: vec![
            TimelineTrack::new("T1", "Titles", ClipTrackKind::Title),
            TimelineTrack::new("V1", "Picture", ClipTrackKind::Video),
            TimelineTrack::new("A1", "Sound 1", ClipTrackKind::Audio),
            TimelineTrack::new("A2", "Sound 2", ClipTrackKind::Audio),
        ],
        clips: vec![
            TimelineClip::new("t1", "T1", 0.0, 4.0, "Harbor morning"),
            TimelineClip::new("t2", "T1", 20.0, 3.5, "High water at 06:40"),
            source("v1", "V1", 0.0, 8.0, 2.0, "Harbor at dawn", 24.0, KindColor::Blue),
            source("v2", "V1", 8.0, 6.0, 4.0, "Lighthouse beam", 18.0, KindColor::Violet),
            source("v3", "V1", 14.0, 6.0, 1.0, "Ferry route", 20.0, KindColor::Teal),
            source("v4", "V1", 20.0, 6.0, 5.0, "Tide chart", 12.0, KindColor::Blue),
            source(
                "a1",
                "A1",
                0.0,
                26.0,
                0.0,
                "Surf on the breakwater",
                30.0,
                KindColor::Teal,
            )
            .waveform(surf()),
        ],
        playhead: 4.0,
        selected: Vec::new(),
        zoom: None,
        fit: 1.0,
        bin: false,
    };
    change(&mut editor);
    cx.new(|_| editor).into()
}

impl Editor {
    fn split(&mut self, id: &str, at: f64) {
        let Some(place) = self.clips.iter().position(|clip| clip.id == id) else {
            return;
        };
        let mut rest = self.clips[place].clone();
        let into = at - rest.start;
        self.clips[place].duration = into;
        rest.id = format!("{id}-rest").into();
        (rest.start, rest.in_point, rest.duration) = (at, rest.in_point + into, rest.duration - into);
        self.clips.insert(place + 1, rest);
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // a handler that changes the editor and draws it again
        macro_rules! hears {
            (|$this:ident, $name:ident: $kind:ty| $body:expr) => {
                cx.listener(|$this, $name: $kind, _, cx| {
                    $body;
                    cx.notify();
                })
            };
        }
        let timeline = ClipTimeline::new("edit", self.tracks.clone(), self.clips.clone())
            .duration(30.0)
            .playhead(self.playhead)
            .selected(self.selected.clone())
            .zoom(self.zoom)
            .on_playhead_change(hears!(|this, at: &f64| this.playhead = *at))
            .on_select(hears!(|this, ids: &[SharedString]| this.selected = ids.to_vec()))
            .on_zoom_change(hears!(|this, zoom: &f32| this.zoom = Some(*zoom)))
            .on_fit_change(hears!(|this, fit: &f32| this.fit = *fit))
            .on_split(hears!(|this, cut: &ClipSplit| this.split(&cut.id, cut.at)))
            .on_delete(hears!(|this, gone: &ClipDelete| {
                this.clips.retain(|clip| !gone.ids.contains(&clip.id))
            }))
            .on_clips_change(hears!(|this, changes: &[ClipChange]| {
                for change in changes {
                    let clip = this.clips.iter_mut().find(|clip| clip.id == change.id);
                    clip.into_iter().for_each(|clip| change.apply(clip));
                }
            }))
            .on_track_change(hears!(|this, asked: &ClipTrackChange| {
                for track in this.tracks.iter_mut().filter(|track| track.id == asked.track) {
                    match asked.change {
                        TrackChange::Muted(on) => track.muted = on,
                        TrackChange::Hidden(on) => track.hidden = on,
                        TrackChange::Locked(on) => track.locked = on,
                    }
                }
            }))
            .accepts(|_, track| track.kind == ClipTrackKind::Audio)
            .drop_duration(|_| Some(6.0))
            .on_drop(hears!(|this, drop: &ClipDrop| {
                let id = format!("{}-{}", drop.data.id, this.clips.len());
                let clip = TimelineClip::new(id, drop.track.clone(), drop.at, 6.0, drop.data.label.clone());
                this.clips.push(clip.waveform(surf()));
            }));
        let sound = DragData::new("sound", "gulls", "Gulls");
        let bin = self.bin.then(|| {
            row()
                .gap(px(8.0))
                .child(
                    div()
                        .id("gulls")
                        .on_drag(sound.clone(), DragPreview::new)
                        .child(Button::new("gulls", "Gulls").outline()),
                )
                .child(
                    Button::new("in", "Zoom in")
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.zoom = Some(clip_zoom_step(this.zoom.unwrap_or(this.fit), 1));
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("fit", "Fit")
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.zoom = None;
                            cx.notify();
                        })),
                )
        });
        crate::page()
            .gap(px(12.0))
            .children(bin)
            .child(col().w_full().flex_1().min_h_0().child(timeline))
    }
}

const BEAM: &str = "Lighthouse beam, 00:00:08:00 to 00:00:14:00";
const CHART: &str = "Tide chart, 00:00:20:00 to 00:00:26:00";

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Clip timeline", "edit", (960.0, 310.0), |_, cx| {
            editor(cx, |edit| {
                edit.selected = vec!["v2".into()];
                edit.tracks[2].locked = true;
            })
        })
        .act("focus", |s| {
            s.click(BEAM);
            s.keys("right shift-right tab");
        }),
        Story::new("Clip timeline", "cut", (960.0, 354.0), |_, cx| {
            editor(cx, |edit| {
                edit.playhead = 10.0;
                edit.bin = true;
            })
        })
        .light_only()
        .act("moving", |s| {
            let at = s.find(CHART).center();
            s.drag_and_hold(at, at + point(px(90.0), px(4.0)));
        })
        .act("moved", |s| {
            let at = s.find(CHART).center();
            s.drag(at, at + point(px(90.0), px(0.0)));
        })
        .act("trimming", |s| {
            let clip = s.find(BEAM);
            let at = point(clip.right() - px(3.0), clip.center().y);
            s.drag_and_hold(at, at - point(px(97.0), px(0.0)));
        })
        .act("split", |s| {
            s.click(BEAM);
            s.keys("s");
        })
        .act("arriving", |s| {
            let from = s.find("Gulls").center();
            let to = s.find("Surf on the breakwater, 00:00:00:00 to 00:00:26:00").center();
            s.drag_and_hold(from, to + point(px(0.0), px(56.0)));
        })
        .act("dropped", |s| {
            let from = s.find("Gulls").center();
            let to = s.find("Surf on the breakwater, 00:00:00:00 to 00:00:26:00").center();
            s.drag(from, to + point(px(0.0), px(56.0)));
        })
        .act("zoomed", |s| {
            let at = s.find(BEAM).center();
            s.scroll(at, point(px(0.0), px(120.0)), Modifiers::command());
        }),
        Story::new("Clip timeline", "narrow", (420.0, 260.0), |_, cx| {
            editor(cx, |edit| {
                edit.tracks[2].muted = true;
                edit.tracks[1].hidden = true;
                edit.playhead = 23.0;
            })
        })
        .light_only(),
    ]
}
