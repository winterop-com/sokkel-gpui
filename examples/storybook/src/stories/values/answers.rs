use gpui::{AnyView, App, SharedString, Window, point, prelude::*, px};
use sokkel_gpui::{
    ChoiceList, ChoiceOption, ComputedField, Fielded, Issue, IssuePlacement, Money, Rating, YesNoField, col, row,
};

use super::{hold, put};
use crate::{Story, page, shelf, still};

fn answers(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, (Some(true), None), |held, _, cx| {
        let left = col()
            .flex_1()
            .min_w_0()
            .gap(px(20.0))
            .child(
                YesNoField::new("frost", "Did the pump freeze?")
                    .description("Any time since the last visit.")
                    .value(held.0)
                    .on_change(put(cx, |held: &mut (Option<bool>, Option<bool>), answer| {
                        held.0 = answer
                    })),
            )
            .child(
                YesNoField::new("leak", "Is it leaking?")
                    .required(true)
                    .value(held.1)
                    .on_change(put(cx, |held: &mut (Option<bool>, Option<bool>), answer| {
                        held.1 = answer
                    })),
            )
            .child(
                YesNoField::new("consent", "The owner has agreed")
                    .yes_only()
                    .error(Some("Ask the owner first")),
            )
            .child(
                YesNoField::new("below", "Was the valve open?")
                    .issues([Issue::warning("Last visit says closed")])
                    .issue_placement(IssuePlacement::Below)
                    .value(true)
                    .on_change(|_, _, _| {}),
            )
            .child(
                YesNoField::new("shut", "Was it repaired?")
                    .value(false)
                    .on_change(|_, _, _| {})
                    .reason(SharedString::from("The visit is closed")),
            );
        let right = col()
            .flex_1()
            .min_w_0()
            .gap(px(20.0))
            .child(
                ComputedField::new("flow", "Flow", "From the depth and the width of the channel")
                    .value(SharedString::from("4.82"))
                    .unit("m\u{b3}/s")
                    .formula("depth * width * speed")
                    .numeric(),
            )
            .child(ComputedField::new(
                "risk",
                "Risk of flooding",
                "From the flow and the tide table",
            ));
        page().child(row().w_full().items_start().gap(px(32.0)).child(left).child(right))
    })
}

fn choices(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, SharedString::from("week"), |plan, _, cx| {
        let plans = || {
            [
                ChoiceOption::new("day", "Every day")
                    .description("Counted at closing time")
                    .aside(Money::new(4900, "NOK")),
                ChoiceOption::new("week", "Every week")
                    .description("Counted on Sunday night")
                    .aside(Money::new(1900, "NOK").was(2900)),
                ChoiceOption::new("never", "By hand")
                    .description("Counted when somebody asks")
                    .aside(Money::new(0, "NOK")),
            ]
        };
        let plain = ["Harbor", "Warehouse", "Office"].map(|name| ChoiceOption::new(name, name));
        page().child(
            row()
                .w_full()
                .items_start()
                .gap(px(32.0))
                .child(
                    div_wide().child(
                        ChoiceList::new("plan", "Stock count", plans())
                            .value(plan.clone())
                            .on_change(put(cx, |held, plan| *held = plan)),
                    ),
                )
                .child(
                    div_wide().child(
                        ChoiceList::new("place", "Place", plain)
                            .value(SharedString::from("Office"))
                            .read_only(true),
                    ),
                ),
        )
    })
}

fn div_wide() -> gpui::Div {
    gpui::div().flex_1().min_w_0()
}

fn ratings(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, 3, |given, window, cx| {
        page()
            .child(
                shelf("Given", window, cx)
                    .child(Rating::new("half", "Average").value(3.6))
                    .child(Rating::new("small", "Average").value(4.0).small()),
            )
            .child(
                shelf("To give", window, cx)
                    .child(
                        Rating::new("give", "Service")
                            .value(*given as f64)
                            .on_change(put(cx, |held, stars| *held = stars)),
                    )
                    .child(
                        Rating::new("shut", "Service, shut")
                            .value(2.0)
                            .disabled(true)
                            .on_change(|_, _, _| {}),
                    ),
            )
    })
}

fn phone(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        col()
            .w_full()
            .gap(px(20.0))
            .child(
                YesNoField::new("frost", "Did the pump freeze?")
                    .value(true)
                    .on_change(|_, _, _| {}),
            )
            .child(Rating::new("give", "Service").value(3.0).on_change(|_, _, _| {}))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Yes no field", "Answers", (680.0, 470.0), answers)
            .act("answered", |s| {
                s.click("Clear");
                s.keys("tab tab enter");
            })
            .act("computed", |s| {
                let from = s.find("Flow").origin + point(px(12.0), px(16.0));
                s.drag(from, from + point(px(26.0), px(0.0)));
            }),
        Story::new("Choice list", "Choices", (640.0, 250.0), choices)
            .act("hover", |s| s.hover("Every day"))
            .act("moved", |s| s.keys("tab down")),
        Story::new("Rating", "Stars", (440.0, 130.0), ratings)
            .act("hover", |s| s.hover("4 of 5 stars"))
            .act("moved", |s| s.keys("tab right")),
        Story::new("Yes no field", "Phone", (360.0, 240.0), phone)
            .phone()
            .light_only(),
    ]
}
