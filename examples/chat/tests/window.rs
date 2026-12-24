//! What a reader does in the chat, pressed and typed in a window.

use std::time::Duration;

use chat::Chat;
use chat::model::{Message, Unread};
use chat::teammates::Pace;
use gpui::{Entity, point, px};
use sokkel_gpui_testkit::run;
use tidevann_shared::shots::{NOW, Stage, put, stage};

struct Window {
    stage: Stage,
    app: Entity<Chat>,
    now: i64,
}

impl Window {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Chat>((1280.0, 800.0), false, false, NOW, path);
        stage.activate();
        put(&mut stage, &app, |app| app.prefs.pace = Pace::Off);
        Self { stage, app, now: NOW }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Chat) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    /// Lets seconds go by, one at a time.
    fn pass(&mut self, seconds: i64) {
        for _ in 0..seconds {
            self.now += 1000;
            let (app, now) = (self.app.clone(), self.now);
            self.stage.update(|_, cx| {
                sokkel_gpui::set_now(Some(now), cx);
                app.update(cx, |app, cx| {
                    app.pass(cx);
                    cx.notify();
                });
            });
        }
    }

    /// The last message in a conversation or under a message.
    fn last(&mut self, channel: &str) -> Message {
        self.read(|app| {
            let mut said = app.talks.said().rev();
            said.find(|one| one.channel == channel).cloned().expect("a message")
        })
    }

    fn unread(&mut self, channel: &str) -> Unread {
        self.read(|app| app.talks.unread(app.talks.channels.get(channel).expect("a channel")))
    }
}

fn a_message_is_sent_and_answered() {
    let mut window = Window::at("c/dm-linus");
    window.stage.click("Message linus");
    window.stage.type_text("Blåbær til lunsj?");
    window.stage.keys("enter");
    assert_eq!(window.last("dm-linus").text, "Blåbær til lunsj?");
    window.pass(2);
    assert_eq!(
        window.read(|app| app.typing("dm-linus")).as_deref(),
        Some("linus is typing")
    );
    window.pass(5);
    assert_eq!(window.last("dm-linus").author, "linus");
    assert_eq!(window.unread("dm-linus").messages, 0, "read as it comes");
}

fn a_draft_waits_in_its_own_place() {
    let mut window = Window::at("c/general");
    window.stage.click("Message #general");
    window.stage.type_text("half a tho");
    window.stage.click("juniper");
    assert_eq!(window.page(), "c/juniper");
    window.stage.click("Message #juniper");
    window.stage.type_text("Hei");
    window.stage.keys("enter");
    assert_eq!(window.last("juniper").text, "Hei");
    window.stage.click("general");
    window.stage.click("Message #general");
    window.stage.type_text("ught");
    window.stage.keys("enter");
    assert_eq!(window.last("general").text, "half a thought");
}

fn a_reply_goes_to_the_channel_when_asked() {
    let mut window = Window::at("c/harbor/thread/m-harbor-starter");
    window.stage.click("Reply");
    window.stage.type_text("In the thread");
    window.stage.keys("enter");
    let reply = window.last("harbor");
    assert_eq!((reply.parent.as_deref(), reply.also), (Some("m-harbor-starter"), false));
    window.stage.click("Also send to #harbor");
    window.stage.click("Reply");
    window.stage.type_text("And outside");
    window.stage.keys("enter");
    assert!(window.last("harbor").also);
}

fn a_message_marked_unread_stays_so_until_the_conversation_is_left() {
    let mut window = Window::at("c/juniper");
    assert_eq!(window.unread("juniper").messages, 0);
    window.stage.hover("grace, 04:20");
    window.stage.click("More actions");
    window.stage.click("Mark unread");
    assert_eq!(window.unread("juniper").messages, 3);
    window.pass(1);
    assert_eq!(window.unread("juniper").messages, 3);
    window.stage.click("general");
    window.stage.click("juniper");
    assert_eq!(window.unread("juniper").messages, 0);
}

fn a_message_is_edited_and_deleted_with_its_replies() {
    let mut window = Window::at("c/dm-linus");
    window.stage.hover("ada, 07:02");
    window.stage.click("More actions");
    window.stage.click("Edit message");
    window.stage.keys("cmd-a");
    window.stage.type_text("Gjerne.");
    window.stage.keys("enter");
    let edited = window.last("dm-linus");
    assert_eq!((edited.text.as_str(), edited.edited), ("Gjerne.", Some(NOW)));
    window.stage.hover("ada, 07:02");
    window.stage.click("More actions");
    window.stage.click("Delete message");
    window.stage.click("Delete");
    assert_eq!(window.last("dm-linus").author, "linus");
}

fn the_panel_hides_until_it_holds_something_else() {
    let mut window = Window::at("c/harbor/thread/m-harbor-starter");
    assert!(window.read(|app| app.panel_open()));
    put(&mut window.stage, &window.app.clone(), |app| app.show_panel(false));
    assert!(!window.read(|app| app.panel_open()));
    window.stage.click("Details for harbor");
    assert!(window.read(|app| app.panel_open() && app.details && app.panel_tab == "details"));
}

fn a_new_channel_is_made_and_opened() {
    let mut window = Window::at("c/general");
    window.stage.hover("Show or hide Channels");
    window.stage.click("Add to Channels");
    window.stage.type_text("harbor");
    window.stage.keys("enter");
    assert_eq!(window.page(), "c/general", "taken");
    window.stage.type_text("-2");
    window.stage.keys("enter");
    assert_eq!(window.page(), "c/harbor-2");
    window.stage.click("Set a topic");
    window.stage.type_text("Kaien");
    window.stage.keys("enter");
    let topic = window.read(|app| app.talks.channels.get("harbor-2").map(|one| one.topic.clone()));
    assert_eq!(topic.as_deref(), Some("Kaien"));
}

fn channels_are_put_in_order() {
    let mut window = Window::at("c/general");
    let from = window.stage.find("general").center();
    // Past the middle of the row it goes under.
    let to = window.stage.find("larkspur").center() + point(px(0.0), px(6.0));
    window.stage.drag(from, to);
    let order = |app: &Chat| {
        app.talks
            .plain(false)
            .iter()
            .map(|one| one.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(window.read(order), ["juniper", "larkspur", "general", "nightly-export"]);
    window.stage.click("general");
    window.stage.keys("alt-up");
    assert_eq!(window.read(order), ["juniper", "general", "larkspur", "nightly-export"]);
    window.stage.keys("alt-up");
    assert_eq!(window.read(order)[0], "general", "it keeps the focus");
}

fn a_call_is_joined_and_left() {
    let mut window = Window::at("c/on-call");
    window.stage.click("Start a call");
    assert_eq!(window.page(), "call");
    window.pass(4);
    assert_eq!(
        window.read(|app| app.live.call.as_ref().map(|call| call.joined.len())),
        Some(2)
    );
    window.stage.click("Leave");
    assert_eq!(window.page(), "c/on-call");
    assert_eq!(
        window.last("on-call").text,
        "Call ended after 1 min. With grace, linus."
    );
}

fn a_search_lands_on_its_message() {
    let mut window = Window::at("saved");
    window.stage.keys("g h");
    assert_eq!(window.page(), "c/harbor");
    window.stage.keys("/");
    window.stage.type_text("strict");
    window.stage.advance(Duration::from_secs(1));
    window.stage.keys("enter");
    assert_eq!(window.page(), "c/harbor/thread/m-harbor-starter");
}

fn main() {
    run(&[
        ("a message", a_message_is_sent_and_answered),
        ("a draft", a_draft_waits_in_its_own_place),
        ("a reply", a_reply_goes_to_the_channel_when_asked),
        (
            "marked unread",
            a_message_marked_unread_stays_so_until_the_conversation_is_left,
        ),
        ("an edit", a_message_is_edited_and_deleted_with_its_replies),
        ("the panel", the_panel_hides_until_it_holds_something_else),
        ("a new channel", a_new_channel_is_made_and_opened),
        ("the order", channels_are_put_in_order),
        ("a call", a_call_is_joined_and_left),
        ("a search", a_search_lands_on_its_message),
    ]);
}
