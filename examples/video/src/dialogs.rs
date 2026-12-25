//! What any page opens for a video: Save to and Share.

use gpui::{AnyElement, Context, Entity, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    CheckboxField, ControlSize, CopyButton, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded as _, InputState,
    QuickAdd, TextField, col, now, row,
};

use crate::app::{Hand, VideoSite, say};
use crate::catalog::Video;
use crate::format::{clock_of, plural};

/// Where the site would stand, which its links are written with.
pub const SITE: &str = "https://tidevann.example.org/video/#";

/// The video Share is open for, and the second it may start at.
#[derive(Clone, Copy, PartialEq)]
pub struct Sharing {
    video: &'static Video,
    at: Option<f64>,
    from_here: bool,
}

impl PartialEq for Video {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Sharing {
    pub fn of(video: &'static Video, at: Option<f64>) -> Self {
        Self {
            video,
            at: at.filter(|at| *at >= 1.0),
            from_here: false,
        }
    }

    fn link(&self) -> String {
        let link = format!("{SITE}/watch/{}", self.video.id);
        match self.at.filter(|_| self.from_here) {
            Some(at) => format!("{link}/at/{}", at.floor()),
            None => link,
        }
    }
}

pub fn draw(app: &VideoSite, hand: &Hand, window: &mut Window, cx: &mut Context<VideoSite>) -> Option<AnyElement> {
    if let Some(video) = app.saving {
        return Some(save(app, video, hand).into_any_element());
    }
    let sharing = app.sharing?;
    Some(share(sharing, hand, window, cx).into_any_element())
}

fn save(app: &VideoSite, video: &'static Video, hand: &Hand) -> impl IntoElement + use<> {
    let lists = app.keeps.lists_by(|list| list.created).into_iter().map(|list| {
        let id = list.id.clone();
        CheckboxField::new(list.id.clone(), list.name.clone())
            .description(plural(list.videos.len(), "video"))
            .checked(list.holds(video))
            .on_change(hand.hear(move |app, on: &bool, window, cx| app.put_in(&id, video, *on, window, cx)))
    });
    let lists: Vec<_> = lists.collect();
    let add = new_list(app, &app.list_name, hand, move |app, name, window, cx| {
        if let Some(list) = app.keeps.new_list(name, Some(video), now(cx)) {
            say(format!("Saved to {}", list.name), window, cx);
        }
    });
    let close = hand.press(|app, _, _| app.saving = None);
    Dialog::new("save", "Save to")
        .description(video.title)
        .width(DialogWidth::Sm)
        .confirm(DialogConfirm::new("Done", close))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.saving = None))
        .child(
            col()
                .w_full()
                .gap(px(8.0))
                .child(col().w_full().gap(px(4.0)).children(lists))
                .child(add),
        )
}

/// The field that makes a playlist, which refuses a name there is.
pub fn new_list(
    app: &VideoSite,
    name: &Entity<InputState>,
    hand: &Hand,
    make: impl Fn(&mut VideoSite, &str, &mut Window, &mut Context<VideoSite>) + 'static,
) -> QuickAdd {
    let taken = app.keeps.list_names();
    QuickAdd::new(name)
        .placeholder("New playlist")
        .check(move |name| {
            let known = taken.iter().any(|one| one == name);
            known.then_some("There is a playlist with that name.")
        })
        .on_add(hand.hear(move |app, name: &SharedString, window, cx| make(app, name, window, cx)))
}

fn share(sharing: Sharing, hand: &Hand, window: &mut Window, cx: &mut Context<VideoSite>) -> impl IntoElement + use<> {
    let link = sharing.link();
    let shown = window.use_keyed_state("share-link", cx, InputState::new);
    if shown.read(cx).value() != link {
        shown.update(cx, |shown, cx| shown.set_value(link.clone(), window, cx));
    }
    let from_here = sharing.at.map(|at| {
        CheckboxField::new("from-here", format!("Start at {}", clock_of(at)))
            .checked(sharing.from_here)
            .on_change(hand.hear(|app, on: &bool, _, _| {
                if let Some(sharing) = &mut app.sharing {
                    sharing.from_here = *on;
                }
            }))
    });
    let copied = link.clone();
    let copy = hand.press(move |app, window, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copied.clone()));
        app.sharing = None;
        say("Link copied", window, cx);
    });
    let field = TextField::new(&shown, "Link").hide_label().read_only(true);
    Dialog::new("share", "Share")
        .description(sharing.video.title)
        .width(DialogWidth::Sm)
        .confirm(DialogConfirm::new("Copy link", copy))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.sharing = None))
        .child(
            col()
                .w_full()
                .gap(px(8.0))
                .child(
                    row()
                        .w_full()
                        .gap(px(8.0))
                        .child(gpui::div().flex_1().min_w_0().child(field))
                        .child(CopyButton::new("copy", link).size(ControlSize::Md)),
                )
                .children(from_here),
        )
}
