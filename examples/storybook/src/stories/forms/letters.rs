use gpui::{AnyView, App, prelude::*, px};
use sokkel_gpui::{Letter, LineItem, LineItems, MoneyFormat, col, popup_surface, tokens};

use crate::{Story, still};

fn thread(cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        col()
            .w_full()
            .child(
                Letter::new("ask", "Grace Lind", "Nov 12")
                    .address("grace@tidevann.example")
                    .to(["me"])
                    .attached(true)
                    .snippet("The invoice for October is attached. Two lines look wrong to me, could you check them against harbor?"),
            )
            .child(
                Letter::new("reply", "Linus", "Nov 13")
                    .address("linus@tidevann.example")
                    .to(["grace", "me"])
                    .snippet("I can look at it on Monday."),
            )
            .child(
                Letter::new("last", "Ada Berg", "10:42")
                    .address("ada@tidevann.example")
                    .to(["me", "linus", "margaret"])
                    .attached(true)
                    .fixed()
                    .child("The storage line counts sync-inventory twice, once in harbor and once in juniper.")
                    .child("I have asked for a corrected one. Nothing to pay until it is here."),
            )
    })
}

fn items() -> Vec<LineItem> {
    vec![
        LineItem::new("Storage, 1.2 TB", 14_900).detail("harbor, November"),
        LineItem::new(
            "nightly-export, 30 runs of about four minutes each, on two workers",
            2_450,
        ),
        LineItem::new("Support", 120_000),
        LineItem::new("Credit for the outage on Nov 3", -1_250),
    ]
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Letter", "Thread", (760.0, 360.0), |_, cx| thread(cx))
            .act("opened", |s| s.click("Linus"))
            .act("focus", |s| s.keys("tab")),
        Story::new("Letter", "Narrow", (390.0, 420.0), |_, cx| thread(cx))
            .phone()
            .light_only()
            .act("opened", |s| s.click("Grace Lind")),
        Story::new("Line items", "Bill", (420.0, 480.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                let bill = |code: &str| LineItems::new(code.to_owned(), MoneyFormat::new(code), items());
                col()
                    .w_full()
                    .gap(px(24.0))
                    .child(bill("USD").note("Includes 25% VAT, $272.20."))
                    .child(
                        popup_surface(&t).p(px(16.0)).child(
                            LineItems::new(
                                "short",
                                MoneyFormat::new("NOK").locale("nb-NO"),
                                items().into_iter().take(2),
                            )
                            .total_label("To pay")
                            .total(20_000),
                        ),
                    )
            })
        }),
    ]
}
