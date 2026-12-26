use gpui::{AnyView, App, SharedString, Window, point, prelude::*, px};
use sokkel_gpui::numbers::{number_to, read_in};
use sokkel_gpui::{
    ControlSize, Fielded, Issue, IssuePlacement, NumberField, PropertyGroup, PropertyRow, SliderField, Typed, col, row,
};

use super::{hold, put};
use crate::{Story, page};

struct Limits {
    timeout: Option<f64>,
    retries: Option<f64>,
    share: Option<f64>,
}

fn numbers(_: &mut Window, cx: &mut App) -> AnyView {
    let held = Limits {
        timeout: Some(3600.5),
        retries: Some(3.0),
        share: Some(140.0),
    };
    hold(cx, held, |held, _, cx| {
        let left = col()
            .flex_1()
            .min_w_0()
            .gap(px(16.0))
            .child(
                NumberField::new("timeout", "Timeout")
                    .suffix("s")
                    .scrub()
                    .value(held.timeout)
                    .on_change(put(cx, |held: &mut Limits, value| held.timeout = value)),
            )
            .child(
                NumberField::new("retries", "Retries")
                    .integer()
                    .stepper()
                    .min(0.0)
                    .max(5.0)
                    .value(held.retries)
                    .on_change(put(cx, |held: &mut Limits, value| held.retries = value)),
            )
            .child(
                NumberField::new("share", "Share of the disk")
                    .suffix("%")
                    .max(100.0)
                    .value(held.share)
                    .on_change(put(cx, |held: &mut Limits, value| held.share = value)),
            );
        let right = col()
            .flex_1()
            .min_w_0()
            .gap(px(16.0))
            .child(
                NumberField::new("empty", "Price")
                    .prefix("$")
                    .placeholder("0.00")
                    .places(2),
            )
            .child(
                NumberField::new("below", "Workers")
                    .integer()
                    .stepper()
                    .min(1.0)
                    .value(0.0)
                    .issue_placement(IssuePlacement::Below),
            )
            .child(
                NumberField::new("shut", "Port")
                    .value(8080.0)
                    .stepper()
                    .reason(SharedString::from("Set by the administrator")),
            );
        page().child(row().w_full().items_start().gap(px(24.0)).child(left).child(right))
    })
}

/// The marks of the app's locale beside those of a locale that the app gives.
fn marks(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, [Some(1250.5); 3], |held, _, cx| {
        page()
            .gap(px(16.0))
            .child(
                NumberField::new("plain", "Plain digits")
                    .suffix("m")
                    .value(held[0])
                    .on_change(put(cx, |held: &mut [Option<f64>; 3], value| held[0] = value)),
            )
            .child(
                NumberField::new("app", "Marks of the app's locale")
                    .suffix("m")
                    .localized()
                    .value(held[1])
                    .on_change(put(cx, |held: &mut [Option<f64>; 3], value| held[1] = value)),
            )
            .child(
                NumberField::new("given", "Marks of nb-NO")
                    .suffix("m")
                    .format(|value| number_to(value, 0..=20, "nb-NO"), |text| read_in(text, "nb-NO"))
                    .value(held[2])
                    .on_change(put(cx, |held: &mut [Option<f64>; 3], value| held[2] = value)),
            )
    })
}

fn sizes(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, Some(0.8), |value, _, cx| {
        let field = |id: &'static str, size: ControlSize| {
            NumberField::new(id, "Intensity")
                .bare()
                .size(size)
                .step(0.1)
                .min(0.0)
                .value(*value)
                .on_change(put(cx, |held, value| *held = value))
        };
        page().child(
            PropertyGroup::new()
                .child(PropertyRow::new("md", "Medium").child(field("md-field", ControlSize::Md).stepper()))
                .child(PropertyRow::new("sm", "Small").child(field("sm-field", ControlSize::Sm).stepper().scrub()))
                .child(
                    PropertyRow::new("xs", "Extra small")
                        .dense()
                        .child(field("xs-field", ControlSize::Xs).stepper().suffix("lx")),
                )
                .child(
                    PropertyRow::new("wrong", "Too much").child(
                        field("wrong-field", ControlSize::Sm)
                            .max(1.0)
                            .value(1.4)
                            .issues([Issue::critical("One at the most.")]),
                    ),
                )
                .child(PropertyRow::new("code", "Code").child(field("code-field", ControlSize::Sm).mono())),
        )
    })
}

fn sliders(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, 240.0, |value, _, cx| {
        let slider = |id: &'static str, label: &'static str| {
            SliderField::new(id, label)
                .value(*value)
                .max(1000.0)
                .step(10.0)
                .unit("ms")
                .on_change(put(cx, |held, value| *held = value))
        };
        page().child(
            col()
                .w_full()
                .gap(px(24.0))
                .child(slider("delay", "Delay").help("How long a job waits before it is tried again."))
                .child(slider("editable", "Fade").editable())
                .child(slider("inline", "Hold").inline())
                .child(
                    slider("inline-editable", "Release")
                        .inline()
                        .editable()
                        .size(ControlSize::Sm),
                )
                .child(slider("shut", "Shut").disabled(true)),
        )
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Number field", "Numbers", (560.0, 320.0), numbers)
            .act("typed", |s| {
                s.activate();
                s.click("Retries");
                s.keys("cmd-a");
                s.type_text("2.5");
                s.keys("tab");
            })
            .act("stepped", |s| {
                s.click("Timeout");
                s.keys("shift-up up");
            })
            .act("scrubbed", |s| {
                let field = s.find("Timeout");
                let label = field.origin + point(px(12.0), px(-14.0));
                s.drag_and_hold(label, label + point(px(40.0), px(0.0)));
            })
            .act("issue", |s| s.click("Enter 100 or less")),
        Story::new("Number field", "Sizes", (360.0, 220.0), sizes).act("focus", |s| s.click("Intensity")),
        Story::new("Number field", "Marks", (360.0, 280.0), marks)
            .light_only()
            .act("typed", |s| {
                s.activate();
                s.click("Marks of nb-NO");
                s.keys("cmd-a");
                s.type_text("2 400,75");
            }),
        Story::new("Number field", "Phone", (400.0, 400.0), numbers)
            .phone()
            .light_only(),
        Story::new("Slider field", "Sliders", (360.0, 350.0), sliders)
            .act("focus", |s| s.keys("tab right"))
            .act("dragged", |s| {
                let at = s.find("Delay").center();
                s.drag_and_hold(at, at + point(px(90.0), px(0.0)));
            }),
    ]
}
