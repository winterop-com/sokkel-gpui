//! The app's pictures, without a window. Look at each before saving it.

use std::time::Duration;

use chat::Chat;
use chat::live::{Call, thread_place};
use tidevann_shared::shots::{Act, NOW, put, shot, take};

fn main() {
    let typing: Act<Chat> = |stage, app| {
        put(stage, app, |app| {
            app.live.set_typing("harbor", "grace", true);
            app.live.set_typing(&thread_place("m-harbor-starter"), "linus", true);
        });
        stage.click("Details for harbor");
        stage.click("Thread");
    };
    let hover: Act<Chat> = |stage, _| {
        stage.hover("linus, 04:30");
        stage.advance(Duration::from_millis(300));
    };
    let menu: Act<Chat> = |stage, _| {
        stage.hover("ada, 07:02");
        stage.click("More actions");
    };
    let mention: Act<Chat> = |stage, _| {
        stage.activate();
        stage.click("Message #larkspur");
        stage.type_text("The regions chart is mine. @ma");
    };
    let search: Act<Chat> = |stage, _| {
        stage.activate();
        stage.keys("/");
        stage.type_text("validate");
        stage.advance(Duration::from_secs(1));
    };
    let call: Act<Chat> = |stage, app| {
        put(stage, app, |app| {
            app.live.call = Some(Call {
                channel: "harbor".into(),
                started: NOW - 245_000,
                joined: ["grace", "linus", "margaret"].map(str::to_owned).into(),
                muted: ["ada", "margaret"].map(str::to_owned).into(),
                hands: ["linus".to_owned()].into(),
                speaking: Some("grace".into()),
            })
        });
    };
    let palette: Act<Chat> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
        stage.advance(Duration::from_secs(1));
    };
    let shots = vec![
        shot("harbor", "c/harbor"),
        shot("harbor_dark", "c/harbor/thread/m-harbor-starter").dark(),
        shot("thread", "c/harbor/thread/m-harbor-starter").act(typing),
        shot("details", "c/on-call").act(|stage, _| stage.click("Details for on-call")),
        shot("message", "c/juniper").act(hover),
        shot("direct", "c/dm-linus").dark().act(menu),
        shot("mention", "c/larkspur").act(mention),
        shot("files", "c/harbor/files"),
        shot("threads", "threads"),
        shot("saved_none", "saved"),
        shot("people", "people"),
        shot("profile", "people/linus"),
        shot("search", "c/general").act(search),
        shot("call", "call").dark().act(call),
        shot("new_channel", "c/general").act(|stage, app| {
            stage.activate();
            put(stage, app, |app| app.asked = Some(chat::Asked::NewChannel));
            stage.type_text("harbor");
        }),
        shot("palette", "c/general").act(palette),
        shot("settings", "settings/teammates"),
        shot("phone", "c/harbor").phone(),
        shot("phone_thread", "c/harbor/thread/m-harbor-starter").phone().dark(),
        shot("phone_menu", "c/harbor").phone().act(|stage, _| {
            stage.click("Open the navigation");
            stage.advance(Duration::from_secs(1));
        }),
    ];
    take::<Chat>(NOW, shots);
}
