use gpui::{AnyView, App, SharedString, Window, prelude::*, px};
use sokkel_gpui::{Checkbox, CheckboxField, CheckboxList, QuietWhen, Switch, SwitchField, col, row, tokens};

use super::{hold, put};
use crate::{Story, page, shelf, still};

fn checkboxes(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, (true, false), |held, window, cx| {
        let boxed = |id: &'static str, label: &'static str| Checkbox::new(id, label);
        let left = col()
            .flex_1()
            .min_w_0()
            .gap(px(12.0))
            .child(
                shelf("Alone", window, cx)
                    .child(boxed("off", "Off"))
                    .child(boxed("on", "On").checked(true))
                    .child(boxed("mixed", "Mixed").indeterminate(true))
                    .child(boxed("wrong", "Wrong").invalid(true))
                    .child(boxed("shut", "Shut").disabled(true))
                    .child(boxed("held", "Held").checked(true).disabled(true)),
            )
            .child(
                CheckboxField::new("mail", "Mail the report")
                    .description("Sent to harbor@tidevann.example each Monday.")
                    .checked(held.0)
                    .on_change(put(cx, |held: &mut (bool, bool), on| held.0 = on)),
            )
            .child(CheckboxField::new("some", "Every warehouse").indeterminate(true))
            .child(CheckboxField::new("reason", "Keep the raw files").reason(SharedString::from("The disk is full")))
            .child(
                CheckboxField::new("sure", "I understand that the archive cannot be restored")
                    .critical()
                    .checked(held.1)
                    .on_change(put(cx, |held: &mut (bool, bool), on| held.1 = on)),
            );
        let t = tokens(window, cx);
        let right = col()
            .flex_1()
            .min_w_0()
            .gap(px(20.0))
            .child(CheckboxList::new(
                "release",
                "Before the release",
                [
                    CheckboxField::new("step-1", "Run the migrations")
                        .quiet(QuietWhen::Checked)
                        .checked(true),
                    CheckboxField::new("step-2", "Rebuild the search index").quiet(QuietWhen::Checked),
                    CheckboxField::new("step-3", "Tell the harbor office").quiet(QuietWhen::Checked),
                ],
            ))
            .child(CheckboxList::new(
                "calendars",
                "Calendars",
                [
                    CheckboxField::new("cal-1", "Deliveries")
                        .dot(t.color("kind-blue"))
                        .quiet(QuietWhen::Unchecked)
                        .checked(true),
                    CheckboxField::new("cal-2", "Maintenance")
                        .dot(t.color("kind-pink"))
                        .quiet(QuietWhen::Unchecked),
                ],
            ));
        page().child(row().w_full().items_start().gap(px(32.0)).child(left).child(right))
    })
}

/// Short names side by side, as many as fit.
fn columns(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        let services = [
            "web",
            "api",
            "worker",
            "scheduler",
            "mail",
            "queue",
            "storage",
            "search",
        ];
        let boxes = services.map(|name| CheckboxField::new(name, name).checked(name == "storage"));
        CheckboxList::new("services", "Services it touches", boxes).columns(4, px(120.0))
    })
}

fn switches(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, true, |on, window, cx| {
        page()
            .child(
                shelf("Alone", window, cx)
                    .child(Switch::new("off", "Off"))
                    .child(Switch::new("on", "On").checked(true))
                    .child(Switch::new("small-off", "Small, off").small())
                    .child(Switch::new("small-on", "Small, on").small().checked(true))
                    .child(Switch::new("wrong", "Wrong").invalid(true))
                    .child(Switch::new("shut", "Shut").disabled(true))
                    .child(Switch::new("held", "Held").checked(true).disabled(true)),
            )
            .child(
                col()
                    .w(px(360.0))
                    .child(
                        SwitchField::new("sync", "Sync the inventory")
                            .explain("Every ten minutes, also at night")
                            .note("default")
                            .checked(*on)
                            .on_change(put(cx, |held, on| *held = on)),
                    )
                    .child(SwitchField::new("alarm", "Alarm at low water").on_change(|_, _, _| {}))
                    .child(
                        SwitchField::new("remote", "Remote access")
                            .checked(true)
                            .reason(SharedString::from("Set by the administrator")),
                    ),
            )
    })
}

fn phone(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        col()
            .w_full()
            .gap(px(8.0))
            .child(CheckboxField::new("mail", "Mail the report").checked(true))
            .child(SwitchField::new("sync", "Sync the inventory").checked(true))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Checkbox field", "Checkboxes", (720.0, 300.0), checkboxes)
            .act("hover", |s| s.hover("Mail the report"))
            .act("focus", |s| s.keys("tab tab"))
            .act("reason", |s| s.keys("tab tab tab tab tab tab tab")),
        Story::new("Checkbox field", "Columns", (560.0, 130.0), columns).light_only(),
        Story::new("Switch field", "Switches", (480.0, 220.0), switches)
            .act("focus", |s| s.keys("tab tab"))
            .act("explained", |s| s.keys("tab tab tab tab tab tab"))
            .act("turned", |s| s.click("Sync the inventory")),
        Story::new("Switch field", "Phone", (360.0, 180.0), phone)
            .phone()
            .light_only(),
    ]
}
