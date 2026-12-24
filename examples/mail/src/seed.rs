//! The mail the demo starts with, dated back from the moment it is first opened.

use crate::model::{Draft, DraftMode, Drawn, Folder, Letter, MailFile, Recipient, Scene, Thread};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

const EXPORT_CSV: &str = "row,order,field,problem
112,ord-20418,currency,missing
113,ord-20419,currency,missing
240,ord-20546,total,not a number
241,ord-20547,total,not a number
377,ord-20683,customer,unknown id
512,ord-20818,currency,missing
";

const PLAN_CSV: &str = "time,step,owner,job
06:00,stop the scheduler,linus,
06:05,run sync-inventory by hand,linus,sync-inventory
08:00,switch the api to harbor.example.org,grace,
08:30,run nightly-export and check validate,ada,nightly-export
09:00,start the scheduler again,margaret,
";

const INDEX_JSON: &str = r#"{
  "job": "rebuild-index",
  "project": "larkspur",
  "before": { "minutes": 19, "steps": ["fetch", "upload", "transform", "validate"] },
  "after": { "minutes": 6, "steps": ["fetch", "transform", "upload", "validate"] },
  "documents": 184213
}
"#;

const RULES_YAML: &str = "# What validate checks in import-orders
currency:
  required: true
  oneOf: [NOK, EUR, USD]
total:
  type: number
  min: 0
customer:
  exists: customers
";

const ADA: &str = "ada@example.org";
const GRACE: &str = "grace@example.org";
const LINUS: &str = "linus@example.org";
const MARGARET: &str = "margaret@example.org";
const DIGEST: &str = "digest@tidevann.example.org";

fn letter(from: &str, to: &[&str], at: i64, body: &str) -> Letter {
    Letter {
        id: String::new(),
        from: from.to_owned(),
        to: to.iter().map(|one| (*one).to_owned()).collect(),
        cc: Vec::new(),
        at,
        body: body.to_owned(),
        files: Vec::new(),
    }
}

impl Letter {
    fn with(self, files: impl IntoIterator<Item = MailFile>) -> Self {
        let files = files.into_iter().collect();
        Self { files, ..self }
    }
}

/// A read conversation, last active with its last letter.
fn thread(
    id: &str,
    subject: &str,
    folder: Folder,
    labels: &[&str],
    letters: impl IntoIterator<Item = Letter>,
) -> Thread {
    let letters: Vec<Letter> = letters
        .into_iter()
        .enumerate()
        .map(|(nth, letter)| Letter {
            id: format!("{id}-{}", nth + 1),
            ..letter
        })
        .collect();
    Thread {
        id: id.to_owned(),
        subject: subject.to_owned(),
        folder,
        unread: false,
        starred: false,
        labels: labels.iter().map(|label| (*label).to_owned()).collect(),
        at: letters.last().map_or(0, |letter| letter.at),
        letters,
        snoozed_until: None,
        reply_due: None,
    }
}

fn photo(id: &str, name: &str, size: u64, kind: Drawn, (hue, accent, seed): (u16, u16, u32)) -> MailFile {
    let scene = Scene {
        kind,
        hue,
        accent,
        seed,
    };
    MailFile::scene(id, name, size, scene)
}

pub fn threads(now: i64) -> Vec<Thread> {
    use Folder::{Archive, Inbox, Sent, Trash};
    let ago = |time: i64| now - time;
    let launch = [
        letter(
            GRACE,
            &[ADA, LINUS, MARGARET],
            ago(3 * DAY + 4 * HOUR),
            "Here is a first draft of the harbor launch checklist. Please add what is missing before Monday, and say which steps you own.",
        ),
        letter(
            LINUS,
            &[GRACE, ADA, MARGARET],
            ago(2 * DAY + 6 * HOUR),
            "The cutover window on Saturday morning is too tight for the inventory sync. It needs two hours on its own, so I would start at 06:00.",
        ),
        letter(
            MARGARET,
            &[GRACE, ADA, LINUS],
            ago(DAY + 3 * HOUR),
            "The extra worker hours for the weekend are approved. 06:00 works for me, and I will be on call until the digest goes out.",
        ),
        letter(
            GRACE,
            &[ADA, LINUS, MARGARET],
            ago(42 * MINUTE),
            "Linus is right about the cutover window. The plan for Saturday:

1. **06:00** stop the scheduler and run `sync-inventory` once by hand
2. **08:00** switch the api to `harbor.example.org`
3. **08:30** run `nightly-export` and check the validate step
4. **09:00** start the scheduler again

The cutover plan is attached. Ada, can you take step 3?",
        )
        .with([MailFile::text("launch-plan", "cutover-plan.csv", PLAN_CSV)]),
    ];
    let failed = letter(
        "scheduler@tidevann.example.org",
        &[ADA],
        ago(2 * HOUR),
        "**nightly-export** failed in **juniper** at the `validate` step after 4m 12s.

37 rows of `orders-2026-11.csv` were rejected. The first of them are attached. The run before it succeeded.",
    )
    .with([MailFile::text("export-rows", "rejected-rows.csv", EXPORT_CSV)]);
    let budget = Letter {
        cc: vec![GRACE.to_owned()],
        ..letter(
            MARGARET,
            &[ADA],
            ago(3 * HOUR),
            "Here are the numbers we talked about on Monday. The worker hours went up when the import moved to the night, and the scheduler hours went down. Can you look them over before Thursday?",
        )
    };
    let index = [
        letter(
            ADA,
            &[LINUS],
            ago(DAY + 5 * HOUR),
            "How long does rebuild-index take now? The larkspur search was slow again this morning.",
        ),
        letter(
            LINUS,
            &[ADA],
            ago(DAY + 2 * HOUR),
            "The index rebuild now finishes in 6 minutes instead of 19. I moved the transform before the upload. The numbers are attached.",
        )
        .with([MailFile::text("index-json", "rebuild-index.json", INDEX_JSON)]),
    ];
    let site = letter(
        LINUS,
        &[ADA, GRACE],
        ago(DAY + 6 * HOUR),
        "Three photos from the visit: the quay at dawn, the lighthouse past the breakwater, and the islands from the office roof.",
    )
    .with([
        photo("site-quay", "quay-at-dawn.jpg", 412_000, Drawn::Tide, (205, 28, 11)),
        photo("site-lighthouse", "lighthouse.jpg", 388_000, Drawn::Lighthouse, (220, 40, 7)),
        photo("site-islands", "islands-from-the-roof.jpg", 455_000, Drawn::Islands, (190, 140, 23)),
    ]);
    let review = letter(
        GRACE,
        &[ADA, MARGARET],
        ago(DAY + 8 * HOUR),
        "Can we move it to 14:00? The larkspur screens are not ready before lunch.",
    );
    let week = letter(
        DIGEST,
        &[ADA],
        ago(2 * DAY),
        "This week across harbor, juniper and larkspur:

- 12 runs succeeded
- 2 failed, both nightly-export at validate
- 1 was cancelled

send-digest reached 214 people.",
    );
    let orders = [
        letter(
            GRACE,
            &[ADA],
            ago(4 * DAY + 3 * HOUR),
            "The CSV from the shop now has a currency column. I added it to the transform step, and validate checks it too. The rules are attached.",
        )
        .with([MailFile::text("orders-rules", "validate-rules.yaml", RULES_YAML)]),
        letter(
            ADA,
            &[GRACE],
            ago(4 * DAY),
            "Thanks. I will watch the next nightly-export for rows without one.",
        ),
    ];
    let sync = letter(
        MARGARET,
        &[ADA],
        ago(6 * DAY),
        "Every hour on weekdays works for the warehouse. Weekends can stay at once a day.",
    );
    let welcome = letter(
        MARGARET,
        &[ADA],
        ago(12 * DAY),
        "I have added you to the larkspur project. The first thing to look at is the scheduler, then the rebuild-index job.",
    );
    let limits = letter(
        ADA,
        &[LINUS],
        ago(5 * DAY),
        "We hit the api limit twice on Tuesday during import-orders. Could we raise it for the worker?",
    );
    let old = letter(
        DIGEST,
        &[ADA],
        ago(9 * DAY),
        "9 runs succeeded and 1 was skipped across harbor and juniper.",
    );
    let unread = |thread| Thread { unread: true, ..thread };
    let starred = |thread| Thread {
        starred: true,
        ..thread
    };
    vec![
        starred(unread(thread(
            "launch",
            "Harbor launch checklist",
            Inbox,
            &["harbor"],
            launch,
        ))),
        unread(thread(
            "export-failed",
            "nightly-export failed at validate",
            Inbox,
            &["alerts", "juniper"],
            [failed],
        )),
        unread(thread(
            "budget",
            "Juniper budget for the first quarter",
            Inbox,
            &["juniper"],
            [budget],
        )),
        thread("index", "rebuild-index timings", Inbox, &["larkspur"], index),
        thread("site", "Photos from the harbor site visit", Inbox, &["harbor"], [site]),
        starred(thread(
            "review",
            "Design review on Thursday",
            Inbox,
            &["larkspur"],
            [review],
        )),
        thread("digest-week", "Your weekly digest", Inbox, &[], [week]),
        thread("orders", "import-orders mapping", Inbox, &["juniper"], orders),
        thread("sync", "sync-inventory schedule", Archive, &["juniper"], [sync]),
        thread("welcome", "Welcome to larkspur", Archive, &["larkspur"], [welcome]),
        thread("limits", "api rate limits", Sent, &[], [limits]),
        thread("old-digest", "Your weekly digest", Trash, &[], [old]),
    ]
}

pub fn drafts(now: i64) -> Vec<Draft> {
    vec![Draft {
        id: "draft-notes".to_owned(),
        thread: None,
        mode: DraftMode::New,
        to: vec![Recipient::new(MARGARET)],
        cc: Vec::new(),
        subject: "Notes for the juniper review".to_owned(),
        body: "Margaret,\n\nA few things I would like to raise on Thursday:\n\n- the worker hours at night\n- "
            .to_owned(),
        files: Vec::new(),
        at: now - 5 * HOUR,
        send_at: None,
    }]
}
