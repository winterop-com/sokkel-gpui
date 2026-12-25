//! What a person does, pressed and typed in a window.

use std::time::Duration;

use gpui::{Context, Entity, Window};
use models::Models;
use models::data::model::{DownloadState, LoadState, Message, ReplyState, RunnerStatus};
use sokkel_gpui::{now, set_now};
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

/// How far the clock moves at a time, in milliseconds.
const STEP: u64 = 50;

const SLOWDOWN: &str = "Explain why a bigger model writes slower than a small one.";

struct Room {
    stage: Stage,
    app: Entity<Models>,
}

impl Room {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Models>((1280.0, 900.0), false, false, NOW, path);
        stage.activate();
        stage.settle();
        Self { stage, app }
    }

    fn have<R>(&mut self, act: impl FnOnce(&mut Models, &mut Window, &mut Context<Models>) -> R) -> R {
        let app = self.app.clone();
        let done = self.stage.update(|window, cx| {
            app.update(cx, |app, cx| {
                cx.notify();
                act(app, window, cx)
            })
        });
        self.stage.settle();
        done
    }

    fn read<R>(&mut self, read: impl FnOnce(&Models) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    /// Lets time pass, the held clock moving with it.
    fn wait(&mut self, millis: u64) {
        for _ in 0..millis / STEP {
            self.stage.update(|_, cx| set_now(Some(now(cx) + STEP as i64), cx));
            self.stage.advance(Duration::from_millis(STEP));
        }
    }

    /// Lets time pass until something holds, for as long as an answer may take. The window is drawn
    /// once at the end.
    fn until(&mut self, what: &str, holds: impl Fn(&Models) -> bool) {
        let app = self.app.clone();
        let came = self.stage.update(|window, cx| {
            (0..2400).any(|_| {
                set_now(Some(now(cx) + STEP as i64), cx);
                app.update(cx, |app, cx| {
                    app.run(window, cx, |_| ());
                    cx.notify();
                    holds(app)
                })
            })
        });
        assert!(came, "never came to pass: {what}");
        self.stage.settle();
    }

    /// The last part of this name: what opened last lies over the rest.
    fn click_last(&mut self, name: &str) {
        let names = self.stage.names();
        let at = names.iter().rfind(|(one, _)| one == name);
        let at = at.unwrap_or_else(|| panic!("no {name} among {names:?}")).1.center();
        self.stage.press_at(at, 1);
    }
}

fn talk(app: &Models) -> &models::data::model::Conversation {
    let id = app.frame.path.get(1).expect("a conversation");
    app.engine.conversations.get(id).expect("the conversation")
}

fn last_state(app: &Models) -> ReplyState {
    match talk(app).messages.last() {
        Some(Message::Assistant(reply)) => reply.versions[reply.at].state,
        _ => panic!("the last message is no answer"),
    }
}

fn a_question_is_answered_as_it_streams() {
    let mut room = Room::at("chat");
    assert!(room.page().starts_with("chat/"), "a bare address opens the latest");
    let before = room.read(|app| talk(app).messages.len());
    room.have(|app, window, cx| {
        app.send(
            "What cron schedule runs send-digest every weekday at 06:30?",
            window,
            cx,
        )
    });
    assert_eq!(room.read(|app| talk(app).messages.len()), before + 2);
    room.until("the answer ends", |app| last_state(app) == ReplyState::Done);
    let live = room.read(|app| app.engine.live().is_empty());
    assert!(live, "nothing is written any more");
}

fn an_answer_is_stopped_and_asked_for_again() {
    let mut room = Room::at("chat");
    room.have(|app, window, cx| app.send(SLOWDOWN, window, cx));
    room.until("the first words", |app| {
        app.engine.live().iter().any(|(_, live)| !live.text.is_empty())
    });
    room.stage.click("Stop");
    room.wait(200);
    assert_eq!(room.read(last_state), ReplyState::Stopped);
    room.click_last("Regenerate");
    room.until("the second answer ends", |app| last_state(app) == ReplyState::Done);
    let versions = room.read(|app| match talk(app).messages.last() {
        Some(Message::Assistant(reply)) => reply.versions.len(),
        _ => 0,
    });
    assert_eq!(versions, 2);
}

fn a_draft_waits_in_its_conversation() {
    let mut room = Room::at("chat");
    let first = room.page();
    let composer = room.read(|app| app.chat.composer.clone());
    room.stage.update(|window, cx| {
        composer.update(cx, |composer, cx| composer.insert("half a thought", window, cx));
    });
    room.stage.settle();
    room.stage.click("New chat");
    assert_ne!(room.page(), first);
    let text = room.stage.update(|_, cx| composer.read(cx).text(cx));
    assert_eq!(text, "", "a new conversation starts empty");
    put(&mut room.stage, &room.app, |app| app.go(&first));
    room.stage.settle();
    let text = room.stage.update(|_, cx| composer.read(cx).text(cx));
    assert_eq!(text, "half a thought");
}

fn a_pull_lands_in_the_library() {
    let mut room = Room::at("discover");
    room.until("the sources answer", |app| app.engine.found().is_some());
    let before = room.read(|app| app.engine.models.rows().len());
    let names = room.stage.names();
    let pull = names
        .iter()
        .map(|(name, _)| name)
        .find(|name| name.starts_with("Pull "));
    let pull = pull.expect("a model to pull").clone();
    room.stage.click(&pull);
    room.until("the pull ends", |app| {
        app.engine
            .downloads
            .rows()
            .iter()
            .any(|pull| pull.state == DownloadState::Done)
    });
    assert_eq!(room.read(|app| app.engine.models.rows().len()), before + 1);
    put(&mut room.stage, &room.app, |app| app.go("downloads"));
    room.stage.click("Clear ended");
    assert!(room.read(|app| app.engine.downloads.rows().is_empty()));
}

fn deleting_a_model_asks_first() {
    let mut room = Room::at("library");
    room.stage.settle();
    let model = room.read(|app| app.engine.models.rows()[0].clone());
    put(&mut room.stage, &room.app, |app| {
        app.go(&format!("library/{}", model.id))
    });
    room.stage.click("Delete");
    assert!(room.read(|app| app.engine.model(&model.id).is_some()));
    room.click_last("Delete");
    assert!(room.read(|app| app.engine.model(&model.id).is_none()));
    assert_eq!(room.page(), "library");
}

fn the_runner_stops_and_starts() {
    let mut room = Room::at("runner");
    room.stage.click("Stop");
    room.until("the runner is down", |app| {
        app.engine.runner.status == RunnerStatus::Down
    });
    assert!(room.read(|app| app.engine.loaded.rows().is_empty()));
    room.stage.click("Start");
    room.until("the runner is up", |app| app.engine.runner.status == RunnerStatus::Up);
    room.stage.click("Load");
    room.until("a model is ready", |app| {
        app.engine.loaded.rows().iter().any(|one| one.state == LoadState::Ready)
    });
}

fn a_prompt_goes_to_every_model_chosen() {
    let mut room = Room::at("compare/new");
    let composer = room.read(|app| app.compare.clone());
    room.stage.update(|window, cx| {
        composer.update(cx, |composer, cx| composer.insert("Summarize this week.", window, cx));
    });
    room.stage.settle();
    room.stage.click("Run");
    assert!(room.page().starts_with("compare/"));
    room.until("every column ends", |app| app.engine.live().is_empty());
    let texts = room.read(|app| {
        let id = &app.frame.path[1];
        let shown = app.engine.comparisons.get(id).expect("the comparison");
        shown.columns.iter().filter(|column| !column.text.is_empty()).count()
    });
    assert_eq!(texts, 3);
}

fn a_long_conversation_draws_what_is_in_view() {
    let mut room = Room::at("chat");
    room.have(|app, _, _| {
        let id = app.frame.path[1].clone();
        let grow = |talk: &mut models::data::model::Conversation| {
            let once = talk.messages.clone();
            for round in 0..60 {
                talk.messages.extend(once.iter().cloned().map(|mut message| {
                    match &mut message {
                        Message::User(one) => one.id = format!("{}-{round}", one.id),
                        Message::Assistant(one) => one.id = format!("{}-{round}", one.id),
                    }
                    message
                }));
            }
        };
        app.engine.conversations.update(&id, grow).expect("the conversation");
    });
    room.have(|app, window, cx| app.send(SLOWDOWN, window, cx));
    room.until("the first words", |app| {
        app.engine.live().iter().any(|(_, live)| !live.text.is_empty())
    });
    let (messages, names) = (room.read(|app| talk(app).messages.len()), room.stage.names());
    let drawn = names.iter().filter(|(name, _)| name == "Regenerate").count();
    assert!(
        messages > 200 && drawn < 12,
        "{drawn} answers drawn of {messages} messages"
    );
}

fn main() {
    run(&[
        (
            "a question is answered as it streams",
            a_question_is_answered_as_it_streams,
        ),
        (
            "an answer is stopped and asked for again",
            an_answer_is_stopped_and_asked_for_again,
        ),
        ("a draft waits in its conversation", a_draft_waits_in_its_conversation),
        ("a pull lands in the library", a_pull_lands_in_the_library),
        ("deleting a model asks first", deleting_a_model_asks_first),
        ("the runner stops and starts", the_runner_stops_and_starts),
        (
            "a prompt goes to every model chosen",
            a_prompt_goes_to_every_model_chosen,
        ),
        (
            "a long conversation draws what is in view",
            a_long_conversation_draws_what_is_in_view,
        ),
    ]);
}
