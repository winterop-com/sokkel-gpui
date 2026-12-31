//! Roles against permissions, and one item picked by what it can do.

use gpui::{Context, Render, Window, div, prelude::*, px};
use sokkel_gpui::{
    Capability, CapabilityPicker, GrantChange, Grants, MatrixGroup, MatrixPermission, MatrixRole, PaintExt,
    PermissionMatrix, PickerItem, icons, tokens,
};

use crate::{Story, page, still};

fn roles() -> Vec<MatrixRole> {
    vec![
        MatrixRole::new("admin", "Admin").locked(true).note("1 member"),
        MatrixRole::new("viewer", "Viewer").locked(true).note("3 members"),
        MatrixRole::new("operator", "Operator").note("1 member"),
    ]
}

fn groups() -> Vec<MatrixGroup> {
    let permission = |id: &'static str, label: &'static str| MatrixPermission::new(id, label).code(id);
    vec![
        MatrixGroup::new(
            "runs",
            "Runs",
            [
                permission("runs:read", "View runs and logs"),
                permission("runs:start", "Start and cancel"),
            ],
        ),
        MatrixGroup::new(
            "secrets",
            "Secrets",
            [
                permission("secrets:list", "See names"),
                permission("secrets:read", "Read values").description("Shown in a step that uses them"),
            ],
        ),
    ]
}

fn saved() -> Grants {
    Grants::new()
        .role("admin", ["runs:read", "runs:start", "secrets:list", "secrets:read"])
        .role("viewer", ["runs:read", "secrets:list"])
        .role("operator", ["runs:read", "secrets:list"])
}

struct Access(Grants);

impl Render for Access {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        page().child(
            PermissionMatrix::new("access", "Access", roles(), groups())
                .value(self.0.clone())
                .saved(saved())
                .on_change(cx.listener(|this, change: &GrantChange, _, cx| {
                    this.0.set(&change.role, &change.permission, change.granted);
                    cx.notify();
                })),
        )
    }
}

fn matrix(name: &'static str, size: (f32, f32)) -> Story {
    Story::new("Permission matrix", name, size, |_, cx| {
        let grants = saved().role("operator", ["runs:read", "runs:start", "secrets:list"]);
        cx.new(|_| Access(grants)).into()
    })
}

fn blocks() -> Vec<PickerItem> {
    let block = |code: &'static str, group: &'static str, able: &[&'static str]| {
        PickerItem::new(code).group(group).capabilities(able.iter().copied())
    };
    vec![
        block("http.fetch", "Sources", &["reads", "network", "secrets"])
            .name("Fetch over HTTP")
            .description("Reads a JSON or CSV answer from a URL.")
            .icon(icons::GLOBE),
        block("sql.query", "Sources", &["reads", "network", "secrets", "streams"])
            .name("SQL query")
            .description("Runs a query against a database and returns its rows.")
            .icon(icons::DATABASE),
        block("file.read", "Sources", &["reads", "streams"])
            .description("Reads a file from the project storage.")
            .icon(icons::FILE_TEXT),
        block("rows.filter", "Transform", &["streams"])
            .name("Filter rows")
            .description("Keeps the rows a condition holds for.")
            .icon(icons::FUNNEL),
        block("rows.join", "Transform", &[])
            .name("Join rows")
            .description("Joins two inputs on matching keys.")
            .icon(icons::TABLE_2),
        block("schema.validate", "Check", &["streams"])
            .name("Validate against a schema")
            .description("Rejects rows that do not fit a JSON Schema, with why.")
            .icon(icons::SHIELD_CHECK),
        block("s3.upload", "Destinations", &["writes", "network", "secrets"])
            .name("Upload to storage")
            .description("Writes the input to an S3-compatible bucket.")
            .icon(icons::UPLOAD),
        block("email.send", "Destinations", &["network", "secrets"])
            .name("Send email")
            .description("Sends a message to a list of people.")
            .icon(icons::MAIL),
        block("webhook.post", "Destinations", &["writes", "network"])
            .name("Post a webhook")
            .description("Posts the run summary to a URL.")
            .icon(icons::WEBHOOK),
    ]
}

/// The picker in a frame, as a dialog or a side panel gives it.
fn picker(name: &'static str, size: (f32, f32), build: crate::Build) -> Story {
    Story::new("Capability picker", name, size, build)
}

fn framed(cx: &mut gpui::App, query: &'static str, chosen: &'static [&'static str]) -> gpui::AnyView {
    still(cx, move |window, cx| {
        let t = tokens(window, cx);
        let able = ["reads", "writes", "network", "secrets", "streams"].map(|id| Capability::new(id, id));
        div()
            .w_full()
            .max_w(px(576.0))
            .h(px(512.0))
            .border_1()
            .corner(&t, "surface")
            .border_color(t.color("border-strong"))
            .child(
                CapabilityPicker::new("blocks", blocks(), able)
                    .default_query(query)
                    .default_capabilities(chosen.iter().copied())
                    .on_select(|_, _, _| {}),
            )
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        matrix("Three roles", (900.0, 380.0))
            .act("changed", |stage| stage.click("Read values for Operator"))
            .act("focus", |stage| stage.keys("tab tab tab tab")),
        matrix("One role at a time", (400.0, 460.0)).phone().light_only(),
        picker("Catalog", (640.0, 570.0), |_, cx| framed(cx, "", &[]))
            .act("down", |stage| stage.keys("tab down down down down down down down"))
            .act("chip focus", |stage| stage.keys("tab tab")),
        picker("Filtered", (640.0, 570.0), |_, cx| {
            framed(cx, "", &["network", "secrets"])
        }),
        picker("Nothing left", (640.0, 570.0), |_, cx| framed(cx, "ferry", &["writes"])).light_only(),
        picker("On a phone", (390.0, 570.0), |_, cx| framed(cx, "", &[]))
            .phone()
            .light_only(),
    ]
}
