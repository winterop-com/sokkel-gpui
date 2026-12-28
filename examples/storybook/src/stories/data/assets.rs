use std::sync::Arc;

use gpui::{Image, ImageFormat, SharedString, div, prelude::*, px};
use serde_json::{Value, json};
use sokkel_gpui::{
    ApiLink, Asset, AssetGrid, AssetTile, AssetView, CodeReadout, FileKind, JsonTree, PaintExt, QrCode, QrLevel,
    Reference, ReferenceField, SearchSource, TextExt, TextRole, col, row, tokens,
};

use super::wide;
use crate::{Story, shelf, still};

const DUSK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="128" height="128"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2b2f5c"/><stop offset="0.55" stop-color="#b8607a"/><stop offset="0.7" stop-color="#f2a65a"/><stop offset="0.7" stop-color="#3d4f74"/><stop offset="1" stop-color="#1d2b44"/></linearGradient></defs><rect width="64" height="64" fill="url(#s)"/><circle cx="40" cy="43" r="6" fill="#ffd28a"/><rect y="44.8" width="64" height="20" fill="#2f3f60"/></svg>"##;
const PLANKS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="128" height="128"><rect width="64" height="64" fill="#9a6a3f"/><g fill="#7e5330"><rect y="0" width="64" height="3"/><rect y="16" width="64" height="3"/><rect y="32" width="64" height="3"/><rect y="48" width="64" height="3"/></g></svg>"##;

fn picture(svg: &str) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.as_bytes().to_vec()))
}

/// The harbor scene's assets, three of them with a picture.
fn assets() -> Vec<Asset> {
    vec![
        Asset::new("pier-scene", "Pier scene", FileKind::Scene),
        Asset::new("planks", "Planks", FileKind::Material),
        Asset::new("water", "Water", FileKind::Material),
        Asset::new("foghorn", "foghorn", FileKind::Audio),
        Asset::new("beam", "beam.lua", FileKind::Script),
        Asset::new("buoy-bob", "buoy_bob_in_the_evening.lua", FileKind::Script),
        Asset::new("skiff", "Skiff", FileKind::Prefab),
        Asset::new("trawler", "Trawler", FileKind::Prefab),
        Asset::new("dusk", "Dusk", FileKind::Sky).picture(picture(DUSK)),
        Asset::new("wood", "wood_albedo", FileKind::Image).picture(picture(PLANKS)),
        Asset::new("ripple", "ripple", FileKind::Image),
        Asset::new("folder", "Textures", FileKind::Folder),
        Asset::new("rows", "tides.csv", FileKind::of("tides.csv")),
        Asset::new("manifest", "manifest.json", FileKind::of("manifest.json")),
        Asset::new("notes", "notes.md", FileKind::of("notes.md")),
        Asset::new("plan", "plan.pdf", FileKind::of("plan.pdf")),
        Asset::new("export", "export.zip", FileKind::of("export.zip")),
        Asset::new("other", "blob", FileKind::of("blob")),
    ]
}

fn run() -> Value {
    json!({
        "job": "nightly-export",
        "state": "succeeded",
        "attempt": 2,
        "dry_run": false,
        "error": null,
        "outputs": {
            "rows": 1204310,
            "ratio": 0.982,
            "files": ["harbor/2026-12-03.parquet", "juniper/2026-12-03.parquet"],
            "checks": { "missing": 0, "late": [] }
        },
        "note": "The archive answered twice before it took the last file, so the run stood still for four minutes and then went on by itself",
        "regions": [{ "id": "north", "jobs": 4 }, { "id": "south", "jobs": 7 }]
    })
}

fn grid(id: &'static str) -> AssetGrid {
    AssetGrid::new(id, "Harbor", assets()).draggable()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("AssetGrid", "Tiles", (560.0, 470.0), |_, cx| {
            still(cx, |_, _| {
                col().w_full().h(px(420.0)).child(
                    grid("tiles")
                        .default_view(AssetView::Grid)
                        .default_selected(["beam"])
                        .on_open(|_, _, _| {}),
                )
            })
        })
        .act("hover", |s| s.hover("Water"))
        .act("focus", |s| s.keys("tab tab tab"))
        .act("arrows", |s| s.keys("tab tab tab right down"))
        .act("run", |s| s.keys("tab tab tab shift-right shift-right"))
        .act("one_more", |s| {
            s.click("Water");
            s.click_with("Skiff", gpui::Modifiers::command());
        })
        .act("dragging", |s| {
            let (from, to) = (s.find("Water").center(), s.find("Trawler").center());
            s.drag_and_hold(from, to);
        })
        .act("as_list", |s| s.click("List"))
        .act("scrolled", |s| {
            s.scroll(
                gpui::point(px(200.0), px(250.0)),
                gpui::point(px(0.0), px(-400.0)),
                Default::default(),
            );
        }),
        Story::new("AssetGrid", "Carried", (560.0, 330.0), |_, cx| {
            still(cx, |_, _| {
                let nothing = || SearchSource::held(Vec::<Reference>::new());
                let fields = col()
                    .w(px(200.0))
                    .flex_none()
                    .gap(px(16.0))
                    .child(ReferenceField::new("script", "Script", nothing()).accept(["script"]))
                    .child(ReferenceField::new("texture", "Texture", nothing()).accept(["image"]))
                    .child(ReferenceField::new("any", "Target", nothing()));
                row()
                    .w_full()
                    .items_start()
                    .gap(px(24.0))
                    .child(fields)
                    .child(div().flex_1().h(px(282.0)).child(grid("tiles").default_view(AssetView::Grid)))
            })
        })
        .light_only()
        .act("grip", |s| s.keys("tab tab tab tab tab tab right right right right tab"))
        .act("over_a_field", |s| {
            s.keys("tab tab tab tab tab tab right right right right tab space left");
        })
        .act("over_the_next", |s| {
            s.keys("tab tab tab tab tab tab right right right right tab space left up");
        }),
        Story::new("AssetGrid", "List and empty", (560.0, 520.0), |_, cx| {
            still(cx, |_, _| {
                let few: Vec<_> = assets().into_iter().skip(6).take(6).collect();
                col()
                    .w_full()
                    .gap(px(24.0))
                    .child(
                        col().h(px(330.0)).child(
                            AssetGrid::new("list", "Harbor", few)
                                .default_view(AssetView::List)
                                .default_selected(["dusk"])
                                .on_open(|_, _, _| {}),
                        ),
                    )
                    .child(AssetGrid::new("none", "Nothing", Vec::new()))
            })
        }),
        Story::new("AssetGrid", "A tile alone", (560.0, 170.0), |_, cx| {
            still(cx, |_, _| {
                let one = |nth: usize, on: bool| {
                    div()
                        .w(px(88.0))
                        .child(AssetTile::new(assets()[nth].clone()).selected(on))
                };
                row().items_start().gap(px(24.0)).children([one(1, false), one(8, false), one(9, true)])
            })
        }),
        Story::new("JsonTree", "A run", (560.0, 560.0), |_, cx| {
            still(cx, |_, _| JsonTree::new("run", run()))
        })
        .act("hover", |s| s.hover("outputs: { 4 keys }"))
        .act("focus", |s| s.keys("tab tab"))
        .act("folded", |s| s.keys("tab tab enter"))
        .act("opened", |s| s.click("files: [ 2 items ]")),
        Story::new("JsonTree", "Long", (560.0, 420.0), |_, cx| {
            still(cx, |window, cx| {
                let rows: Vec<Value> = (0..1200).map(|nth| json!(nth * 7)).collect();
                col().w_full().gap(px(24.0))
                    .child(shelf("five at a time", window, cx).child(
                        JsonTree::new("long", json!({ "rows": rows.clone() })).limit(5),
                    ))
                    .child(shelf("folded", window, cx).child(JsonTree::new("folded", json!(rows)).open(0)))
            })
        })
        .act("more", |s| s.click("Show 5 more"))
        .act("more_hover", |s| s.hover("Show 5 more")),
        Story::new("CodeReadout", "Codes", (640.0, 640.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                col().w_full().gap(px(24.0))
                    .child(shelf("grouped", window, cx).child(
                        CodeReadout::new("pair", "Pairing code", "481226")
                            .group(3)
                            .note("Works for the next ten minutes"),
                    ))
                    .child(shelf("as written, no copy", window, cx).child(
                        CodeReadout::new("order", "Order reference", "IMPORT4812").no_copy(),
                    ))
                    .child(shelf("expired", window, cx).child(
                        CodeReadout::new("old", "Pairing code", "902114").group(3).expired(true),
                    ))
                    .child(shelf("tiles", window, cx).child(
                        row().items_start().gap(px(16.0)).children([
                            CodeReadout::new("desk", "Desk code", "H4RB7Q")
                                .tile()
                                .large()
                                .group(3)
                                .note("Type it on the other screen"),
                            CodeReadout::new("gone", "Desk code", "902114").tile().group(3).expired(true),
                        ]),
                    ))
                    .child(shelf("wrapped", window, cx).child(
                        div()
                            .w(px(200.0))
                            .p(px(8.0))
                            .corner(&t, "surface")
                            .bg(t.color("muted"))
                            .text_role(&t, TextRole::Body)
                            .child(CodeReadout::new("recovery", "Recovery code", "H4RB7Q2XLARK").group(4)),
                    ))
            })
        }),
        Story::new("QrCode", "Codes to scan", (720.0, 980.0), |_, cx| {
            still(cx, |window, cx| {
                let key = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";
                let setup = format!(
                    "otpauth://totp/Tidevann:ada@example.org?secret={key}&issuer=Tidevann&algorithm=SHA1&digits=6&period=30"
                );
                let app = "Code for your authenticator app";
                col().w_full().gap(px(24.0))
                    .child(shelf("a link", window, cx).child(
                        QrCode::new("pair", "Code that pairs this screen", "https://tidevann.example.org/pair/481226")
                            .note("Scan it with your phone to pair this screen."),
                    ))
                    .child(shelf("the setup of an authenticator app", window, cx).child(
                        col().w(px(460.0)).gap(px(16.0))
                            .child(QrCode::new("setup", app, setup.clone()).size(240.0).note("Scan it with your authenticator app."))
                            .child(CodeReadout::new("key", "Setup key", key).group(4).note("Type this key if you cannot scan the code.")),
                    ))
                    .child(shelf("too long, and in a narrow container", window, cx).child(
                        row().items_start().gap(px(24.0))
                            .child(QrCode::new("long", "Code of the run", "nightly-export ".repeat(80)).note("Scan it to open the run."))
                            .child(div().w(px(150.0)).child(QrCode::new("narrow", app, setup).level(QrLevel::Low))),
                    ))
            })
        }),
        Story::new("ApiLink", "Requests", (640.0, 380.0), |_, cx| {
            still(cx, |window, cx| {
                let long = "/api/jobs/nightly-export/runs?state=failed&from=2026-11-01&to=2026-12-03&order=started_at&limit=200";
                let narrow = |id: &'static str| div().w(px(280.0)).child(ApiLink::new(id, long));
                col().w_full().gap(px(24.0))
                    .child(wide("methods", row().flex_wrap().gap(px(8.0)).children([
                        ApiLink::new("get", "/api/jobs"),
                        ApiLink::new("post", "/api/jobs/nightly-export/runs").method("post"),
                        ApiLink::new("patch", "/api/jobs/sync-inventory").method("PATCH"),
                        ApiLink::new("delete", "/api/jobs/rebuild-index").method("DELETE"),
                    ]), window, cx))
                    .child(shelf("a link", window, cx).child(
                        ApiLink::new("href", "/api/jobs/nightly-export").href("https://tidevann.example/docs/jobs"),
                    ))
                    .child(shelf("the whole chip", window, cx).child(
                        ApiLink::new("open", "/api/jobs/juniper").open(),
                    ))
                    .child(shelf("cut short", window, cx).child(narrow("long")))
                    .child(shelf("its own copy", window, cx).child(
                        ApiLink::new("curl", "/api/runs").copy_value(SharedString::from("curl https://tidevann.example/api/runs")),
                    ))
            })
        })
        .act("hover_link", |s| s.hover("/api/jobs/nightly-export, opens in a new tab"))
        .act("hover_open", |s| s.hover("GET /api/jobs/juniper, opens in a new tab"))
        .act("focus_open", |s| s.keys("tab tab tab tab tab tab tab"))
        .act("copied", |s| s.click("Copy the request")),
    ]
}
