//! The mail, and the simulated post office that moves it: new mail from the people and the services
//! on a timer, answers to letters the reader sent, snoozed conversations coming back, and sent
//! letters going out once their time to be undone has passed.

use tidevann_shared::backend::Collection;

use crate::model::{
    Draft, DraftMode, Drawn, Folder, Letter, ME, MailFile, ReplyDue, Scene, Thread, answerer_of, name_of,
};
use crate::seed;

/// One piece of mail the post may bring.
struct Arrival {
    from: &'static str,
    subject: &'static str,
    body: &'static str,
    labels: &'static [&'static str],
    cc: &'static [&'static str],
    files: fn() -> Vec<MailFile>,
}

const GRACE: &str = "grace@example.org";
const LINUS: &str = "linus@example.org";
const MARGARET: &str = "margaret@example.org";
const SCHEDULER: &str = "scheduler@tidevann.example.org";
const DIGEST: &str = "digest@tidevann.example.org";

const fn arrival(
    from: &'static str,
    labels: &'static [&'static str],
    subject: &'static str,
    body: &'static str,
) -> Arrival {
    Arrival {
        from,
        subject,
        body,
        labels,
        cc: &[],
        files: Vec::new,
    }
}

const FAILED_ROWS: &str = "row,order,field,problem
88,ord-21002,currency,missing
91,ord-21005,total,not a number
";

const HILLS: Scene = Scene {
    kind: Drawn::Peaks,
    hue: 30,
    accent: 200,
    seed: 41,
};

const ARRIVALS: [Arrival; 10] = [
    arrival(
        SCHEDULER,
        &["alerts", "harbor"],
        "send-digest succeeded",
        "**send-digest** finished in 38s in **harbor** and reached 214 people. Every step succeeded: fetch, transform, validate, upload and notify.",
    ),
    arrival(
        GRACE,
        &["harbor"],
        "Cutover rehearsal went well",
        "We ran the whole cutover against the staging api this afternoon. sync-inventory took 1h 40m, so 06:00 leaves us room. Nothing failed at validate.",
    ),
    arrival(
        SCHEDULER,
        &["alerts", "larkspur"],
        "nightly-export failed at upload",
        "**nightly-export** failed in **larkspur** at the `upload` step after 7m 03s: the worker could not reach `files.example.org`. It will be tried again in 15 minutes.",
    ),
    Arrival {
        cc: &[GRACE],
        ..arrival(
            MARGARET,
            &["larkspur"],
            "Larkspur roadmap for next quarter",
            "I have put the larkspur plans for next quarter in one place. Search comes first, then the scheduler\u{2019}s new calendar. Tell me what is missing before Friday.",
        )
    },
    arrival(
        LINUS,
        &["juniper"],
        "import-orders is queued behind rebuild-index",
        "import-orders sat queued for 20 minutes this morning, waiting on rebuild-index. Could we give the worker a second slot at night?",
    ),
    Arrival {
        files: || vec![MailFile::text("skipped-rows", "skipped-rows.csv", FAILED_ROWS)],
        ..arrival(
            SCHEDULER,
            &["alerts", "juniper"],
            "import-orders completed with errors",
            "**import-orders** completed with errors in **juniper**: 2 rows were skipped at `validate`. They are attached.",
        )
    },
    Arrival {
        files: || vec![MailFile::scene("hills", "hills-over-the-harbor.jpg", 398_000, HILLS)],
        ..arrival(
            GRACE,
            &["harbor"],
            "A photo from the hills",
            "I walked up above the harbor at lunch. The light was too good not to send.",
        )
    },
    arrival(
        DIGEST,
        &[],
        "Your daily digest",
        "Today across harbor, juniper and larkspur:

- 9 runs succeeded
- 1 failed (nightly-export at upload)
- 2 are running and 1 is queued",
    ),
    arrival(
        MARGARET,
        &[],
        "On call this weekend",
        "I have you down for Sunday, Ada, with Linus on Saturday. Swap with him directly if that does not work.",
    ),
    arrival(
        LINUS,
        &["juniper"],
        "sync-inventory cancelled",
        "I cancelled the 14:00 sync-inventory run by hand: the warehouse was in the middle of a count. The next one runs at 15:00 as usual.",
    ),
];

/// What the people say back to a letter from the reader.
fn answers(from: &str) -> [&'static str; 3] {
    match from {
        LINUS => [
            "Got it. I will run it again tonight and send you the timings.",
            "Makes sense. I will change the schedule and keep the old one behind a flag for a week.",
            "Thanks. The worker has room for it after 22:00.",
        ],
        MARGARET => [
            "Thank you, that is clear. Approved from my side.",
            "Fine by me. Keep an eye on the worker hours, they are the part that moves.",
            "Noted. I will bring it up with the larkspur team on Thursday.",
        ],
        _ => [
            "Thanks, Ada. That works for me. I will put it in the harbor plan.",
            "Good catch. I will look at it this afternoon and write back if anything is off.",
            "Agreed. Let us talk it through at the standup tomorrow.",
        ],
    }
}

/// How long after the first mail comes, and the least between mails, in milliseconds.
const FIRST: i64 = 25_000;
const BETWEEN: i64 = 60_000;

/// What is kept of the post for the next start.
pub type Kept = (Vec<Thread>, Vec<Draft>, i64, usize);

pub struct Post {
    pub threads: Collection<Thread>,
    pub drafts: Collection<Draft>,
    /// When the next mail comes, and how many have come before it.
    next: i64,
    brought: usize,
}

impl Post {
    pub fn seeded(now: i64) -> Self {
        Self {
            threads: Collection::new("conversation", seed::threads(now)),
            drafts: Collection::new("draft", seed::drafts(now)),
            next: now + FIRST,
            brought: 0,
        }
    }

    /// None while the mail is as the demo starts.
    pub fn kept(&self) -> Option<Kept> {
        let (threads, drafts) = (self.threads.kept(), self.drafts.kept());
        (threads.is_some() || drafts.is_some()).then(|| {
            let threads = threads.unwrap_or_else(|| self.threads.rows().to_vec());
            let drafts = drafts.unwrap_or_else(|| self.drafts.rows().to_vec());
            (threads, drafts, self.next, self.brought)
        })
    }

    pub fn restore(&mut self, (threads, drafts, next, brought): Kept) {
        self.threads.restore(Some(threads));
        self.drafts.restore(Some(drafts));
        (self.next, self.brought) = (next, brought);
    }

    /// Changes the conversations with these ids; one deleted since is passed by.
    pub fn change(&mut self, ids: &[String], change: impl Fn(&mut Thread)) {
        for id in ids {
            self.threads.update(id, &change).ok();
        }
    }

    /// Does whatever is due by now, and says whether anything was.
    pub fn turn(&mut self, now: i64) -> bool {
        let due = |draft: &&Draft| draft.send_at.is_some_and(|at| at <= now);
        let going: Vec<Draft> = self.drafts.rows().iter().filter(due).cloned().collect();
        let mut moved = !going.is_empty();
        for draft in going {
            self.send(draft, now);
        }
        let ids: Vec<String> = self.threads.rows().iter().map(|thread| thread.id.clone()).collect();
        for id in ids {
            let Some(thread) = self.threads.get(&id) else { continue };
            let answered = thread.reply_due.clone().filter(|due| due.at <= now);
            let woken = thread.snoozed_until.filter(|until| *until <= now);
            if answered.is_none() && woken.is_none() {
                continue;
            }
            moved = true;
            self.change(&[id], |thread| {
                if let Some(due) = &answered {
                    let letter = answer(thread, &due.from, now);
                    thread.letters.push(letter);
                    (thread.reply_due, thread.at) = (None, now);
                }
                if let Some(until) = woken {
                    (thread.snoozed_until, thread.at) = (None, until);
                }
                if thread.folder != Folder::Trash {
                    thread.folder = Folder::Inbox;
                }
                thread.unread = true;
            });
        }
        if self.next <= now {
            self.bring(now);
            moved = true;
        }
        moved
    }

    /// A new conversation in the inbox from the next mail in the list.
    fn bring(&mut self, now: i64) {
        let nth = self.brought;
        // the gap is the same for the same mail each time, so the demo runs alike
        self.next = now + BETWEEN + (nth as i64 * 7919) % BETWEEN;
        self.brought = nth + 1;
        let mail = &ARRIVALS[nth % ARRIVALS.len()];
        let owned = |list: &[&str]| list.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
        let letter = Letter {
            id: "letter-1".to_owned(),
            from: mail.from.to_owned(),
            to: owned(&[ME]),
            cc: owned(mail.cc),
            at: now,
            body: mail.body.to_owned(),
            files: (mail.files)(),
        };
        let made = self.threads.create(|id| Thread {
            id,
            subject: mail.subject.to_owned(),
            folder: Folder::Inbox,
            unread: true,
            starred: false,
            labels: owned(mail.labels),
            at: now,
            letters: vec![letter],
            snoozed_until: None,
            reply_due: None,
        });
        made.ok();
    }

    /// Sends a draft whose time to be undone has passed: into its conversation, or as a new one.
    fn send(&mut self, draft: Draft, now: i64) {
        self.drafts.remove(&draft.id).ok();
        let addresses = |to: &[crate::model::Recipient]| to.iter().map(|one| one.address.clone()).collect::<Vec<_>>();
        let letter = Letter {
            id: "letter-1".to_owned(),
            from: ME.to_owned(),
            to: addresses(&draft.to),
            cc: addresses(&draft.cc),
            at: now,
            body: draft.body,
            files: draft.files,
        };
        let reply_due = answerer_of(&letter.to).map(|from| ReplyDue {
            from: from.clone(),
            at: now + 20_000 + (letter.body.chars().count() as i64 % 20) * 1000,
        });
        let into = draft.thread.filter(|_| draft.mode != DraftMode::Forward);
        if let Some(id) = into.filter(|id| self.threads.get(id).is_some()) {
            self.change(&[id], |thread| {
                thread.letters.push(Letter {
                    id: format!("letter-{}", thread.letters.len() + 1),
                    ..letter.clone()
                });
                if thread.folder == Folder::Trash {
                    thread.folder = Folder::Inbox;
                }
                (thread.at, thread.reply_due) = (now, reply_due.clone());
            });
            return;
        }
        let subject = match draft.subject.trim() {
            "" => "(no subject)".to_owned(),
            _ => draft.subject,
        };
        let made = self.threads.create(|id| Thread {
            id,
            subject,
            letters: vec![letter],
            folder: Folder::Sent,
            unread: false,
            starred: false,
            labels: Vec::new(),
            at: now,
            snoozed_until: None,
            reply_due,
        });
        made.ok();
    }
}

/// The letter a person answers with, the next of their answers for this conversation.
fn answer(thread: &Thread, from: &str, now: i64) -> Letter {
    let said = answers(from);
    let body = said[thread.letters.len() % said.len()];
    Letter {
        id: format!("letter-{}", thread.letters.len() + 1),
        from: from.to_owned(),
        to: vec![ME.to_owned()],
        cc: Vec::new(),
        at: now,
        body: format!("{body}\n\n{}", name_of(from)),
        files: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Recipient;

    const NOW: i64 = 1_794_992_400_000;

    fn draft(mode: DraftMode, thread: Option<&str>, body: &str) -> Draft {
        Draft {
            id: "draft-1".to_owned(),
            thread: thread.map(str::to_owned),
            mode,
            to: vec![Recipient::new(DIGEST), Recipient::new(LINUS)],
            cc: Vec::new(),
            subject: " ".to_owned(),
            body: body.to_owned(),
            files: Vec::new(),
            at: NOW,
            send_at: Some(NOW + 10_000),
        }
    }

    #[test]
    fn mail_comes_in_turn_with_the_same_gaps_each_time() {
        let mut post = Post::seeded(NOW);
        assert!(!post.turn(NOW + FIRST - 1));
        assert!(post.kept().is_none());
        assert!(post.turn(NOW + FIRST));
        let first = &post.threads.rows()[0];
        assert_eq!((first.subject.as_str(), first.unread), ("send-digest succeeded", true));
        assert!(!post.turn(NOW + FIRST + BETWEEN - 1));
        assert!(post.turn(NOW + FIRST + BETWEEN));
        assert_eq!(post.next, NOW + FIRST + 2 * BETWEEN + 7919);
        assert_eq!(post.threads.rows()[0].subject, "Cutover rehearsal went well");
        let kept = post.kept().unwrap();
        let mut again = Post::seeded(NOW);
        again.restore(kept);
        assert_eq!((again.next, again.brought), (post.next, 2));
    }

    #[test]
    fn a_sent_letter_goes_once_its_wait_is_over_and_is_answered() {
        let mut post = Post::seeded(NOW);
        post.next = i64::MAX;
        post.drafts
            .insert([draft(DraftMode::Reply, Some("index"), "Good.")])
            .unwrap();
        assert!(!post.turn(NOW + 9_999));
        assert!(post.turn(NOW + 10_000));
        assert!(post.drafts.get("draft-1").is_none());
        let sent = post.threads.get("index").unwrap();
        assert_eq!((sent.letters.len(), sent.at, sent.unread), (3, NOW + 10_000, false));
        let due = sent.reply_due.clone().unwrap();
        assert_eq!(
            (due.from.as_str(), due.at),
            (LINUS, NOW + 35_000),
            "the first who answers mail"
        );
        assert!(post.turn(due.at));
        let answered = post.threads.get("index").unwrap();
        assert!(answered.unread && answered.reply_due.is_none());
        assert_eq!(
            answered.last().body,
            "Got it. I will run it again tonight and send you the timings.\n\nLinus"
        );
    }

    #[test]
    fn a_forward_starts_a_conversation_of_its_own() {
        let mut post = Post::seeded(NOW);
        post.next = i64::MAX;
        post.drafts
            .insert([draft(DraftMode::Forward, Some("index"), "")])
            .unwrap();
        post.turn(NOW + 10_000);
        let made = &post.threads.rows()[0];
        assert_eq!((made.subject.as_str(), made.folder), ("(no subject)", Folder::Sent));
        assert_eq!(post.threads.get("index").unwrap().letters.len(), 2);
    }

    #[test]
    fn a_snoozed_conversation_comes_back_unread_and_one_in_the_trash_stays_there() {
        let mut post = Post::seeded(NOW);
        post.next = i64::MAX;
        post.change(
            &["sync".to_owned(), "old-digest".to_owned(), "gone".to_owned()],
            |thread| {
                thread.snoozed_until = Some(NOW + 5);
            },
        );
        assert!(post.turn(NOW + 60));
        let sync = post.threads.get("sync").unwrap();
        assert_eq!((sync.folder, sync.unread, sync.at), (Folder::Inbox, true, NOW + 5));
        assert_eq!(post.threads.get("old-digest").unwrap().folder, Folder::Trash);
    }
}
