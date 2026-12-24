use gpui::{AnyView, App, Context, Render, Window, div, prelude::*, px};
use sokkel_gpui::{
    Chip, ControlSize, DragData, DragPreview, Icon, PropertyGroup, PropertyRow, Reference, ReferenceField,
    SearchSource, col, icons, probe, row,
};

use crate::{Story, page};

/// The assets of a harbor scene.
fn assets() -> Vec<Reference> {
    let asset = |id: &'static str, label: &'static str, kind: &'static str, icon: Icon| {
        Reference::new(id, label).kind(kind).icon(icon)
    };
    vec![
        asset("beam-cookie", "beam_cookie", "texture", icons::IMAGE),
        asset("wood-albedo", "wood_albedo", "texture", icons::IMAGE),
        asset("foghorn", "foghorn", "audio", icons::AUDIO_LINES),
        asset("gulls", "gulls", "audio", icons::AUDIO_LINES),
        asset("beam", "beam.lua", "script", icons::FILE_CODE),
        asset("skiff", "Skiff", "prefab", icons::BOX),
        asset("trawler", "Trawler", "prefab", icons::BOX),
        asset("buoy", "Buoy", "prefab", icons::BOX),
    ]
}

fn named(id: &str) -> Option<Reference> {
    assets().into_iter().find(|asset| asset.id == id)
}

struct Scene {
    cookie: Option<Reference>,
    clip: Option<Reference>,
    target: Option<Reference>,
}

impl Render for Scene {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field =
            |id: &'static str, label: &'static str| ReferenceField::new(id, label, SearchSource::held(assets()));
        let cookie = field("cookie", "Cookie")
            .accept(["texture"])
            .size(ControlSize::Sm)
            .value(self.cookie.clone())
            .on_change(cx.listener(|this, value: &Option<Reference>, _, cx| {
                this.cookie = value.clone();
                cx.notify();
            }));
        let clip = field("clip", "Clip")
            .accept(["audio"])
            .size(ControlSize::Xs)
            .value(self.clip.clone())
            .on_change(cx.listener(|this, value: &Option<Reference>, _, cx| {
                this.clip = value.clone();
                cx.notify();
            }));
        let target = field("target", "Target")
            .invalid(true)
            .value(self.target.clone())
            .on_change(cx.listener(|this, value: &Option<Reference>, _, cx| {
                this.target = value.clone();
                cx.notify();
            }));
        let carried = assets().into_iter().skip(1).step_by(2).map(|asset| {
            let kind = asset.kind.clone().unwrap_or_default();
            let drag = DragData::new(kind, asset.id.clone(), asset.label.clone()).icon(asset.icon);
            div()
                .id(asset.id.clone())
                .relative()
                .on_drag(drag, |drag, offset, window, cx| {
                    DragPreview::new(drag, offset, window, cx)
                })
                .child(Chip::new("chip", asset.label.clone()))
                .child(probe(format!("carry {}", asset.label)))
        });
        page().child(
            col()
                .w(px(320.0))
                .gap(px(20.0))
                .child(
                    PropertyGroup::new()
                        .child(PropertyRow::new("cookie row", "Cookie").child(cookie))
                        .child(PropertyRow::new("clip row", "Clip").dense().child(clip))
                        .child(
                            PropertyRow::new("prefab row", "Prefab").child(
                                field("prefab", "Prefab")
                                    .size(ControlSize::Sm)
                                    .value(named("skiff"))
                                    .disabled(true),
                            ),
                        ),
                )
                .child(target)
                .child(row().flex_wrap().gap(px(8.0)).children(carried)),
        )
    }
}

pub fn stories() -> Vec<Story> {
    fn scene(_: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Scene {
            cookie: None,
            clip: named("foghorn"),
            target: named("skiff"),
        })
        .into()
    }
    vec![
        Story::new("Reference field", "Fields", (368.0, 440.0), scene)
            .act("list", |s| s.click("Pick"))
            .act("chosen by key", |s| {
                s.click("Pick");
                s.keys("down enter");
            })
            .act("cleared", |s| s.click("Clear"))
            .act("over", |s| {
                let (from, to) = (s.find("carry wood_albedo").center(), s.find("Cookie").center());
                s.drag_and_hold(from, to);
            })
            .act("not taken", |s| {
                let (from, to) = (s.find("carry gulls").center(), s.find("Cookie").center());
                s.drag_and_hold(from, to);
            })
            .act("dropped", |s| {
                let (from, to) = (s.find("carry gulls").center(), s.find("Target").center());
                s.drag(from, to);
            }),
    ]
}
