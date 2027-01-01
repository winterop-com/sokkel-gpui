//! A team's conversations: the list of them, one with its head, its messages and its thread.

use std::sync::Arc;

use gpui::{AnyElement, App, Entity, Image, ImageFormat, Pixels, SharedString, Window, point, prelude::*, px};
use sokkel_gpui::mentions::MentionPerson;
use sokkel_gpui::{
    Button, ChannelEntry, ChannelHeader, ChannelList, ChannelPlace, ChannelSection, ChatDay, ChatEdit, ChatFile,
    ChatMessage, ChatNewDivider, ChatPerson, ChatThread, ComposerState, ControlSize, Conversation, ConversationStart,
    DragData, IconButton, MarkdownView, MenuItem, MessageComposer, Moved, Presence, ProfileRow, PromptDialog, Reaction,
    ThreadView, col, icons, row,
};

use sokkel_gpui_media::{VideoPicture, VideoPlayer};

use super::composers::{pier, recording};
use crate::{Story, page, still};

const BRIDGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360" viewBox="0 0 640 360">
<rect width="640" height="360" fill="#bcd3dd"/><rect y="230" width="640" height="130" fill="#3d6478"/>
<path d="M0 220h640M90 220V90m460 130V90M90 90q230 170 460 0" stroke="#7a4a35" stroke-width="10" fill="none"/></svg>"##;

fn entries() -> Vec<ChannelEntry> {
    vec![
        ChannelEntry::channel("general", "general").unread(true),
        ChannelEntry::channel("juniper", "juniper").unread(true).mentions(2),
        ChannelEntry::channel("larkspur", "larkspur"),
        ChannelEntry::channel("nightly-export", "nightly-export")
            .unread(true)
            .muted(true),
        ChannelEntry::channel("long", "a-channel-whose-name-is-longer-than-the-list"),
    ]
}

fn moved(entries: &mut Vec<ChannelEntry>, to: &Moved) {
    let entry = entries.remove(to.from);
    entries.insert(to.to, entry);
}

fn list(window: &mut Window, cx: &mut App) -> ChannelList {
    let order = window.use_keyed_state("order", cx, |_, _| entries());
    let active = window.use_keyed_state("active", cx, |_, _| SharedString::from("harbor"));
    let starred = [
        ChannelEntry::channel("harbor", "harbor"),
        ChannelEntry::private("on-call", "on-call"),
    ];
    let people = [
        ChannelEntry::direct("grace", "Grace")
            .presence(Presence::Active)
            .unread(true)
            .mentions(1),
        ChannelEntry::direct("linus", "Linus").presence(Presence::Away),
    ];
    let channels = ChannelSection::new("channels", "Channels", order.read(cx).clone())
        .icon(icons::HASH)
        .on_add(|_, _| {})
        .on_move({
            let order: Entity<Vec<ChannelEntry>> = order.clone();
            move |to, _, cx| {
                order.update(cx, |entries, cx| {
                    moved(entries, to);
                    cx.notify();
                })
            }
        });
    ChannelList::new(
        "channels",
        [
            ChannelSection::new("starred", "Starred", starred).icon(icons::STAR),
            channels,
            ChannelSection::new("direct", "Direct messages", people).icon(icons::MESSAGES_SQUARE),
        ],
    )
    .title("Tidevann")
    .find()
    .places([
        ChannelPlace::new("threads", "Threads", icons::MESSAGES_SQUARE).count(3),
        ChannelPlace::new("saved", "Saved", icons::BOOKMARK),
    ])
    .active(Some(active.read(cx).clone()))
    .on_select(move |id, _, cx| {
        active.update(cx, |active, cx| {
            *active = id.clone();
            cx.notify();
        })
    })
}

fn listed(_: &mut Window, cx: &mut App) -> gpui::AnyView {
    still(cx, |window, cx| {
        row().size_full().items_stretch().child(list(window, cx))
    })
}

fn said(id: &'static str, author: &'static str, time: &'static str, text: &'static str) -> ChatMessage {
    let people = [
        MentionPerson::new("ada", "Ada Berg"),
        MentionPerson::new("linus", "Linus Dahl"),
    ];
    let body = MarkdownView::new("text", text).mentions(people.to_vec(), Some("ada".into()));
    ChatMessage::new(id, author, time, body)
        .on_author(|_, _, _| {})
        .on_react(|_, _, _| {})
        .on_reply(|_, _, _| {})
        .menu([MenuItem::action("Copy text", |_, _, _| {}).into()])
}

fn reactions() -> Vec<Reaction> {
    let one = |id: &'static str, label: &'static str, count, mine| Reaction {
        id: id.into(),
        label: label.into(),
        count,
        mine,
    };
    vec![
        one("\u{1F680}", "rocket: ada, linus", 2, true),
        one("\u{1F44D}", "thumbs up: linus", 1, false),
    ]
}

fn days() -> Vec<AnyElement> {
    let people = ["linus", "grace"].map(ChatPerson::new);
    let first = ChatDay::new("Yesterday").children([
        said("deploy", "grace", "09:00", "The deploy of **api 1.4.0** is done.")
            .reactions(reactions())
            .on_toggle(|_, _, _| {}),
        said(
            "bucket",
            "linus",
            "09:05",
            "`nightly-export` still writes to the old bucket.",
        )
        .thread(Some(ChatThread::new(4, people, "today at 07:30")), |_, _, _| {}),
        said("more", "linus", "09:06", "I will move it tomorrow.")
            .continued(true)
            .edited(Some("today at 08:00".into())),
    ]);
    let bridge = Arc::new(Image::from_bytes(ImageFormat::Svg, BRIDGE.as_bytes().to_vec()));
    let second = ChatDay::new("Today").child(ChatNewDivider::new()).child(
        said(
            "rows",
            "margaret",
            "08:30",
            "@ada is `12,50` a decimal comma? @linus may know.",
        )
        .highlighted(true)
        .files([
            ChatFile::new("csv", "orders-failed.csv").detail("CSV, 4 KB"),
            ChatFile::new("bridge", "bridge.svg").picture(Some(bridge.into())),
        ]),
    );
    vec![first.into_any_element(), second.into_any_element()]
}

fn header() -> ChannelHeader {
    let action = |id: &'static str, icon, label: &'static str| IconButton::new(id, icon, label).on_click(|_, _, _| {});
    ChannelHeader::new("header", "harbor")
        .topic(Some("Deploys, runs and incidents for harbor.".into()))
        .on_details(|_, _, _| {})
        .members(["ada", "grace", "linus", "margaret"].map(ChatPerson::new), 4)
        .on_members(|_, _, _| {})
        .action(action("star", icons::STAR, "Star"))
        .action(action("call", icons::PHONE, "Start a call"))
        .tabs(
            [
                ("messages", "Messages", Some(icons::MESSAGE_SQUARE)),
                ("files", "Files", Some(icons::FILE_TEXT)),
            ],
            "messages",
        )
        .on_tab(|_, _, _| {})
}

fn composer(window: &mut Window, cx: &mut App) -> MessageComposer {
    let state = window.use_keyed_state("composer", cx, ComposerState::new);
    MessageComposer::new(&state).placeholder("Message #harbor")
}

fn conversation(_: &mut Window, cx: &mut App) -> gpui::AnyView {
    still(cx, |window, cx| {
        let start = ConversationStart::new("harbor")
            .icon(icons::HASH)
            .words("Deploys, runs and incidents for harbor. Created Aug 20 at 10:00.")
            .action(Button::new("topic", "Edit the topic").outline().size(ControlSize::Sm));
        Conversation::new("harbor")
            .header(header())
            .typing(Some("grace is typing".into()))
            .composer(composer(window, cx))
            .child(start)
            .children(days())
    })
}

fn message(id: &'static str, dress: fn(ChatMessage) -> ChatMessage) -> gpui::Div {
    let text = "The worker is on 3 replicas again. Back to green.";
    col()
        .w_full()
        .pt(px(40.0))
        .child(dress(said(id, "linus", "09:48", text)))
}

fn thread(_: &mut Window, cx: &mut App) -> gpui::AnyView {
    still(cx, |window, cx| {
        let reply = |id, author, time, text| said(id, author, time, text);
        ThreadView::new(said(
            "parent",
            "ada",
            "07:00",
            "`nightly-export` failed at **validate** again.",
        ))
        .typing(Some("linus is typing".into()))
        .composer(composer(window, cx).placeholder("Reply"))
        .child(ChatDay::new("Today").children([
            reply("one", "grace", "07:10", "Same file as last week?"),
            reply("two", "linus", "07:20", "Yes. I can parse it with the locale."),
        ]))
    })
}

/// Files that play in the message, and ones that can be carried off.
fn played(_: &mut Window, cx: &mut App) -> gpui::AnyView {
    still(cx, |_, _| {
        let files = [
            ChatFile::new("note", "standup-note.m4a").audio(|_, _| recording("note", "standup-note.m4a").card()),
            ChatFile::new("walk", "pier-walk.mp4").video(|_, _| {
                VideoPlayer::new("video", VideoPicture::new("frame", pier()))
                    .title("pier-walk.mp4")
                    .position(4.0, 19.0)
                    .on_change(|_, _, _| {})
            }),
            ChatFile::new("dusk", "pier-at-dusk.svg")
                .picture(Some(pier().into()))
                .drag(DragData::new("file", "dusk", "pier-at-dusk.svg")),
            ChatFile::new("rows", "failed-rows.csv")
                .detail("CSV, 37 lines")
                .drag(DragData::new("file", "rows", "failed-rows.csv")),
        ];
        let text = "The walk along the pier, with what I said of it.";
        wide(
            px(640.0),
            [said("walk", "margaret", "08:30", text).files(files).into_any_element()],
        )
    })
}

fn wide(width: Pixels, children: impl IntoIterator<Item = AnyElement>) -> gpui::Div {
    page().child(col().w(width).gap(px(16.0)).children(children))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Chat message", "Files", (690.0, 700.0), played)
            .act("grip", |s| s.hover("Open the image full screen: pier-at-dusk.svg"))
            .act("lifted", |s| {
                let from = s.find("Drag failed-rows.csv").center();
                s.drag_and_hold(from, from + point(px(120.0), px(-60.0)));
            }),
        Story::new("Channel list", "List", (320.0, 560.0), listed)
            .act("channels", |s| s.click("Show or hide Channels"))
            .act("found", |s| {
                s.click("Show or hide Channels");
                s.click("Find a conversation");
                s.type_text("lar");
            }),
        Story::new("Conversation", "Channel", (820.0, 860.0), conversation).act("hover", |s| {
            s.hover("linus, 09:06");
        }),
        Story::new("Conversation", "Thread", (384.0, 480.0), thread).light_only(),
        Story::new("Chat message", "Editing", (640.0, 200.0), |_, cx| {
            still(cx, |_, _| {
                message("edited", |message| {
                    let text = "The worker is on 3 replicas again. Back to green.";
                    message.editing(Some(ChatEdit::new(text, |_, _, _| {}, |_, _| {})))
                })
            })
        }),
        Story::new("Profile row", "Rows", (560.0, 260.0), |_, cx| {
            still(cx, |_, _| {
                let write = Button::new("write", "Message").outline().size(ControlSize::Sm);
                wide(
                    px(464.0),
                    [
                        ProfileRow::new("linus", "Linus Dahl")
                            .presence(Presence::Away)
                            .detail(Some("Data engineer, juniper".into()))
                            .on_open(|_, _, _| {})
                            .actions(write)
                            .into_any_element(),
                        ProfileRow::new("grace", "Grace Holm")
                            .large()
                            .presence(Presence::Active)
                            .detail(Some("@grace, Platform lead".into()))
                            .into_any_element(),
                    ],
                )
            })
        }),
        Story::new("Prompt dialog", "Prompt", (640.0, 400.0), |_, cx| {
            still(cx, |_, _| {
                PromptDialog::new("prompt", "New channel", "Name")
                    .description("Everyone in Tidevann joins it.")
                    .help("Lower-case letters, digits and dashes.")
                    .placeholder("larkspur-launch")
                    .check(|name| name.contains(' ').then_some("Leave out the spaces."))
                    .submit_label("Create")
            })
        })
        .light_only()
        .act("refused", |s| s.type_text("two words")),
        Story::new("Prompt dialog", "Secret", (640.0, 400.0), |_, cx| {
            still(cx, |_, _| {
                PromptDialog::new("prompt", "Sign in to harbor", "Token")
                    .description("The worker asks for it once.")
                    .help("From the harbor's own settings.")
                    .secret()
                    .submit_label("Sign in")
            })
        })
        .light_only()
        .act("typed", |s| s.type_text("larkspur")),
        Story::new("Prompt dialog", "Destructive", (640.0, 400.0), |_, cx| {
            still(cx, |_, _| {
                PromptDialog::new("prompt", "Remove nightly-export", "Reason")
                    .description("Its runs and their logs are removed with it.")
                    .hint("ada, grace and linus see it in the log of the project, next to the name of the job")
                    .default_value("sync-inventory replaces it")
                    .submit_label("Remove job")
                    .destructive()
            })
        })
        .light_only(),
    ]
}
