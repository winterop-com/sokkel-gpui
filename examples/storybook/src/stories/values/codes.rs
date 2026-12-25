use gpui::{AnyView, App, SharedString, Window, point, prelude::*, px};
use sokkel_gpui::{
    ControlSize, Fielded, Issue, OneTimeCodeField, PropertyGroup, PropertyRow, SecretField, VectorAxes, VectorField,
    col, row,
};

use super::{hold, put};
use crate::{Story, page, still};

fn secrets(_: &mut Window, cx: &mut App) -> AnyView {
    let held: [Option<SharedString>; 4] = [Some("nve_9f2c41".into()), None, None, None];
    hold(cx, held, |held, _, cx| {
        let left = col()
            .flex_1()
            .min_w_0()
            .gap(px(16.0))
            .child(
                SecretField::new("token", "API token")
                    .help("Made under Settings, Tokens.")
                    .value(held[0].clone())
                    .on_change(put(cx, |held: &mut [Option<SharedString>; 4], value| held[0] = value)),
            )
            .child(
                SecretField::new("webhook", "Webhook secret")
                    .sealed(true)
                    .set_at(sokkel_gpui::now(cx) - 2 * 3_600_000)
                    .value(held[1].clone())
                    .on_change(put(cx, |held: &mut [Option<SharedString>; 4], value| held[1] = value)),
            )
            .child(
                SecretField::new("signing", "Signing key")
                    .sealed(true)
                    .replacing()
                    .placeholder("Paste the new key")
                    .value(held[2].clone())
                    .on_change(put(cx, |held: &mut [Option<SharedString>; 4], value| held[2] = value)),
            );
        let right = col()
            .flex_1()
            .min_w_0()
            .gap(px(16.0))
            .child(
                SecretField::new("password", "Password")
                    .plain()
                    .required(true)
                    .error(Some("Use at least 12 characters"))
                    .value(held[3].clone())
                    .on_change(put(cx, |held: &mut [Option<SharedString>; 4], value| held[3] = value)),
            )
            .child(
                SecretField::new("shut", "Database password")
                    .sealed(true)
                    .help("Not shown again once it is saved.")
                    .disabled(true),
            )
            .child(
                SecretField::new("refused", "Mail password")
                    .sealed(true)
                    .issues([Issue::warning("The mail server refused it at 02:00")]),
            );
        page().child(row().w_full().items_start().gap(px(24.0)).child(left).child(right))
    })
}

fn codes(_: &mut Window, cx: &mut App) -> AnyView {
    let held: [SharedString; 2] = ["".into(), "4816".into()];
    hold(cx, held, |held, _, cx| {
        page().child(
            col()
                .w_full()
                .gap(px(20.0))
                .child(
                    OneTimeCodeField::new("plain", "Sign-in code")
                        .hint("sent to ada@example.org")
                        .help("The code works for 10 minutes.")
                        .value(held[0].clone())
                        .on_change(put(cx, |held: &mut [SharedString; 2], value| held[0] = value)),
                )
                .child(
                    OneTimeCodeField::new("groups", "Code from the app")
                        .groups([3, 3])
                        .value(held[1].clone())
                        .on_change(put(cx, |held: &mut [SharedString; 2], value| held[1] = value)),
                )
                .child(
                    OneTimeCodeField::new("refused", "Refused code")
                        .groups([3, 3])
                        .value("481632")
                        .error(Some("That code has expired. Ask for a new one.")),
                )
                .child(
                    OneTimeCodeField::new("recovery", "Recovery code")
                        .length(8)
                        .groups([4, 4])
                        .alphanumeric()
                        .value("h7k2m"),
                )
                .child(
                    OneTimeCodeField::new("shut", "New code")
                        .value("48")
                        .reason(SharedString::from("A new code is on its way to ada@example.org.")),
                ),
        )
    })
}

fn vectors(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, vec![12.4, 0.0, -3.75], |held, _, cx| {
        let position = |id: &'static str| VectorField::new(id, "Position").value(held.clone()).precision(2);
        page().child(
            col()
                .w_full()
                .gap(px(16.0))
                .child(position("position").on_change(put(cx, |held, value| *held = value)))
                .child(
                    VectorField::new("offset", "Offset")
                        .value([0.5, 1.0])
                        .axes(VectorAxes::Xy)
                        .size(ControlSize::Sm),
                )
                .child(
                    VectorField::new("turn", "Rotation")
                        .value([0.0, 0.0, 0.0, 1.0])
                        .axes(VectorAxes::Xyzw)
                        .size(ControlSize::Xs),
                )
                .child(VectorField::new("up", "Up").value([0.0, 1.0]).disabled(true))
                .child(
                    PropertyGroup::new()
                        .child(
                            PropertyRow::new("row-position", "Position")
                                .child(position("lamp-position").size(ControlSize::Sm)),
                        )
                        .child(
                            PropertyRow::new("row-scale", "Scale").child(
                                VectorField::new("lamp-scale", "Scale")
                                    .value([1.0, 1.0, 1.0])
                                    .size(ControlSize::Sm)
                                    .read_only(true),
                            ),
                        ),
                ),
        )
    })
}

fn stacked(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        col()
            .w_full()
            .gap(px(20.0))
            .child(
                VectorField::new("offset", "Offset")
                    .value([0.5, 1.0])
                    .axes(VectorAxes::Xy),
            )
            .child(VectorField::new("position", "Position").value([12.4, 0.0, -3.75]))
            .child(
                VectorField::new("turn", "Rotation")
                    .value([0.0, 0.0, 0.0, 1.0])
                    .axes(VectorAxes::Xyzw),
            )
            .child(
                OneTimeCodeField::new("code", "Sign-in code")
                    .groups([3, 3])
                    .value("4816"),
            )
            .child(SecretField::new("secret", "Webhook secret").sealed(true))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Secret field", "Secrets", (640.0, 280.0), secrets)
            .act("shown", |s| s.click("Show"))
            .act("replacing", |s| {
                s.click("Replace webhook secret");
                s.type_text("whsec_51");
            })
            .act("sealed again", |s| {
                s.click("Replace webhook secret");
                s.type_text("whsec_51");
                s.keys("escape");
            }),
        Story::new("One-time code field", "Codes", (440.0, 470.0), codes)
            .act("typed", |s| {
                s.click("Sign-in code");
                s.type_text("48x1");
            })
            .act("pasted", |s| {
                s.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string("48 16-32".into())));
                s.click("Sign-in code");
                s.keys("cmd-v");
            })
            .act("over", |s| {
                s.click("Code from the app");
                s.keys("left left left");
            })
            .act("taken back", |s| {
                s.click("Code from the app");
                s.keys("backspace backspace");
            }),
        Story::new("Vector field", "Vectors", (440.0, 290.0), vectors)
            .act("typed", |s| {
                s.activate();
                s.click("Position X");
                s.keys("cmd-a");
                s.type_text("7.5");
                s.keys("tab up");
            })
            .act("scrubbed", |s| {
                let at = s.find("Position Z tag").center();
                s.drag_and_hold(at, at + point(px(20.0), px(0.0)));
            }),
        Story::new("Vector field", "Phone", (400.0, 560.0), stacked)
            .phone()
            .light_only(),
    ]
}
