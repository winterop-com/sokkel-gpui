//! The teammates, simulated: they post in their channels and in their conversations with the
//! reader, reply in threads, react, come and go, answer the reader when written to or mentioned,
//! and join and act on a call. All of it is made up here; nothing leaves the machine.

use sokkel_gpui::Presence;

use crate::live::{Call, Live, set, thread_place};
use crate::model::{Channel, ME, Message, Talks, named_in, teammates};

/// What each teammate says on their own, by channel.
fn said(channel: &str) -> &'static [&'static str] {
    match channel {
        "general" => &[
            "The wifi in the Bergen office is back.",
            "New docs for the api are up at docs.example.org/api.",
            "Friday demo: margaret shows the new larkspur dashboard.",
            "Please fill in the on-call rota for next month before Friday.",
            "Who has the key for the projector room?",
        ],
        "harbor" => &[
            "`rebuild-index` **succeeded** in 4 minutes.",
            "The api’s p95 latency is down to 180 ms after the cache change.",
            "Deploying **worker 2.3.1** now.",
            "worker 2.3.1 is out. No run was interrupted.",
            "`send-digest` is **queued** behind `import-orders`; it starts in a few minutes.",
            "Seeing a few retries in `upload`. Watching it.",
        ],
        "juniper" => &[
            "`import-orders` **succeeded**: 3,412 orders in 52 seconds.",
            "`sync-inventory` was **skipped**: nothing changed since the last run.",
            "I am adding a check in `validate` for empty product codes.",
            "The transform step now reads the locale from the source.",
            "Run 88 of `import-orders` is **running** longer than usual.",
        ],
        "larkspur" => &[
            "The Europe tile now shows the last 30 days.",
            "Fixed the doubled Oceania row: two region codes pointed at one place.",
            "`send-digest` is **pending** until the numbers are in.",
            "The draft of next week’s digest is in the larkspur folder.",
            "Anyone mind if I move the cities chart below the map?",
        ],
        "on-call" => &[
            "Quiet night. One alert on the scheduler, and it cleared itself.",
            "False alarm: the api’s health check timed out once.",
            "Handover notes are in the pinned message.",
        ],
        // to the reader alone
        "dm-grace" => &[
            "Do you have five minutes for the harbor review?",
            "Thanks for picking up the alert earlier.",
            "Did the `rebuild-index` change land?",
        ],
        "dm-linus" => &[
            "Could you look at my change to `transform`? It is small.",
            "The import is green again.",
            "Lunch?",
        ],
        "dm-margaret" => &[
            "Can I borrow you for the larkspur demo on Friday?",
            "Is the api’s quota per project or per app?",
            "Thanks for the numbers!",
        ],
        _ => REPLIES,
    }
}

const REPLIES: &[&str] = &[
    "Agreed.",
    "I can take that.",
    "Good catch, thanks.",
    "Let me check the logs and get back to you.",
    "That matches what I saw in the worker.",
    "Done, it is merged.",
];

/// How a teammate answers the reader.
const ANSWERS: &[&str] = &[
    "On it.",
    "Sure, give me ten minutes.",
    "Good question. I think it is the scheduler; let me check.",
    "Yes, that works for me.",
    "I just looked: the last run **succeeded**.",
    "Thanks! I will read it after the standup.",
];

const QUICK: &[(&str, &str)] = &[
    ("\u{1F44D}", "thumbs up"),
    ("\u{1F440}", "eyes"),
    ("\u{1F389}", "party popper"),
    ("\u{2705}", "check mark button"),
];

const HOUR: i64 = 3_600_000;

/// How often the teammates post on their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Pace {
    Off,
    #[default]
    Calm,
    Busy,
}

/// A run of numbers from a seed, the same each time for a test.
struct Random(u64);

impl Random {
    /// From 0 up to 1.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn chance(&mut self, of: f64) -> bool {
        self.next() < of
    }

    fn between(&mut self, low: i64, high: i64) -> i64 {
        low + (self.next() * (high - low) as f64) as i64
    }

    fn pick<T>(&mut self, list: impl IntoIterator<Item = T>) -> Option<T> {
        let mut list: Vec<T> = list.into_iter().collect();
        let at = (self.next() * list.len() as f64) as usize;
        (at < list.len()).then(|| list.swap_remove(at))
    }
}

/// Something a teammate does once its time has come.
#[derive(Clone, Debug, PartialEq)]
enum Deed {
    /// The next thing done on their own.
    Next,
    Type(Line),
    Say(Line),
    React(String, String),
    /// These are of the call that started then.
    Join(i64, String),
    Stir(i64),
    Talk(i64),
}

/// What someone is writing, and where.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    who: String,
    channel: String,
    parent: Option<String>,
    text: String,
}

impl Line {
    fn place(&self) -> String {
        let thread = self.parent.as_deref().map(thread_place);
        thread.unwrap_or_else(|| self.channel.clone())
    }
}

pub struct Teammates {
    random: Random,
    /// The export run the nightly-export channel is on.
    run: u32,
    /// What is to come, and when; the next deed on their own waits for the first turn.
    due: Vec<(i64, Deed)>,
    begun: bool,
}

impl Teammates {
    pub fn new(seed: u64) -> Self {
        Self {
            random: Random(seed),
            run: 414,
            due: Vec::new(),
            begun: false,
        }
    }

    /// Does all whose time has come, and says whether there was any.
    pub fn turn(&mut self, now: i64, pace: Pace, talks: &mut Talks, live: &mut Live) -> bool {
        if !self.begun {
            self.begun = true;
            self.wait(now, pace);
        }
        let mut done = false;
        // what a deed brings on in turn is due later than now
        while let Some(at) = self.first_due(now) {
            let (_, deed) = self.due.remove(at);
            self.act(deed, now, pace, talks, live);
            done = true;
        }
        done
    }

    fn first_due(&self, now: i64) -> Option<usize> {
        let due = self.due.iter().enumerate().filter(|(_, (at, _))| *at <= now);
        due.min_by_key(|(_, (at, _))| *at).map(|(at, _)| at)
    }

    /// Sets when they next do something on their own.
    fn wait(&mut self, now: i64, pace: Pace) {
        let after = match pace {
            // looked at again soon, for a change of the pace
            Pace::Off => 3000,
            Pace::Calm => self.random.between(18_000, 35_000),
            Pace::Busy => self.random.between(5000, 11_000),
        };
        self.due.push((now + after, Deed::Next));
    }

    fn act(&mut self, deed: Deed, now: i64, pace: Pace, talks: &mut Talks, live: &mut Live) {
        match deed {
            Deed::Next => {
                if pace != Pace::Off {
                    self.on_their_own(now, talks, live);
                }
                self.wait(now, pace);
            }
            Deed::Type(line) => self.start(line, now, live),
            Deed::Say(line) => {
                live.set_typing(&line.place(), &line.who, false);
                talks.post(Message {
                    channel: line.channel,
                    author: line.who,
                    at: now,
                    text: line.text,
                    parent: line.parent,
                    ..Message::default()
                });
            }
            Deed::React(message, who) => {
                if let Some((emoji, name)) = self.random.pick(QUICK) {
                    talks.toggle_reaction(&message, &who, emoji, name);
                }
            }
            Deed::Join(call, who) => {
                let muted = self.random.chance(0.5);
                if let Some(call) = on(live, call).filter(|call| !call.joined.contains(&who)) {
                    set(&mut call.muted, &who, muted);
                    call.joined.push(who);
                }
            }
            Deed::Stir(call) => self.stir(call, now, live),
            Deed::Talk(call) => self.talk(call, now, live),
        }
    }

    /// Types for a moment, then says it.
    fn start(&mut self, line: Line, now: i64, live: &mut Live) {
        live.set_typing(&line.place(), &line.who, true);
        let after = self.random.between(1800, 3800);
        self.due.push((now + after, Deed::Say(line)));
    }

    fn on_their_own(&mut self, now: i64, talks: &mut Talks, live: &mut Live) {
        let roll = self.random.next();
        if roll < 0.55 {
            self.speak(now, talks, live);
        } else if roll < 0.75 {
            let since = now - 6 * HOUR;
            let recent = talks
                .said()
                .filter(|message| message.parent.is_none() && message.at > since);
            let target = self.random.pick(recent.cloned().collect::<Vec<_>>());
            let Some((target, who)) = target.and_then(|target| self.other(target, talks)) else {
                return;
            };
            let text = self.random.pick(REPLIES).copied().unwrap_or_default().to_owned();
            let line = Line {
                who,
                channel: target.channel,
                parent: Some(target.id),
                text,
            };
            self.start(line, now, live);
        } else if roll < 0.92 {
            let recent = talks.said().rev().filter(|message| message.at > now - 3 * HOUR);
            let target = self.random.pick(recent.take(12).cloned().collect::<Vec<_>>());
            let Some((target, who)) = target.and_then(|target| self.other(target, talks)) else {
                return;
            };
            let Some((emoji, name)) = self.random.pick(QUICK) else {
                return;
            };
            let mut there = target.reactions.iter().filter(|one| one.emoji == *emoji);
            if !there.any(|one| one.by.contains(&who)) {
                talks.toggle_reaction(&target.id, &who, emoji, name);
            }
        } else if let Some(who) = self.random.pick(teammates()) {
            let next = match live.presence(who.id) {
                Presence::Active => Presence::Away,
                _ => Presence::Active,
            };
            live.presence.insert(who.id.to_owned(), next);
        }
    }

    /// Someone in a message's conversation other than the reader and its author.
    fn other(&mut self, message: Message, talks: &Talks) -> Option<(Message, String)> {
        let room = talks.channels.get(&message.channel)?;
        let who = self.random.pick(room.others().filter(|id| *id != message.author))?;
        Some((message, who.to_owned()))
    }

    fn speak(&mut self, now: i64, talks: &Talks, live: &mut Live) {
        let rooms = talks.channels.rows().iter();
        let rooms: Vec<&Channel> = rooms.filter(|one| !one.direct() || self.random.chance(0.25)).collect();
        let Some(room) = self.random.pick(rooms) else {
            return;
        };
        let Some(who) = self.random.pick(room.others()) else {
            return;
        };
        let text = match room.id.as_str() {
            "nightly-export" => self.export_line(),
            id => self.random.pick(said(id)).copied().unwrap_or_default().to_owned(),
        };
        let line = Line {
            who: who.to_owned(),
            channel: room.id.clone(),
            parent: None,
            text,
        };
        self.start(line, now, live);
    }

    fn export_line(&mut self) -> String {
        self.run += 1;
        let (run, minutes) = (self.run, self.random.between(12, 22));
        let lines = [
            format!("Run {run} **queued**."),
            format!("Run {run} **running**: fetch done, transform at 40 percent."),
            format!("Run {run} **succeeded** in {minutes} minutes."),
            format!("Run {run} **completed_with_errors**: 3 rows skipped at validate."),
        ];
        self.random.pick(lines).unwrap_or_default()
    }

    /// Answers a message of the reader's: in a conversation with one teammate, or wherever the reader
    /// mentions one.
    pub fn answer(&mut self, message: &Message, talks: &Talks) {
        let Some(room) = talks.channels.get(&message.channel) else {
            return;
        };
        let asked: Vec<String> = match room.direct() {
            true => vec![room.name.clone()],
            false => {
                let named = named_in(&message.text).into_iter().map(|id| id.to_string());
                named.filter(|id| id != ME && room.members.contains(id)).collect()
            }
        };
        for (index, who) in (0..).zip(asked) {
            let line = Line {
                who,
                channel: room.id.clone(),
                parent: message.parent.clone(),
                text: self.random.pick(ANSWERS).copied().unwrap_or_default().to_owned(),
            };
            self.due.push((message.at + 1200 + index * 2500, Deed::Type(line)));
        }
        if self.random.chance(0.35)
            && let Some(who) = self.random.pick(room.others())
        {
            let after = self.random.between(4000, 12_000);
            let react = Deed::React(message.id.clone(), who.to_owned());
            self.due.push((message.at + after, react));
        }
    }

    /// Brings a conversation's members to a call that started, one by one.
    pub fn called(&mut self, call: &Call, talks: &Talks) {
        let started = call.started;
        let coming = talks.channels.get(&call.channel).into_iter();
        let coming = coming.flat_map(Channel::others).take(3);
        for (index, who) in (0..).zip(coming) {
            self.due
                .push((started + 1500 + index * 2200, Deed::Join(started, who.to_owned())));
        }
        self.due.push((started + 8000, Deed::Stir(started)));
        self.due.push((started + 3000, Deed::Talk(started)));
    }

    /// Now and then someone on the call mutes, unmutes or raises a hand.
    fn stir(&mut self, started: i64, now: i64, live: &mut Live) {
        let Some(call) = on(live, started) else {
            return;
        };
        if let Some(who) = self.random.pick(call.joined.clone()) {
            if self.random.chance(0.7) {
                let muted = !call.muted.contains(&who);
                set(&mut call.muted, &who, muted);
                call.speaking = call.speaking.take().filter(|one| !muted || *one != who);
            } else {
                let raised = !call.hands.contains(&who);
                set(&mut call.hands, &who, raised);
            }
        }
        let after = self.random.between(5000, 10_000);
        self.due.push((now + after, Deed::Stir(started)));
    }

    /// Now and then someone with their microphone on speaks for a while, then falls quiet.
    fn talk(&mut self, started: i64, now: i64, live: &mut Live) {
        let Some(call) = on(live, started) else {
            return;
        };
        let open = call.joined.iter().filter(|who| !call.muted.contains(*who)).cloned();
        call.speaking = match call.speaking {
            Some(_) => None,
            None => self.random.pick(open.collect::<Vec<_>>()),
        };
        let after = match call.speaking {
            Some(_) => self.random.between(2500, 6000),
            None => self.random.between(1500, 4000),
        };
        self.due.push((now + after, Deed::Talk(started)));
    }
}

/// The call that started then, while it goes on.
fn on(live: &mut Live, started: i64) -> Option<&mut Call> {
    live.call.as_mut().filter(|call| call.started == started)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_794_992_400_000;

    struct World {
        teammates: Teammates,
        talks: Talks,
        live: Live,
        now: i64,
    }

    impl World {
        fn new(seed: u64) -> Self {
            Self {
                teammates: Teammates::new(seed),
                talks: Talks::seeded(NOW),
                live: Live::default(),
                now: NOW,
            }
        }

        /// Lets seconds go by one at a time.
        fn pass(&mut self, seconds: i64, pace: Pace) {
            for _ in 0..=seconds {
                self.teammates.turn(self.now, pace, &mut self.talks, &mut self.live);
                self.now += 1000;
            }
        }

        fn write(&mut self, channel: &str, parent: Option<&str>, text: &str) {
            let id = self.talks.post(Message {
                channel: channel.into(),
                author: ME.into(),
                at: self.now,
                text: text.into(),
                parent: parent.map(str::to_owned),
                ..Message::default()
            });
            let message = self.talks.messages.get(&id).unwrap().clone();
            self.teammates.answer(&message, &self.talks);
        }

        fn since(&self, at: i64) -> Vec<&Message> {
            self.talks.said().filter(|message| message.at >= at).collect()
        }
    }

    #[test]
    fn they_say_nothing_on_their_own_when_only_answering() {
        let mut world = World::new(1);
        world.pass(600, Pace::Off);
        assert!(world.since(NOW).is_empty());
        world.pass(120, Pace::Busy);
        assert!(!world.since(NOW).is_empty(), "the pace is heard while the app runs");
    }

    #[test]
    fn a_lively_hour_stays_within_each_conversation() {
        for seed in 0..5 {
            let mut world = World::new(seed);
            world.pass(3600, Pace::Busy);
            let said = world.since(NOW);
            assert!((150..450).contains(&said.len()), "{}", said.len());
            for message in &said {
                let room = world.talks.channels.get(&message.channel).unwrap();
                assert!(!message.mine() && room.members.contains(&message.author), "{message:?}");
                assert!(!message.text.is_empty());
            }
            assert!(said.iter().any(|message| message.parent.is_some()));
            assert!(world.live.typing.len() < 4, "no one is left typing");
        }
    }

    #[test]
    fn a_teammate_answers_where_they_were_written_to() {
        let mut world = World::new(3);
        world.write("dm-linus", None, "Lunch?");
        world.pass(2, Pace::Off);
        assert_eq!(world.live.typing_at("dm-linus"), ["linus"]);
        world.pass(5, Pace::Off);
        assert!(world.live.typing.is_empty());
        let answer = world.since(NOW)[1].clone();
        assert_eq!((answer.author.as_str(), answer.channel.as_str()), ("linus", "dm-linus"));

        let from = world.now;
        world.write("harbor", Some("m-harbor-starter"), "@grace and @linus, and me @ada");
        world.pass(12, Pace::Off);
        let answers: Vec<&str> = world.since(from)[1..].iter().map(|one| one.author.as_str()).collect();
        assert_eq!(answers, ["grace", "linus"]);
        assert_eq!(world.since(from)[1].parent.as_deref(), Some("m-harbor-starter"));

        let from = world.now;
        world.write("juniper", None, "@margaret is not in here, and no one else is named");
        world.pass(12, Pace::Off);
        assert_eq!(world.since(from).len(), 1);
    }

    #[test]
    fn a_calls_members_join_and_act_until_it_ends() {
        let mut world = World::new(7);
        let call = Call {
            channel: "harbor".into(),
            started: NOW,
            ..Call::default()
        };
        world.teammates.called(&call, &world.talks);
        world.live.call = Some(call);
        world.pass(2, Pace::Off);
        assert_eq!(world.live.call.as_ref().unwrap().joined, ["grace"]);
        world.pass(5, Pace::Off);
        assert_eq!(world.live.call.as_ref().unwrap().joined, ["grace", "linus", "margaret"]);
        let mut spoke = 0;
        for _ in 0..120 {
            world.pass(0, Pace::Off);
            let call = world.live.call.as_ref().unwrap();
            if let Some(who) = &call.speaking {
                assert!(!call.muted.contains(who), "no one speaks with their microphone off");
                spoke += 1;
            }
        }
        assert!(spoke > 5, "{spoke}");
        world.live.call = None;
        world.pass(20, Pace::Off);
        assert!(world.teammates.due.iter().all(|(_, deed)| *deed == Deed::Next));
    }
}
