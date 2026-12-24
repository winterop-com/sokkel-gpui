//! The conversations and the messages the demo starts with, at times before now.

use crate::model::{Channel, Given, Kind, ME, Message, PEOPLE, SharedFile, teammates};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

pub fn channels(now: i64) -> Vec<Channel> {
    let channel = |id: &str, topic: &str, place: i64, read: i64| Channel {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: Kind::Channel,
        topic: topic.to_owned(),
        members: PEOPLE.iter().map(|person| person.id.to_owned()).collect(),
        star: None,
        place,
        read: now - read,
        muted: false,
        created: now - 90 * DAY,
    };
    let of = |ids: [&str; 3]| ids.map(str::to_owned).to_vec();
    let news = "Everything Tidevann: news, questions and the week ahead.";
    let deploys = "Deploys, runs and incidents for harbor. On call this week: grace.";
    let imports = "juniper’s data: import-orders, sync-inventory and the exports.";
    let digest = "larkspur’s dashboards and the weekly send-digest.";
    let export = "Each night’s export as it runs. Failures land here.";
    let pages = "Pages, handovers and the rota. Only the people on call.";
    let rooms = [
        channel("general", news, 0, 3 * HOUR),
        Channel {
            star: Some(0),
            ..channel("harbor", deploys, 1, 2 * HOUR)
        },
        Channel {
            members: of([ME, "linus", "grace"]),
            ..channel("juniper", imports, 2, 30 * MINUTE)
        },
        Channel {
            members: of([ME, "margaret", "linus"]),
            ..channel("larkspur", digest, 3, 26 * HOUR)
        },
        Channel {
            muted: true,
            ..channel("nightly-export", export, 4, 26 * HOUR)
        },
        Channel {
            kind: Kind::Private,
            members: of([ME, "grace", "linus"]),
            star: Some(1),
            ..channel("on-call", pages, 5, 0)
        },
    ];
    let direct = (10..).zip(teammates()).map(|(place, person)| {
        let read = if person.id == "grace" { HOUR } else { 0 };
        Channel {
            name: person.id.to_owned(),
            kind: Kind::Direct,
            members: vec![ME.to_owned(), person.id.to_owned()],
            ..channel(&format!("dm-{}", person.id), "", place, read)
        }
    });
    rooms.into_iter().chain(direct).collect()
}

/// Where, who, how many minutes ago, and what.
type Line = (&'static str, &'static str, i64, &'static str);

const LINES: [Line; 29] = [
    (
        "general",
        "margaret",
        1620,
        "Morning all. The larkspur review moved to Thursday at 14:00.",
    ),
    (
        "general",
        "grace",
        1610,
        "Thanks. I will bring the numbers from the **api** latency work.",
    ),
    (
        "general",
        "linus",
        240,
        "Reminder: the scheduler goes read-only for ten minutes at 16:00 while we rotate its keys.",
    ),
    (
        "general",
        "ada",
        235,
        "Noted. I paused `rebuild-index` until it is back.",
    ),
    ("general", "margaret", 70, "Lunch at the harbor café on Friday, anyone?"),
    (
        "harbor",
        "grace",
        1500,
        "The deploy of **api 1.4.0** is done. The rollout took 6 minutes and no run was interrupted.",
    ),
    (
        "harbor",
        "linus",
        1495,
        "Nice. `nightly-export` still writes to the old bucket; I will move it tomorrow.",
    ),
    (
        "harbor",
        "ada",
        180,
        "Morning. `nightly-export` failed at **validate** again: 37 rows carry an amount that is not a number.",
    ),
    (
        "harbor",
        "ada",
        179,
        "```\nvalidate: 37 rows failed\n  row 112  amount: \"n/a\" is not a number\n  row 340  amount: \"12,50\" is not a number\n```",
    ),
    (
        "harbor",
        "margaret",
        90,
        "@ada is `12,50` a decimal comma? Then the locale fixes most of them.",
    ),
    (
        "harbor",
        "grace",
        45,
        "The queue backed up while it retried. It drained by 08:10.",
    ),
    (
        "harbor",
        "linus",
        12,
        "The worker is on 3 replicas again. Back to green.",
    ),
    (
        "juniper",
        "linus",
        300,
        "`import-orders` now runs every 15 minutes instead of hourly.",
    ),
    ("juniper", "grace", 280, "Does `sync-inventory` keep up with that?"),
    (
        "juniper",
        "linus",
        270,
        "So far: the last 12 runs took under 40 seconds each.",
    ),
    (
        "juniper",
        "linus",
        20,
        "Heads up @ada: the transform step changes its date format on Monday.",
    ),
    (
        "larkspur",
        "margaret",
        1680,
        "This week’s `send-digest` went to 1,240 readers. Opens are up 8 percent.",
    ),
    (
        "larkspur",
        "linus",
        1620,
        "The dashboard tiles for Europe now load from the new index.",
    ),
    (
        "larkspur",
        "margaret",
        120,
        "Could someone check why the regions chart shows Oceania twice?",
    ),
    (
        "nightly-export",
        "margaret",
        1800,
        "Run 412 **succeeded** in 18 minutes.",
    ),
    (
        "nightly-export",
        "grace",
        360,
        "Run 413 **failed** at validate. Rows are in the thread in #harbor.",
    ),
    (
        "on-call",
        "grace",
        1320,
        "Handing over to ada on Monday. Nothing open, two alerts muted on the scheduler.",
    ),
    ("on-call", "ada", 1260, "Thanks, got it."),
    (
        "dm-grace",
        "grace",
        80,
        "Could you take the juniper release review at 14:00? I am stuck in the incident review.",
    ),
    ("dm-grace", "ada", 75, "Sure. Anything I should look at first?"),
    (
        "dm-grace",
        "grace",
        40,
        "The migration in step 3. It renames a column the larkspur dashboards read.",
    ),
    ("dm-linus", "linus", 1560, "Thanks for the review on the upload step!"),
    ("dm-linus", "ada", 1558, "Any time."),
    (
        "dm-margaret",
        "margaret",
        4320,
        "Welcome to larkspur. The dashboards live under docs.example.org/larkspur.",
    ),
];

/// The message about the failed export, and the replies under it.
const STARTER: &str = "m-harbor-starter";
const REPLIES: [(&str, i64, &str); 4] = [
    (
        "grace",
        170,
        "Same file as last week? The export from juniper changed its number format on Monday.",
    ),
    (
        "linus",
        160,
        "Yes, juniper switched to `nb-NO`. I can parse with the locale in `transform`.",
    ),
    ("linus", 159, "Then `validate` can stay strict for the empty amounts."),
    ("ada", 150, "Sounds good, go ahead."),
];

fn given(emoji: &str, name: &str, by: &[&str]) -> Vec<Given> {
    vec![Given {
        emoji: emoji.to_owned(),
        name: name.to_owned(),
        by: by.iter().map(|id| (*id).to_owned()).collect(),
    }]
}

pub fn messages(now: i64) -> Vec<Message> {
    let line = |id: String, channel: &str, author: &str, ago: i64, text: &str| Message {
        id,
        channel: channel.to_owned(),
        author: author.to_owned(),
        at: now - ago * MINUTE,
        text: text.to_owned(),
        ..Message::default()
    };
    let lines = LINES.iter().enumerate().map(|(at, (channel, author, ago, text))| {
        let mut message = line(format!("m-{at}"), channel, author, *ago, text);
        match at {
            3 => message.reactions = given("\u{1F44D}", "thumbs up", &["linus", "grace"]),
            5 => message.reactions = given("\u{1F680}", "rocket", &["ada", "linus", "margaret"]),
            7 => message.id = STARTER.to_owned(),
            9 => {
                message.files = vec![SharedFile {
                    id: "f-csv".to_owned(),
                    name: "orders-failed.csv".to_owned(),
                    detail: "CSV, 4 KB".to_owned(),
                    ..SharedFile::default()
                }];
            }
            10 => message.pinned = true,
            14 => message.reactions = given("\u{1F44F}", "clapping hands", &["grace"]),
            21 => message.pinned = true,
            _ => {}
        }
        message
    });
    let replies = REPLIES.iter().enumerate().map(|(at, (author, ago, text))| Message {
        parent: Some(STARTER.to_owned()),
        ..line(format!("r-{at}"), "harbor", author, *ago, text)
    });
    lines.chain(replies).collect()
}
