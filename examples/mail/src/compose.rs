//! The composer: recipients, subject, text and files, kept as a draft while it is written, and sent
//! with a moment to undo.

use std::time::Duration;

use gpui::{App, Context, Entity, Focusable as _, SharedString, Task, Window, prelude::*};
use sokkel_gpui::files::BroughtFile;
use sokkel_gpui::{
    Address, AddressInput, Button, Contact, Dialog, DialogClose, DialogConfirm, DialogWidth, FileField, FileKind,
    FileLimits, HeldFile, InlineField, InputEvent, InputState, TextField, TextareaState, Toast, icons, is_address, now,
    spoken,
};

use crate::app::{Hand, Mail};
use crate::files::picture;
use crate::model::{Draft, DraftMode, Held, ME, MailFile, PEOPLE, Recipient, Thread, name_of};
use crate::words::Clock;

/// How long after a change the draft is kept.
const SAVE_AFTER: Duration = Duration::from_millis(600);

/// The largest file a letter takes.
const MAX_SIZE: u64 = 1_500_000;

impl Draft {
    /// An empty letter.
    pub fn new(id: String, signature: &str, now: i64) -> Self {
        Self {
            id,
            thread: None,
            mode: DraftMode::New,
            to: Vec::new(),
            cc: Vec::new(),
            subject: String::new(),
            body: signed("", signature),
            files: Vec::new(),
            at: now,
            send_at: None,
        }
    }

    /// A reply, a reply to all, or a forward of a conversation's latest letter.
    pub fn from_thread(id: String, thread: &Thread, mode: DraftMode, signature: &str, clock: &Clock) -> Self {
        let last = thread.last();
        let sent = clock.sent(last.at);
        let from = name_of(&last.from);
        let first = match last.from == ME {
            true => last.to.clone(),
            false => vec![last.from.clone()],
        };
        let forward = mode == DraftMode::Forward;
        let others = last.to.iter().chain(&last.cc);
        let others = others.filter(|one| mode == DraftMode::All && *one != ME && !first.contains(one));
        let body = if forward {
            let head = format!(
                "\n\n---------- Forwarded letter ----------\nFrom: {from} <{}>\nDate: {sent}\nSubject: {}\n\n{}",
                last.from, thread.subject, last.body
            );
            signed(&head, signature)
        } else {
            let quoted: Vec<String> = last.body.split('\n').map(|line| format!("> {line}")).collect();
            let answer = signed("", signature);
            format!("{answer}\n\nOn {sent}, {from} wrote:\n\n{}", quoted.join("\n"))
        };
        Self {
            thread: Some(thread.id.clone()),
            mode,
            cc: others.map(|one| Recipient::new(one)).collect(),
            to: match forward {
                true => Vec::new(),
                false => first.iter().map(|one| Recipient::new(one)).collect(),
            },
            subject: format!("{} {}", if forward { "Fwd:" } else { "Re:" }, bare(&thread.subject)),
            body,
            files: match forward {
                true => last.files.clone(),
                false => Vec::new(),
            },
            ..Self::new(id, "", clock.now)
        }
    }

    /// Why it cannot be sent as it stands.
    fn refusal(&self) -> Option<String> {
        if self.to.is_empty() {
            return Some("Add someone to send it to.".to_owned());
        }
        let everyone = self.to.iter().chain(&self.cc);
        let wrong: Vec<&str> = everyone
            .map(|one| one.address.as_str())
            .filter(|address| !is_address(address))
            .collect();
        (!wrong.is_empty()).then(|| format!("{} is not an address.", wrong.join(", ")))
    }

    /// Whom it goes to, by name.
    pub fn party(&self) -> String {
        self.to.iter().map(Recipient::shown).collect::<Vec<_>>().join(", ")
    }
}

/// The text with the signature under it, a blank line between.
fn signed(text: &str, signature: &str) -> String {
    match signature.trim() {
        "" => text.to_owned(),
        signature => format!("{text}\n\n{signature}"),
    }
}

/// A subject without the mark of the reply or the forward it was.
fn bare(subject: &str) -> &str {
    let marked = |mark: &str| {
        let start = subject.get(..mark.len())?;
        start
            .eq_ignore_ascii_case(mark)
            .then(|| subject[mark.len()..].trim_start())
    };
    marked("re:").or_else(|| marked("fwd:")).unwrap_or(subject)
}

/// A file from the reader's disk as a letter carries it.
fn attached(id: String, file: &BroughtFile) -> Option<MailFile> {
    let path = file.path.clone()?;
    let name = file.name.to_string();
    let text = match FileKind::of(&name) {
        FileKind::Table | FileKind::Json | FileKind::Text | FileKind::Code => std::fs::read(&path).ok(),
        _ => None,
    };
    let held = match text {
        Some(text) => Held::Text(String::from_utf8_lossy(&text).into_owned()),
        None => Held::File(path),
    };
    Some(MailFile {
        id,
        name,
        size: file.size,
        held,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Saving {
    None,
    Waiting,
    Saved,
}

/// The draft open in the dialog, and where it stands.
pub struct Composer {
    pub draft: Draft,
    subject: Entity<InputState>,
    body: Entity<TextareaState>,
    /// The reader changed it since it opened; an untouched reply leaves no draft behind.
    dirty: bool,
    saving: Saving,
    keeping: Option<Task<()>>,
    /// The text is to have the focus once the dialog stands.
    enter: bool,
}

impl Mail {
    pub fn open_draft(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        let subject = cx.new(|cx| InputState::new(window, cx).default_value(draft.subject.clone()));
        let body = cx.new(|cx| TextareaState::new(window, cx).default_value(draft.body.clone()));
        cx.subscribe(&subject, |app, subject, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let words = subject.read(cx).value().to_string();
                app.write(cx, |draft| draft.subject = words);
            }
        })
        .detach();
        cx.subscribe(&body, |app, body, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let words = body.read(cx).value().to_string();
                app.write(cx, |draft| draft.body = words);
            }
        })
        .detach();
        self.composer = Some(Composer {
            enter: !draft.to.is_empty(),
            draft,
            subject,
            body,
            dirty: false,
            saving: Saving::None,
            keeping: None,
        });
        cx.notify();
    }

    fn draft_id(&self, now: i64) -> String {
        let taken = |id: &String| self.post.drafts.get(id).is_some();
        let mut ids = (now..).map(|at| format!("draft-{at}"));
        ids.find(|id| !taken(id)).expect("numbers go on")
    }

    pub fn compose_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = now(cx);
        let draft = Draft::new(self.draft_id(now), &self.prefs.signature, now);
        self.open_draft(draft, window, cx);
    }

    /// Answers or forwards the conversation that is open.
    pub fn compose_from(&mut self, mode: DraftMode, window: &mut Window, cx: &mut Context<Self>) {
        let clock = self.clock(cx);
        let id = self.draft_id(clock.now);
        let Some(thread) = self.open_thread() else { return };
        let draft = Draft::from_thread(id, thread, mode, &self.prefs.signature, &clock);
        self.open_draft(draft, window, cx);
    }

    /// Changes the draft in the composer, kept a moment later once it holds something.
    fn write(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Draft)) {
        let at = now(cx);
        let Some(composer) = &mut self.composer else { return };
        change(&mut composer.draft);
        composer.draft.at = at;
        composer.dirty = true;
        composer.keeping = None;
        if composer.draft.written() {
            composer.saving = Saving::Waiting;
            composer.keeping = Some(cx.spawn(async move |app, cx| {
                cx.background_executor().timer(SAVE_AFTER).await;
                app.update(cx, |app, cx| {
                    app.keep_draft();
                    cx.notify();
                })
                .ok();
            }));
        }
        cx.notify();
    }

    /// Keeps the draft as it stands, if the reader wrote in it; whether it did.
    fn keep_draft(&mut self) -> bool {
        let Some(composer) = &mut self.composer else {
            return false;
        };
        if !composer.dirty || !composer.draft.written() {
            return false;
        }
        composer.saving = Saving::Saved;
        let draft = Draft {
            send_at: None,
            ..composer.draft.clone()
        };
        self.post.drafts.upsert(draft).is_ok()
    }

    fn close_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.keep_draft() {
            Toast::new("Draft saved").show(window, cx);
        }
        self.composer = None;
    }

    fn discard_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(composer) = self.composer.take() else { return };
        // one never kept has nothing to throw away
        if self.post.drafts.get(&composer.draft.id).is_some() {
            self.post.drafts.remove(&composer.draft.id).ok();
            Toast::new("Draft discarded").show(window, cx);
        }
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(composer) = self.composer.take_if(|composer| composer.draft.refusal().is_none()) else {
            return;
        };
        let wait = self.prefs.undo;
        let draft = Draft {
            send_at: Some(now(cx) + i64::from(wait) * 1000),
            ..composer.draft
        };
        let (id, party) = (draft.id.clone(), draft.party());
        self.post.drafts.upsert(draft).ok();
        let undo = Hand::new(cx).press(move |app, window, cx| app.call_back(&id, window, cx));
        Toast::new("Sending")
            .description(format!("To {party}"))
            .timeout(Duration::from_secs(wait.into()))
            .action("Undo", undo)
            .show(window, cx);
    }

    /// Opens a letter on its way out again, unless it has gone.
    fn call_back(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let now = now(cx);
        let held = self.post.drafts.get(id).and_then(|draft| draft.send_at);
        if !held.is_some_and(|at| at > now) {
            Toast::new("Too late to undo: it has gone").show(window, cx);
            return;
        }
        if let Ok(draft) = self.post.drafts.update(id, |draft| draft.send_at = None) {
            self.open_draft(draft, window, cx);
        }
    }
}

pub fn draw(app: &mut Mail, hand: &Hand, window: &mut Window, cx: &mut App) -> Option<Dialog> {
    let composer = app.composer.as_mut()?;
    if std::mem::take(&mut composer.enter) {
        let text = composer.body.focus_handle(cx);
        // the dialog takes the focus as it is first drawn
        window.defer(cx, move |window, cx| window.focus(&text, cx));
    }
    let draft = &composer.draft;
    let people = |id: &'static str, label: &'static str, to: &[Recipient], put: fn(&mut Draft, Vec<Recipient>)| {
        AddressInput::new(id, label)
            .bare()
            .value(to.iter().map(Address::from))
            .contacts(contacts())
            .on_change(hand.hear(move |app, to: &[Address], _, cx| {
                let to = to.iter().map(Recipient::from).collect();
                app.write(cx, |draft| put(draft, to));
            }))
    };
    let subject = InlineField::new(
        "subject",
        "Subject",
        TextField::new(&composer.subject, "Subject").bare(),
    )
    .focus(composer.subject.focus_handle(cx));
    let files = FileField::new("files", "Attach")
        .files(draft.files.iter().map(|file| {
            let held = HeldFile::new(file.id.clone(), file.name.clone(), file.size);
            held.image(picture(file))
        }))
        .limits(FileLimits {
            max_size: Some(MAX_SIZE),
            ..FileLimits::default()
        })
        .on_add(hand.hear(|app, brought: &Vec<BroughtFile>, _, cx| {
            app.write(cx, |draft| {
                for file in brought {
                    let taken = |id: &String| draft.files.iter().any(|file| file.id == *id);
                    let id = (1..).map(|nth| format!("file-{nth}")).find(|id| !taken(id));
                    draft.files.extend(id.and_then(|id| attached(id, file)));
                }
            });
        }))
        .on_remove(hand.hear(|app, id: &SharedString, _, cx| {
            app.write(cx, |draft| draft.files.retain(|file| file.id != id.as_ref()));
        }));
    let send = DialogConfirm::new("Send", hand.press(|app, window, cx| app.send(window, cx)))
        .reason(draft.refusal().map(SharedString::from));
    let saving = match composer.saving {
        Saving::None => "",
        Saving::Waiting => "Saving draft",
        Saving::Saved => "Draft saved",
    };
    Some(
        Dialog::new(SharedString::from(draft.id.clone()), draft.mode.title())
            .width(DialogWidth::Lg)
            .close_on_outside_press(false)
            .cancel_label("Close")
            .confirm(send)
            .action(
                Button::new("discard", "Discard")
                    .ghost()
                    .icon(icons::TRASH_2)
                    .on_click(hand.press(|app, window, cx| app.discard_open(window, cx))),
            )
            .note(spoken("saving", saving).changes())
            .on_close(hand.hear(|app, _: &DialogClose, window, cx| app.close_composer(window, cx)))
            .child(people("to", "To", &draft.to, |draft, to| draft.to = to))
            .child(people("cc", "Cc", &draft.cc, |draft, cc| draft.cc = cc))
            .child(subject)
            .child(TextField::area(&composer.body, "Message").bare().rows(12))
            .child(files),
    )
}

/// The people suggested as an address is typed: everyone the post knows but the reader.
fn contacts() -> impl Iterator<Item = Contact> {
    let others = PEOPLE.iter().filter(|(address, _)| *address != ME);
    others.map(|(address, name)| Contact::new(*name, *address))
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::Zone;

    use super::*;
    use crate::seed;

    const NOW: i64 = 1_794_992_400_000;
    const SIGNED: &str = "\n\nAda";

    fn draft(thread: &str, mode: DraftMode) -> Draft {
        let threads = seed::threads(NOW);
        let thread = threads.iter().find(|one| one.id == thread).unwrap();
        let clock = Clock {
            now: NOW,
            zone: Zone::utc(),
        };
        Draft::from_thread("draft-1".to_owned(), thread, mode, " Ada\n", &clock)
    }

    fn addresses(to: &[Recipient]) -> Vec<&str> {
        to.iter().map(|one| one.address.as_str()).collect()
    }

    #[test]
    fn a_reply_goes_to_the_writer_with_the_letter_under_it() {
        let reply = draft("budget", DraftMode::Reply);
        assert_eq!(addresses(&reply.to), ["margaret@example.org"]);
        assert!(reply.cc.is_empty() && reply.files.is_empty());
        assert_eq!(reply.subject, "Re: Juniper budget for the first quarter");
        let start = format!("{SIGNED}\n\nOn Today, 06:00, Margaret wrote:\n\n> Here are the numbers");
        assert!(reply.body.starts_with(&start), "{}", reply.body);
        let all = draft("budget", DraftMode::All);
        assert_eq!(addresses(&all.cc), ["grace@example.org"], "never the reader");
        let own = draft("orders", DraftMode::All);
        assert_eq!(
            addresses(&own.to),
            ["grace@example.org"],
            "whom the reader's own letter went to"
        );
        assert!(own.cc.is_empty());
    }

    #[test]
    fn a_forward_carries_the_letter_and_its_files_to_no_one_yet() {
        let forward = draft("launch", DraftMode::Forward);
        assert!(forward.to.is_empty());
        assert_eq!(forward.files.len(), 1);
        assert_eq!(forward.subject, "Fwd: Harbor launch checklist");
        assert!(
            forward
                .body
                .contains("From: Grace <grace@example.org>\nDate: Today, 08:18\n")
        );
        assert!(forward.body.ends_with("step 3?\n\nAda"));
        assert_eq!([bare("RE: a"), bare("fwd:a"), bare("Reef: a")], ["a", "a", "Reef: a"]);
    }

    #[test]
    fn a_letter_is_sent_only_to_addresses() {
        let mut letter = Draft::new("draft-1".to_owned(), "", NOW);
        assert!(!letter.written());
        assert_eq!(letter.refusal().as_deref(), Some("Add someone to send it to."));
        letter.to = vec![Recipient::new("grace@example.org")];
        assert!(letter.written() && letter.refusal().is_none());
        letter.cc = vec![Recipient::new("linus")];
        assert_eq!(letter.refusal().as_deref(), Some("linus is not an address."));
    }
}
