//! What a reader does with their mail, pressed and typed in a window.

use std::time::Duration;

use gpui::{Entity, point, px};
use mail::Mail;
use mail::model::{Folder, Thread};
use sokkel_gpui_testkit::run;
use tidevann_shared::shots::{NOW, Stage, put, stage};

struct Window {
    stage: Stage,
    app: Entity<Mail>,
}

impl Window {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Mail>((1280.0, 800.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Mail) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn thread(&mut self, id: &str) -> Thread {
        self.read(|app| app.post.threads.get(id).cloned().expect("a conversation"))
    }

    fn checked(&mut self) -> usize {
        self.read(|app| app.checked.len())
    }
}

fn the_keys_walk_the_list_and_mark_it_read() {
    let mut window = Window::at("inbox");
    window.stage.keys("j");
    assert_eq!(window.page(), "inbox/launch");
    assert!(!window.thread("launch").unread);
    window.stage.keys("j j k");
    assert_eq!(window.page(), "inbox/export-failed");
    window.stage.keys("shift-u");
    assert_eq!(window.page(), "inbox");
    assert!(window.thread("export-failed").unread);
}

fn archiving_goes_to_the_next_and_undo_brings_it_back() {
    let mut window = Window::at("inbox/budget");
    window.stage.keys("e");
    assert_eq!(window.page(), "inbox/index");
    assert_eq!(window.thread("budget").folder, Folder::Archive);
    window.stage.click("Undo");
    assert_eq!(window.thread("budget").folder, Folder::Inbox);
    window.stage.keys("g a");
    assert_eq!(window.page(), "archive");
}

fn a_selection_is_carried_whole_onto_a_label() {
    let mut window = Window::at("inbox");
    window.stage.keys("j x j x");
    assert_eq!(window.checked(), 2);
    let from = window.stage.find("Harbor launch checklist").center();
    let to = window.stage.find("larkspur").center();
    window.stage.drag(from, point(to.x, to.y + px(1.0)));
    for id in ["launch", "export-failed"] {
        assert!(window.thread(id).labels.iter().any(|label| label == "larkspur"), "{id}");
    }
    assert_eq!(window.checked(), 2, "still ticked");
    window.stage.keys("g s");
    assert_eq!(window.checked(), 0, "let go in another view");
}

fn a_letter_is_written_kept_sent_and_called_back() {
    let mut window = Window::at("inbox");
    window.stage.keys("c");
    window.stage.type_text("lin");
    window.stage.keys("down enter");
    window.stage.click("Subject");
    window.stage.type_text("Kaien på Ålesund");
    window.stage.advance(Duration::from_millis(650));
    let kept = window.read(|app| app.post.drafts.rows()[0].clone());
    assert_eq!(
        (kept.subject.as_str(), kept.party().as_str()),
        ("Kaien på Ålesund", "Linus")
    );
    window.stage.click("Send");
    assert!(window.read(|app| app.post.drafts.rows()[0].send_at.is_some()));
    window.stage.click("Undo");
    assert!(window.read(|app| app.composer.is_some() && app.post.drafts.rows()[0].send_at.is_none()));
    window.stage.click("Discard");
    assert_eq!(window.read(|app| app.post.drafts.rows().len()), 1, "the seeded one");
}

fn a_reply_begins_in_its_text_and_an_untouched_one_leaves_nothing() {
    let mut window = Window::at("inbox/budget");
    window.stage.keys("r");
    window.stage.click("Close");
    assert_eq!(window.read(|app| app.post.drafts.rows().len()), 1);
    window.stage.keys("r");
    window.stage.keys("cmd-up");
    window.stage.type_text("Ja. ");
    window.stage.click("Close");
    let body = window.read(|app| app.post.drafts.rows()[0].body.clone());
    assert!(body.starts_with("Ja. \n\nAda"), "{body}");
}

fn a_snooze_takes_a_conversation_out_until_its_time() {
    let mut window = Window::at("inbox/launch");
    window.stage.click("Snooze");
    window.stage.click("Tomorrow");
    assert_eq!(window.page(), "inbox/export-failed");
    assert_eq!(window.thread("launch").snoozed_until, Some(NOW + 23 * 3_600_000));
    let app = window.app.clone();
    put(&mut window.stage, &app, |app| {
        app.post.turn(NOW + 23 * 3_600_000);
    });
    assert!(window.thread("launch").unread);
}

fn main() {
    run(&[
        ("the keys", the_keys_walk_the_list_and_mark_it_read),
        ("archiving", archiving_goes_to_the_next_and_undo_brings_it_back),
        ("a carried selection", a_selection_is_carried_whole_onto_a_label),
        ("a letter", a_letter_is_written_kept_sent_and_called_back),
        (
            "a reply",
            a_reply_begins_in_its_text_and_an_untouched_one_leaves_nothing,
        ),
        ("a snooze", a_snooze_takes_a_conversation_out_until_its_time),
    ]);
}
