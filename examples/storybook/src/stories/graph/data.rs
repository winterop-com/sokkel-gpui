//! The jobs the graphs draw: nightly-export and import-orders of the harbor project.

use sokkel_gpui::icons;
use sokkel_gpui_graph::{BadgeTone, GraphBadge, GraphChip, GraphCount, GraphNodeWords, PipelineStep, RunStep};

/// Fetch from two places, transform, validate, upload, notify.
const NIGHTLY_EXPORT: [(&str, &str, &str, &[&str]); 7] = [
    ("fetch-orders", "Fetch orders", "http", &[]),
    ("fetch-inventory", "Fetch inventory", "http", &[]),
    (
        "transform",
        "Join and reshape",
        "sql",
        &["fetch-orders", "fetch-inventory"],
    ),
    ("validate", "", "schema", &["transform"]),
    ("upload", "Upload to storage", "s3", &["validate"]),
    ("send-digest", "Send digest", "email", &["upload"]),
    ("notify", "", "webhook", &["validate"]),
];

pub fn nightly_export() -> Vec<PipelineStep> {
    let steps = NIGHTLY_EXPORT.iter();
    steps
        .map(|(code, name, kind, needs)| {
            let step = PipelineStep::new(*code).name(*name).kind(*kind);
            step.needs(needs.iter().copied())
        })
        .collect()
}

/// A run of nightly-export: each step's state, milliseconds and progress.
fn run(states: [(&'static str, f64, f32); 7]) -> Vec<RunStep> {
    let steps = NIGHTLY_EXPORT.iter().zip(states);
    steps
        .map(|((code, name, kind, needs), (status, ms, share))| {
            RunStep::new(*code, status)
                .name(*name)
                .kind(*kind)
                .needs(needs.iter().copied())
                .duration_ms((ms > 0.0).then_some(ms))
                .progress((share > 0.0).then_some(share))
        })
        .collect()
}

/// Partway through: transform running, the rest waiting on it.
pub fn running() -> Vec<RunStep> {
    run([
        ("succeeded", 1840.0, 0.0),
        ("succeeded", 920.0, 0.0),
        ("running", 12_400.0, 0.62),
        ("queued", 0.0, 0.0),
        ("queued", 0.0, 0.0),
        ("queued", 0.0, 0.0),
        ("queued", 0.0, 0.0),
    ])
}

/// Failed at validate, so upload and the digest were skipped.
pub fn failed() -> Vec<RunStep> {
    run([
        ("succeeded", 1840.0, 0.0),
        ("succeeded", 920.0, 0.0),
        ("succeeded", 19_250.0, 0.0),
        ("failed", 310.0, 0.0),
        ("skipped", 0.0, 0.0),
        ("skipped", 0.0, 0.0),
        ("succeeded", 140.0, 0.0),
    ])
}

/// import-orders open in an editor: a source, a split that fans out, a transform edited since it
/// was saved, and an upload whose block is not installed. Every box keeps room for either badge
/// and an issue mark.
pub fn edited() -> Vec<PipelineStep> {
    let steps = [
        PipelineStep::new("orders")
            .kind("webhook")
            .source()
            .line_hint("Listens to orders.example.org"),
        PipelineStep::new("fetch")
            .name("Fetch order")
            .kind("http")
            .needs(["orders"]),
        PipelineStep::new("split")
            .name("Split by region")
            .kind("python")
            .needs(["fetch"])
            .count(
                GraphCount::new("4")
                    .icon(icons::SPLIT)
                    .title("Fans out into 4 runs, one per region"),
            )
            .hint("Retries twice"),
        PipelineStep::new("transform")
            .name("Join and reshape")
            .kind("sql")
            .needs(["split"])
            .badge(GraphBadge::new("edited").title("Changed since it was saved")),
        PipelineStep::new("upload")
            .name("Upload to storage")
            .kind("s3")
            .needs(["transform"])
            .badge(
                GraphBadge::new("not installed")
                    .tone(BadgeTone::Critical)
                    .title("The s3 block is not installed on worker"),
            ),
        PipelineStep::new("notify").kind("webhook").needs(["upload"]),
    ];
    steps
        .map(|step| step.reserve_badges(["edited", "not installed"]).reserve_issue())
        .into()
}

/// A run of import-orders partway through: split fans out per region with one retrying, transform
/// waits for it, and archive has its items counted rather than named.
pub fn fan_out() -> Vec<RunStep> {
    vec![
        RunStep::new("orders", "succeeded")
            .kind("webhook")
            .source()
            .duration_ms(40.0)
            .line_hint("Listens to orders.example.org"),
        RunStep::new("fetch", "succeeded")
            .name("Fetch orders")
            .kind("http")
            .needs(["orders"])
            .duration_ms(1840.0),
        RunStep::new("split", "running")
            .name("Split by region")
            .kind("python")
            .needs(["fetch"])
            .duration_ms(12_400.0)
            .progress(0.6)
            .count(GraphCount::new("5 items"))
            .hint("Sending each region on (60%)")
            .items([
                GraphChip::new("north").status("succeeded"),
                GraphChip::new("south").status("succeeded"),
                GraphChip::new("east").status("running"),
                GraphChip::new("west")
                    .status("failed")
                    .note("retry in 12s")
                    .reserve("retry in 99s"),
                GraphChip::new("central").status("queued"),
            ]),
        RunStep::new("transform", "waiting")
            .kind("sql")
            .needs(["split"])
            .items_summary("Waits for split")
            .hint("Waits for split to finish"),
        RunStep::new("archive", "running")
            .kind("s3")
            .needs(["fetch"])
            .duration_ms(4200.0)
            .count(
                GraphCount::new("64")
                    .icon(icons::LAYERS)
                    .title("64 items, one run each")
                    .on_line(),
            )
            .items_summary("41 succeeded · 3 failed · 20 queued"),
        RunStep::new("reply", "queued")
            .kind("email")
            .needs(["transform", "archive"])
            .reserve(["email · not sent"]),
    ]
}

/// One step in every state a run knows, each after the one before.
pub fn every_state() -> Vec<RunStep> {
    let states = [
        "succeeded",
        "completed_with_errors",
        "running",
        "waiting",
        "queued",
        "pending",
        "failed",
        "cancelled",
        "skipped",
    ];
    states.map(|state| RunStep::new(state, state).kind("python")).into()
}

/// The rebuild-index job: nine steps for each region, 57 in all.
pub fn large() -> Vec<PipelineStep> {
    const REGIONS: [&str; 6] = ["north", "south", "east", "west", "central", "coast"];
    const STEPS: [(&str, &str); 9] = [
        ("fetch", "http"),
        ("check", "schema"),
        ("transform", "sql"),
        ("validate", "schema"),
        ("index", "python"),
        ("upload", "s3"),
        ("verify", "http"),
        ("compact", "python"),
        ("report", "sql"),
    ];
    let mut steps = vec![PipelineStep::new("plan").kind("python")];
    for region in REGIONS {
        let mut before = "plan".to_owned();
        for (step, kind) in STEPS {
            let code = format!("{step}-{region}");
            steps.push(PipelineStep::new(code.clone()).kind(kind).needs([before]));
            before = code;
        }
    }
    let reports = REGIONS.map(|region| format!("report-{region}"));
    steps.push(PipelineStep::new("merge").kind("sql").needs(reports));
    steps.push(PipelineStep::new("notify").kind("webhook").needs(["merge"]));
    steps
}

/// import-orders with its steps named at length.
pub fn long_names() -> Vec<PipelineStep> {
    vec![
        PipelineStep::new("fetch").name("Fetch").kind("http"),
        PipelineStep::new("transform")
            .name("Transform orders into the warehouse layout")
            .kind("sql")
            .needs(["fetch"]),
        PipelineStep::new("validate")
            .name("Validate every order line against the inventory schema and the price list")
            .kind("schema")
            .needs(["transform"]),
        PipelineStep::new("upload")
            .name("Upload")
            .kind("s3")
            .needs(["validate"]),
        PipelineStep::new("notify").kind("webhook").needs(["validate"]),
    ]
}

/// The archive-orders job: sixteen steps one after another, a check beside every third.
pub fn long_chain() -> Vec<PipelineStep> {
    const STEPS: [(&str, &str); 16] = [
        ("fetch", "http"),
        ("unpack", "python"),
        ("transform", "sql"),
        ("validate", "schema"),
        ("merge", "sql"),
        ("index", "python"),
        ("compact", "python"),
        ("encrypt", "python"),
        ("upload", "s3"),
        ("verify", "http"),
        ("replicate", "s3"),
        ("compare", "sql"),
        ("prune", "s3"),
        ("report", "sql"),
        ("send-digest", "email"),
        ("notify", "webhook"),
    ];
    let mut steps: Vec<PipelineStep> = Vec::new();
    let mut before: Vec<String> = Vec::new();
    for (nth, (code, kind)) in STEPS.into_iter().enumerate() {
        steps.push(PipelineStep::new(code).kind(kind).needs(before));
        before = vec![code.to_owned()];
        if nth % 3 == 1 {
            let check = format!("check-{code}");
            steps.push(PipelineStep::new(check.clone()).kind("schema").needs([code]));
            before.push(check);
        }
    }
    steps
}

/// The sync-inventory job: a fetch for each of eight harbors, too many for one rank of a narrow
/// canvas.
pub fn wide() -> Vec<PipelineStep> {
    let harbors = ["north", "south", "east", "west", "central", "coast", "island", "river"];
    let fetches = harbors.map(|harbor| format!("fetch-{harbor}"));
    let plan = PipelineStep::new("plan").kind("python");
    let each = fetches
        .iter()
        .map(|code| PipelineStep::new(code.clone()).kind("http").needs(["plan"]));
    let merge = PipelineStep::new("merge").kind("sql").needs(fetches.clone());
    [plan].into_iter().chain(each).chain([merge]).collect()
}
