use gpui::{AnyView, App, Context, Render, Window, prelude::*, px};
use sokkel_gpui::{Day, RepeatField, RepeatFrequency, RepeatRule, col};

use crate::{Story, page};

fn day(text: &str) -> Day {
    Day::parse(text).expect("a day")
}

struct Repeats {
    rule: Option<RepeatRule>,
    disabled: bool,
}

impl Render for Repeats {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        page().child(
            col().w_full().max_w(px(480.0)).child(
                RepeatField::new("repeat", day("2026-12-03"))
                    .today(day("2026-12-01"))
                    .value(self.rule.clone())
                    .disabled(self.disabled)
                    .on_change(cx.listener(|this, rule: &Option<RepeatRule>, _, cx| {
                        this.rule = rule.clone();
                        cx.notify();
                    })),
            ),
        )
    }
}

fn repeats(rule: Option<RepeatRule>, disabled: bool, cx: &mut App) -> AnyView {
    cx.new(|_| Repeats { rule, disabled }).into()
}

fn custom() -> RepeatRule {
    RepeatRule::new(RepeatFrequency::Weekly)
        .interval(2)
        .weekdays([1, 4])
        .count(10)
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Repeat field", "Never", (528.0, 420.0), |_, cx| {
            repeats(None, false, cx)
        })
        .light_only()
        .act("choices", |s| s.click("Repeats"))
        .act("chosen", |s| {
            s.click("Repeats");
            s.click("Every month on the 3rd");
        }),
        Story::new("Repeat field", "Custom", (528.0, 440.0), |_, cx| {
            repeats(Some(custom()), false, cx)
        })
        .act("weekday off", |s| {
            s.click("Monday");
            s.click("Thursday");
        })
        .act("weekday by key", |s| {
            for _ in 0..5 {
                s.keys("tab");
            }
            s.keys("space");
        })
        .act("on a day", |s| {
            s.click("Ends");
            s.click("On a day");
        }),
        Story::new("Repeat field", "Disabled", (528.0, 440.0), |_, cx| {
            repeats(Some(custom()), true, cx)
        })
        .light_only(),
        Story::new("Repeat field", "Phone", (320.0, 640.0), |_, cx| {
            repeats(Some(custom()), false, cx)
        })
        .phone()
        .light_only(),
    ]
}
