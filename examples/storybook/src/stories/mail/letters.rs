use gpui::{AnyView, App, Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Badge, BadgeVariant, Button, ButtonVariant, Checkbox, DragData, IconButton, InputState, MessageLabel, MessageRow,
    MessageRowDensity, SearchField, SelectionBar, StarButton, Toolbar, col, icons, row, tokens,
};

use crate::{Story, page, still};

struct Mail {
    checked: Vec<&'static str>,
    starred: Vec<&'static str>,
    density: MessageRowDensity,
    highlight: &'static str,
}

const LETTERS: [(&str, &str, &str, &str, &str); 4] = [
    (
        "launch",
        "Grace, Linus, me",
        "Harbor launch checklist",
        "Linus is right about the cutover window. The plan for Saturday: stop the scheduler and run sync-inventory once by hand",
        "08:18",
    ),
    (
        "export",
        "Tidevann scheduler",
        "nightly-export failed at validate",
        "nightly-export failed in juniper at the validate step after 4m 12s. 37 rows were rejected.",
        "07:00",
    ),
    (
        "site",
        "Linus",
        "Photos from the harbor site visit",
        "Three photos from the visit: the quay at dawn, the lighthouse past the breakwater, and the islands from the office roof.",
        "Yesterday",
    ),
    (
        "digest",
        "Tidevann digest",
        "Your weekly digest",
        "12 runs succeeded, 2 failed, both nightly-export at validate",
        "Nov 16",
    ),
];

fn put(list: &mut Vec<&'static str>, id: &'static str, on: bool) {
    list.retain(|one| *one != id);
    if on {
        list.push(id);
    }
}

impl Render for Mail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let rows = LETTERS.map(|(id, from, subject, snippet, time)| {
            let labels = match id {
                "launch" => vec![MessageLabel::new("harbor").color(t.color("kind-blue"))],
                "export" => vec![
                    MessageLabel::new("alerts").color(t.color("kind-pink")),
                    MessageLabel::new("juniper").color(t.color("kind-green")),
                ],
                _ => Vec::new(),
            };
            MessageRow::new(id, from, subject, time)
                .snippet(snippet)
                .unread(matches!(id, "launch" | "export"))
                .starred(self.starred.contains(&id))
                .attachment(matches!(id, "launch" | "site"))
                .count(if id == "launch" { 4 } else { 1 })
                .labels(labels)
                .open(id == "site")
                .checked(self.checked.contains(&id))
                .density(self.density)
                .highlight(self.highlight)
                .drag(DragData::new("conversation", id, subject))
                .on_check(cx.listener(move |this, on: &bool, _, cx| {
                    put(&mut this.checked, id, *on);
                    cx.notify();
                }))
                .on_star(cx.listener(move |this, on: &bool, _, cx| {
                    put(&mut this.starred, id, *on);
                    cx.notify();
                }))
                .on_open(|_, _, _| {})
        });
        div()
            .size_full()
            .bg(t.color("background"))
            .child(col().w_full().children(rows))
    }
}

fn mail(density: MessageRowDensity, highlight: &'static str, checked: Vec<&'static str>, cx: &mut App) -> AnyView {
    cx.new(|_| Mail {
        checked,
        starred: vec!["launch"],
        density,
        highlight,
    })
    .into()
}

struct Stars(bool);

impl Render for Stars {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        page().child(
            row()
                .gap(px(12.0))
                .child(
                    StarButton::new("own", self.0).on_change(cx.listener(|this, on: &bool, _, cx| {
                        this.0 = *on;
                        cx.notify();
                    })),
                )
                .child(StarButton::new("on", true).words("Star the letter", "Unstar the letter"))
                .child(StarButton::new("framed", true).variant(ButtonVariant::Outline))
                .child(StarButton::new("still", false).words("Star the run", "Unstar the run")),
        )
    }
}

fn bars() -> impl IntoElement {
    let bar = |id: &'static str, count: usize| {
        let act = |id: &'static str, icon, label: &'static str| IconButton::new(id, icon, label).on_click(|_, _, _| {});
        SelectionBar::new(id, count)
            .on_clear(|_, _| {})
            .action(act("archive", icons::ARCHIVE, "Archive"))
            .action(act("delete", icons::TRASH_2, "Delete"))
    };
    col()
        .w_full()
        .gap(px(20.0))
        .child(bar("plain", 3))
        .child(bar("framed", 1).framed())
        .child(bar("small", 12).small())
        .child(
            bar("offer", 50).framed().offer(
                Button::new("all", SharedString::from("Select all 214"))
                    .link()
                    .on_click(|_, _, _| {}),
            ),
        )
}

/// The strip over a pane: a search, parts of the page's own, and what is at its end.
fn strip(query: &Entity<InputState>, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let label = |name: &'static str, hue: &str| Badge::new(name, name).variant(BadgeVariant::Outline).dot(t.color(hue));
    div().size_full().bg(t.color("background")).child(
        Toolbar::new("tools", [])
            .pane()
            .search(SearchField::new(query).shortcut(false))
            .child(Checkbox::new("every", "Select every conversation"))
            .child(label("harbor", "kind-blue"))
            .child(label("juniper", "kind-green"))
            .end("8 conversations"),
    )
}

pub fn stories() -> Vec<Story> {
    use MessageRowDensity::{Comfortable, Compact};
    vec![
        Story::new("MessageRow", "", (400.0, 400.0), |_, cx| {
            mail(Comfortable, "", vec!["export"], cx)
        })
        .act("hover", |stage| stage.hover("Your weekly digest"))
        .act("focus", |stage| {
            stage.activate();
            stage.keys("tab tab tab");
        })
        .act("carried", |stage| {
            let at = stage.find("Your weekly digest").center();
            stage.drag_and_hold(at, gpui::point(at.x + px(40.0), at.y - px(80.0)));
        }),
        Story::new("MessageRow", "found", (400.0, 400.0), |_, cx| {
            mail(Comfortable, "breakwater", vec![], cx)
        })
        .light_only(),
        Story::new("MessageRow", "compact", (860.0, 180.0), |_, cx| {
            mail(Compact, "", vec!["export"], cx)
        }),
        Story::new("MessageRow", "phone", (390.0, 460.0), |_, cx| {
            mail(Comfortable, "", vec!["export"], cx)
        })
        .phone()
        .light_only(),
        Story::new("StarButton", "", (220.0, 80.0), |_, cx| cx.new(|_| Stars(false)).into())
            .act("starred", |stage| stage.click("Add to favorites")),
        Story::new("SelectionBar", "", (560.0, 260.0), |_, cx| still(cx, |_, _| bars())),
        Story::new("Toolbar", "pane", (720.0, 80.0), |window, cx| {
            let query = cx.new(|cx| InputState::new(window, cx));
            still(cx, move |window, cx| strip(&query, window, cx))
        }),
        Story::new("Toolbar", "narrow", (380.0, 120.0), |window, cx| {
            let query = cx.new(|cx| InputState::new(window, cx));
            still(cx, move |window, cx| strip(&query, window, cx))
        })
        .light_only(),
    ]
}
