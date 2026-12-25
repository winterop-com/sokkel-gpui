use gpui::{AnyView, App, point, prelude::*, px};
use sokkel_gpui::{CopyButton, DiffView, col};

use crate::{Story, page, still};

const SHORT: [&str; 2] = [
    r#"code: import-orders
schedule: every day at 02:00
steps:
  fetch:
    uses: http.get
  validate:
    uses: rows.check
    with: { rules: orders, on_invalid: fail }
"#,
    r#"code: import-orders
schedule: every hour
steps:
  fetch:
    uses: http.get
  transform:
    uses: rows.filter
    with: { where: "try_cast(amount as double) is not null" }
  validate:
    uses: rows.check
    with: { rules: orders, on_invalid: warn }
"#,
];

/// Two versions of a pipeline, changed at its top and its end with a long unchanged middle.
const LONG: [&str; 2] = [
    r#"code: nightly-export
project: harbor
schedule: every day at 02:00
owner: ada
timeout: 45m

defaults:
  retries: 2
  backoff: exponential
  service: worker

steps:
  fetch:
    uses: http.get
    with:
      url: https://api.example.org/v1/orders
      page_size: 500
      since: last_success
    timeout: 10m

  transform:
    uses: rows.map
    with:
      rename: { order_id: id, placed_at: placed }
      drop: [internal_note, legacy_ref]
      currency: from_field
    timeout: 10m

  validate:
    uses: rows.check
    with:
      rules: orders
      on_invalid: fail
      sample: 1000
    timeout: 10m

  upload:
    uses: store.put
    with:
      bucket: harbor-exports
      prefix: nightly/orders
      format: parquet
      compression: zstd
    timeout: 10m

  notify:
    uses: mail.send
    with:
      to: [ada@example.org]
      on: [failed]
"#,
    r#"code: nightly-export
project: harbor
schedule: every day at 01:30
owner: ada
timeout: 45m

defaults:
  retries: 3
  backoff: exponential
  service: worker

steps:
  fetch:
    uses: http.get
    with:
      url: https://api.example.org/v1/orders
      page_size: 500
      since: last_success
    timeout: 10m

  transform:
    uses: rows.map
    with:
      rename: { order_id: id, placed_at: placed }
      drop: [internal_note, legacy_ref]
      currency: from_field
    timeout: 10m

  validate:
    uses: rows.check
    with:
      rules: orders
      on_invalid: fail
      sample: 1000
    timeout: 10m

  upload:
    uses: store.put
    with:
      bucket: harbor-exports
      prefix: nightly/orders
      format: parquet
      compression: zstd
    timeout: 10m

  notify:
    uses: mail.send
    with:
      to: [ada@example.org, grace@example.org]
      on: [failed, cancelled]
      subject: nightly-export finished
"#,
];

fn diff(cx: &mut App, texts: [&'static str; 2], dress: fn(DiffView) -> DiffView) -> AnyView {
    still(cx, move |_, _| {
        let [before, after] = texts;
        page().child(col().w_full().child(dress(DiffView::new("diff", before, after))))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Code", "Diff", (640.0, 420.0), |_, cx| {
            diff(cx, SHORT, |diff| diff.title("import-orders.yaml"))
        }),
        Story::new("Code", "Diff folded", (640.0, 560.0), |_, cx| {
            diff(cx, LONG, |diff| {
                diff.title("nightly-export.yaml")
                    .action(CopyButton::new("copy", LONG[1]))
            })
        })
        .act("selected", |s| {
            s.drag(point(px(120.0), px(110.0)), point(px(260.0), px(330.0)))
        }),
        Story::new("Code", "Diff untitled", (640.0, 560.0), |_, cx| {
            diff(cx, LONG, |diff| diff.action(CopyButton::new("copy", LONG[1])))
        }),
        Story::new("Code", "Diff unchanged", (640.0, 160.0), |_, cx| {
            diff(cx, [LONG[0]; 2], |diff| diff.title("nightly-export.yaml"))
        })
        .light_only(),
    ]
}
