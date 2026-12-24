use gpui::{AnyView, App, Context, Div, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{
    ComponentSection, ControlSize, MenuItem, NumberField, PropertyGroup, PropertyRow, Scrub, ScrubRange, Select,
    TextExt, TextRole, Typed, Unfoldable, col, icons, tokens,
};

use crate::{Story, page};

struct Light {
    intensity: f64,
    shadows: SharedString,
}

fn light(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Light {
        intensity: 0.8,
        shadows: "Soft".into(),
    })
    .into()
}

impl Render for Light {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let range = ScrubRange {
            min: Some(0.0),
            ..ScrubRange::new(0.1)
        };
        let moved = cx.listener(|this, value: &f64, _, cx| {
            this.intensity = *value;
            cx.notify();
        });
        let shadows = |id: &'static str| {
            Select::new(id, "Shadows", ["None", "Soft", "Hard"])
                .value(self.shadows.clone())
                .size(ControlSize::Sm)
                .full()
                .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                    this.shadows = value.clone();
                    cx.notify();
                }))
        };
        page().child(
            col()
                .w_full()
                .gap(px(20.0))
                .text_role(&t, TextRole::Sm)
                .child(
                    PropertyGroup::new()
                        .child(
                            PropertyRow::new("intensity", "Intensity")
                                .scrub(Scrub::new(Some(self.intensity), range, move |value, window, cx| {
                                    moved(&value, window, cx)
                                }))
                                .child(format!("{:.1}", self.intensity)),
                        )
                        .child(PropertyRow::new("shadows", "Shadows").child(shadows("group")))
                        .child(PropertyRow::new("cookie", "Projected texture").child("harbor-lamp.png"))
                        .child(
                            Unfoldable::new("more", "More")
                                .default_open(true)
                                .child(PropertyRow::new("nested", "Nested").child("The same column")),
                        ),
                )
                .child(
                    PropertyGroup::new()
                        .label_width(16.0)
                        .child(
                            PropertyRow::new("near", "Near")
                                .dense()
                                .child(div().tabular().child("0.10")),
                        )
                        .child(
                            PropertyRow::new("far", "Far")
                                .dense()
                                .child(div().tabular().child("1,000.00")),
                        ),
                ),
        )
    }
}

/// A light's parts, one of them turned off and one folded.
fn parts(_: &mut Window, _: &mut App) -> Div {
    let menu = || {
        vec![
            MenuItem::action("Reset", |_, _, _| {}).icon(icons::ROTATE_CCW).into(),
            MenuItem::action("Copy values", |_, _, _| {}).disabled(true).into(),
            MenuItem::Separator,
            MenuItem::action("Remove", |_, _, _| {})
                .icon(icons::TRASH_2)
                .destructive()
                .into(),
        ]
    };
    let number = |id: &'static str, label: &'static str, value: f64| {
        PropertyRow::new((id, 0usize), label)
            .child(NumberField::new(id, label).bare().size(ControlSize::Xs).value(value))
    };
    col()
        .w_full()
        .child(
            ComponentSection::new("light", "Beam light")
                .icon(icons::LIGHTBULB)
                .default_enabled(true)
                .menu(menu())
                .child(number("intensity", "Intensity", 0.8))
                .child(number("range", "Range", 24.0)),
        )
        .child(
            ComponentSection::new("horn", "Foghorn, on the seaward side of the harbor wall")
                .icon(icons::AUDIO_LINES)
                .default_enabled(false)
                .menu(menu())
                .child(number("volume", "Volume", 0.5))
                .child(PropertyRow::new("clip", "Clip").child("foghorn.wav")),
        )
        .child(
            ComponentSection::new("sky", "Sky")
                .default_open(false)
                .child(number("haze", "Haze", 0.1)),
        )
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Property row", "Group", (360.0, 320.0), light)
            .act("hover", |s| s.hover("Intensity"))
            .act("scrubbed", |s| {
                let at = s.find("Intensity").center();
                s.drag_and_hold(at, at + point(px(24.0), px(0.0)));
            }),
        Story::new("Property row", "Phone", (360.0, 400.0), light)
            .phone()
            .light_only(),
        Story::new("Component section", "Parts", (320.0, 360.0), |_, cx| {
            crate::still(cx, parts)
        })
        .act("folded", |s| {
            s.click("Beam light");
            s.hover("Sky");
        })
        .act("menu", |s| s.click("More actions"))
        .act("by key", |s| s.keys("tab enter")),
    ]
}
