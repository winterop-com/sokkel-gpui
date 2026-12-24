use gpui::{AnyView, App, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Fielded, Money, MoneyChoiceField, MoneyDisplay, MoneyField, MoneySign, PhoneNumber, TextExt, TextRole, Typed, col,
    row, tokens,
};

use super::{hold, put};
use crate::{Story, page, shelf, still};

fn money(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |window, cx| {
        let t = tokens(window, cx);
        let kroner = |sum: i64| Money::new(sum, "NOK");
        col()
            .w_full()
            .gap(px(16.0))
            .text_role(&t, TextRole::Sm)
            .child(
                shelf("Displays", window, cx)
                    .gap(px(24.0))
                    .child(kroner(124_950))
                    .child(kroner(124_950).display(MoneyDisplay::NarrowSymbol))
                    .child(kroner(124_950).display(MoneyDisplay::Name))
                    .child(kroner(124_950).display(MoneyDisplay::None)),
            )
            .child(
                shelf("Locales", window, cx)
                    .gap(px(24.0))
                    .child(kroner(124_950).locale("nb-NO"))
                    .child(Money::new(124_950, "EUR").locale("de-DE"))
                    .child(Money::new(1250, "JPY")),
            )
            .child(
                shelf("Signs", window, cx)
                    .gap(px(24.0))
                    .child(kroner(-1500))
                    .child(kroner(400).sign(MoneySign::Always))
                    .child(kroner(5000).trim())
                    .child(Money::new(7200, "USD").was(9000)),
            )
            .child(
                shelf("Phone", window, cx)
                    .gap(px(24.0))
                    .child(PhoneNumber::new("office", "+47 22 33 44 55"))
                    .child(PhoneNumber::new("desk", "+47 22 33 44 66").plain()),
            )
    })
}

struct Sums {
    price: Option<i64>,
    fee: Option<i64>,
    gift: Option<i64>,
    own: Option<i64>,
}

fn fields(_: &mut Window, cx: &mut App) -> AnyView {
    let held = Sums {
        price: Some(124_950),
        fee: Some(60_000),
        gift: Some(10_000),
        own: Some(12_500),
    };
    hold(cx, held, |held, _, cx| {
        let left = col()
            .flex_1()
            .min_w_0()
            .gap(px(16.0))
            .child(
                MoneyField::new("price", "Price", "NOK")
                    .scrub()
                    .stepper()
                    .value(held.price)
                    .on_change(put(cx, |held: &mut Sums, sum| held.price = sum)),
            )
            .child(
                MoneyField::new("fee", "Mooring fee", "NOK")
                    .locale("nb-NO")
                    .max(50_000)
                    .value(held.fee)
                    .on_change(put(cx, |held: &mut Sums, sum| held.fee = sum)),
            )
            .child(
                MoneyField::new("yen", "Crane", "JPY")
                    .value(1250)
                    .reason(SharedString::from("Set by the contract")),
            );
        let right = col()
            .flex_1()
            .min_w_0()
            .gap(px(16.0))
            .child(
                MoneyChoiceField::new("gift", "Gift", "USD", [5000, 10_000, 25_000])
                    .help("Goes to the lifeboat station.")
                    .value(held.gift)
                    .on_change(put(cx, |held: &mut Sums, sum| held.gift = sum)),
            )
            .child(
                MoneyChoiceField::new("own", "Deposit", "USD", [5000, 10_000, 25_000])
                    .help("Paid back when the key is returned.")
                    .min(1000)
                    .value(held.own)
                    .on_change(put(cx, |held: &mut Sums, sum| held.own = sum)),
            );
        page().child(row().w_full().items_start().gap(px(24.0)).child(left).child(right))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Money", "Sums", (680.0, 180.0), money)
            .act("hover", |s| s.hover("Call +47 22 33 44 55"))
            .act("focus", |s| s.keys("tab")),
        Story::new("Money field", "Fields", (660.0, 330.0), fields)
            .act("typed", |s| {
                s.activate();
                s.click("Price");
                s.keys("cmd-a");
                s.type_text("99.505");
                s.keys("tab");
                s.click("Enter at most 2 decimals");
            })
            .act("stepped", |s| {
                s.click("Price");
                s.keys("up");
            })
            .act("bound", |s| s.click("Enter 500,00\u{a0}kr or less"))
            .act("other", |s| {
                s.click("Other");
                s.type_text("5");
            }),
    ]
}
