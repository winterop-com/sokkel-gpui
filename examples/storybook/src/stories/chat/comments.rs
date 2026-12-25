//! What stands under a video or a post: its description, and what people say of it.

use gpui::{AnyView, App, Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    CommentComposer, CommentThread, ControlSize, IconButton, KindColor, MenuItem, MetaLine, PersonAvatar, Reaction,
    ShowMore, ThreadComment, col, icons, toggle_reaction,
};

use crate::{Story, page, still};

const LONG: &str = "Forty exports before noon, and one of them always waits for somebody to say yes. Grace shows what \
    the desk does between two tides: which runs start by themselves, which want a person, and why the dates are \
    what breaks.\n\nFilmed at the harbor in November, with the crane standing still for once.";

struct Talk {
    liked: bool,
    given: Vec<Reaction>,
    answers: Vec<SharedString>,
}

impl Talk {
    fn view(cx: &mut App) -> AnyView {
        let given = |id: &'static str, label: &'static str, count, mine| Reaction {
            id: id.into(),
            label: label.into(),
            count,
            mine,
        };
        cx.new(|_| Self {
            liked: true,
            given: vec![
                given("\u{2693}", "Anchor", 4, true),
                given("\u{1f44f}", "Clapping hands", 2, false),
            ],
            answers: Vec::new(),
        })
        .into()
    }

    fn comments(&self) -> Vec<ThreadComment> {
        let early = ThreadComment::new("early", "Linus", "Because the crane is quiet then.")
            .color(KindColor::Teal)
            .time("2 weeks ago")
            .creator(true)
            .likes(SharedString::from("88"));
        let answers = self.answers.iter().enumerate().map(|(nth, text)| {
            ThreadComment::new(format!("answer-{nth}"), "Ada", text.clone())
                .color(KindColor::Blue)
                .time("now")
        });
        vec![
            ThreadComment::new(
                "first",
                "Grace",
                "The part about the tide is what I send to everybody who asks why the export starts at 04:30.",
            )
            .color(KindColor::Violet)
            .time("3 weeks ago")
            .pinned(true)
            .likes(SharedString::from(if self.liked { "1.2K" } else { "1.1K" }))
            .liked(self.liked)
            .reactions(self.given.clone())
            .replies(std::iter::once(early).chain(answers)),
            ThreadComment::new("second", "Margaret", "More of the crane, please.")
                .color(KindColor::Pink)
                .time("4 days ago")
                .edited(true)
                .disliked(true),
        ]
    }
}

impl Render for Talk {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (liking, reacting, answering) = (cx.entity(), cx.entity(), cx.entity());
        let thread = CommentThread::new("comments", self.comments())
            .viewer("Ada", KindColor::Blue)
            .pinned_by("Tidevann Works")
            .on_like(move |id, _, cx| {
                if id == "first" {
                    liking.update(cx, |this, cx| {
                        this.liked = !this.liked;
                        cx.notify();
                    });
                }
            })
            .on_dislike(|_, _, _| {})
            .on_reply(move |_, text, _, cx| {
                answering.update(cx, |this, cx| {
                    this.answers.push(text.clone());
                    cx.notify();
                });
            })
            .on_reaction(move |_, emoji, name, _, cx| {
                reacting.update(cx, |this, cx| {
                    this.given = toggle_reaction(&this.given, emoji, name);
                    cx.notify();
                });
            })
            .menu(|_, _| vec![MenuItem::action("Report", |_, _, _| {}).into()]);
        page()
            .child(CommentComposer::new(
                "write",
                PersonAvatar::new("Ada").color(KindColor::Blue),
            ))
            .child(thread)
    }
}

fn described(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let facts = |line: MetaLine| line.item("48,213 views").item("Nov 12, 2026");
    page().child(
        col()
            .w_full()
            .gap(px(16.0))
            .child(
                ShowMore::new("well", LONG)
                    .well()
                    .head(facts(MetaLine::new().sm().strong())),
            )
            .child(
                ShowMore::new("plain", LONG)
                    .lines(1)
                    .head(facts(MetaLine::new()))
                    .action(IconButton::new("edit", icons::PENCIL, "Edit").size(ControlSize::Sm)),
            )
            .child(ShowMore::new("short", "Short enough to stand whole.").well()),
    )
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Comment thread", "Under a video", (560.0, 380.0), |_, cx| {
            Talk::view(cx)
        })
        .act("replies", |s| s.click("1 reply")),
        Story::new("Comment thread", "Answering", (560.0, 560.0), |_, cx| Talk::view(cx))
            .act("written", |s| {
                s.activate();
                s.click("Reply");
                s.type_text("So that is why.");
            })
            .act("sent", |s| {
                s.activate();
                s.click("Reply");
                s.type_text("So that is why.");
                s.keys("cmd-enter");
            })
            .light_only(),
        Story::new("Comment thread", "Phone", (390.0, 460.0), |_, cx| Talk::view(cx))
            .phone()
            .light_only(),
        Story::new("Show more", "Kinds", (520.0, 340.0), |_, cx| still(cx, described))
            .act("open", |s| s.click("Show more")),
    ]
}
