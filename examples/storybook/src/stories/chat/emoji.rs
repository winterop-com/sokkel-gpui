use gpui::{App, Modifiers, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{
    Align, Button, EmojiMemory, EmojiPicker, EmojiPickerPopover, Place, QUICK_REACTIONS, Reaction, ReactionBar,
    ReactionChips, ReactionPopover, Side, icons, popup_surface, toggle_reaction, tokens,
};

use crate::{Story, shelf, still};

fn remember(tone: usize, cx: &mut App) {
    let recent = ["\u{1F44D}", "\u{1F389}", "\u{1F680}", "\u{1F440}"].map(SharedString::from);
    cx.set_global(EmojiMemory {
        recent: recent.to_vec(),
        tone,
    });
}

fn reactions() -> Vec<Reaction> {
    [
        ("\u{1F44D}", "thumbs up", 1200, false),
        ("\u{1F389}", "party popper", 3, true),
        ("\u{1F44B}\u{1F3FD}", "waving hand", 1, false),
    ]
    .map(|(id, label, count, mine)| Reaction {
        id: id.into(),
        label: label.into(),
        count,
        mine,
    })
    .to_vec()
}

fn chips(window: &mut Window, cx: &mut App) -> ReactionChips {
    let given = window.use_keyed_state("given", cx, |_, _| reactions());
    let toggled = given.clone();
    let shown = given.read(cx).clone();
    ReactionChips::new("chips", shown)
        .on_toggle(move |id, _, cx| {
            toggled.update(cx, |given, cx| {
                *given = toggle_reaction(given, id, id);
                cx.notify();
            })
        })
        .on_react(move |picked, _, cx| {
            given.update(cx, |given, cx| {
                *given = toggle_reaction(given, &picked.emoji, &picked.name);
                cx.notify();
            })
        })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Emoji picker", "Picker", (368.0, 434.0), |_, cx| {
            remember(0, cx);
            still(cx, |window, cx| {
                popup_surface(&tokens(window, cx)).child(EmojiPicker::new("picker").auto_focus(false))
            })
        })
        .act("scrolled", |s| {
            s.scroll(
                point(px(180.0), px(250.0)),
                point(px(0.0), px(-1910.0)),
                Modifiers::default(),
            );
            s.hover("person walking");
        })
        .act("found", |s| {
            s.click("Search emoji");
            s.type_text("rocket");
        })
        .act("nothing", |s| {
            s.click("Search emoji");
            s.type_text("nightly");
        })
        .act("tones", |s| {
            s.click("Skin tone");
            s.keys("tab");
        })
        .act("walked", |s| {
            s.click("Search emoji");
            s.keys("down down right right down");
        })
        .act("tab_kept", |s| {
            s.click("Food and drink");
            s.keys("right right");
        }),
        Story::new("Emoji picker", "Popover", (420.0, 460.0), |_, cx| {
            remember(4, cx);
            still(cx, |_, _| {
                div().pt(px(376.0)).child(
                    EmojiPickerPopover::new(EmojiPicker::new("picker").on_select(|_, _, _| {})).trigger(
                        |picker, _, cx| {
                            Button::new("react", "Pick an emoji")
                                .outline()
                                .icon(icons::SMILE)
                                .menu(picker.is_open(cx))
                                .on_click(picker.toggles())
                        },
                    ),
                )
            })
        })
        .light_only()
        .act("open", |s| {
            s.click("Pick an emoji");
            s.click("People and body");
        }),
        Story::new("Reaction bar", "Bars", (560.0, 420.0), |_, cx| {
            remember(0, cx);
            still(cx, |window, cx| {
                let given = ["\u{1F44D}", "\u{1F389}"];
                sokkel_gpui::col()
                    .gap(px(20.0))
                    .pt(px(130.0))
                    .child(
                        shelf("Framed", window, cx)
                            .child(ReactionBar::new("framed").selected(given).on_react(|_, _, _| {})),
                    )
                    .child(
                        shelf("Small", window, cx).child(ReactionBar::new("small").small().unframed().selected(given)),
                    )
                    .child(
                        shelf("Narrow", window, cx).child(
                            div()
                                .w(px(200.0))
                                .child(ReactionBar::new("narrow").reactions(QUICK_REACTIONS).more(true)),
                        ),
                    )
                    .child(shelf("Chips", window, cx).child(chips(window, cx)))
                    .child(
                        shelf("Popover", window, cx).child(
                            ReactionPopover::new(ReactionBar::new("pop"))
                                .place(Place::new(Side::Top, Align::Start))
                                .trigger(|bar, _, cx| {
                                    Button::new("react", "React")
                                        .outline()
                                        .menu(bar.is_open(cx))
                                        .on_click(bar.toggles())
                                }),
                        ),
                    )
            })
        })
        .act("hover", |s| s.hover("clapping hands"))
        .act("keys", |s| {
            s.keys("tab right right right right right right right right right")
        })
        .act("popover", |s| s.click("React"))
        .act("more", |s| s.click("More reactions"))
        .act("add", |s| {
            s.click("Add a reaction");
            s.hover("party popper, 3");
        }),
    ]
}
