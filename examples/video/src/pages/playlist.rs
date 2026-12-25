//! One playlist, or Watch later: played in order or shuffled, renamed, put in order by dragging or
//! from its videos' menus, or deleted.

use gpui::{AnyElement, Context, Div, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, Empty, InlineEdit, MenuItem, Moved, PageHeader,
    Sorting, col, icons, now, row,
};
use tidevann_shared::Demo as _;

use crate::app::{Hand, VideoSite, say};
use crate::catalog::{Video, seed_of};
use crate::data::Playlist;
use crate::format::plural;
use crate::parts::{Stands, page, removes};

/// The videos in an order that is another about every second, as the web shuffles them.
fn shuffled(mut videos: Vec<&'static Video>, now: i64) -> Vec<&'static Video> {
    videos.sort_by_key(|video| seed_of(&format!("{}{}", video.id, now >> 10)) % 101);
    videos
}

impl VideoSite {
    fn put_in_order(&mut self, id: &str, from: usize, to: usize, cx: &Context<Self>) {
        self.keeps.change_list(id, now(cx), |list| {
            if from < list.videos.len() && to < list.videos.len() {
                let video = list.videos.remove(from);
                list.videos.insert(to, video);
            }
        });
    }
}

pub fn draw(app: &VideoSite, list: &Playlist, hand: &Hand, window: &mut Window, cx: &mut Context<VideoSite>) -> Div {
    let videos = list.shown();
    let page = page().child(header(list, &videos, hand));
    if videos.is_empty() {
        let find = Button::new("find", "Find videos")
            .size(ControlSize::Sm)
            .outline()
            .on_click(hand.press(|app, _, _| app.go("")));
        let says = format!("Save a video to {} from its menu or from Save on its page.", list.name);
        return page.child(Empty::new("nothing", "Nothing here yet").description(says).action(find));
    }
    page.child(sorted(app, list, &videos, hand, window, cx))
}

fn header(list: &Playlist, videos: &[&'static Video], hand: &Hand) -> PageHeader {
    let id = SharedString::from(list.id.clone());
    let play = Button::new("play", "Play all")
        .size(ControlSize::Sm)
        .icon(icons::PLAY)
        .disabled(videos.is_empty())
        .on_click(hand.press({
            let (id, first) = (id.clone(), videos.first().copied());
            move |app, _, _| {
                if let Some(first) = first {
                    app.watch(first, Some(&id));
                }
            }
        }));
    let shuffle = Button::new("shuffle", "Shuffle")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::SHUFFLE)
        .disabled(videos.len() < 2)
        .on_click(hand.press({
            let (id, videos) = (id.clone(), videos.to_vec());
            move |app, _, cx| {
                let order = shuffled(videos.clone(), now(cx));
                let ids = order.iter().map(|video| video.id.to_owned()).collect();
                app.keeps.change_list(&id, now(cx), |list| list.videos = ids);
                if let Some(first) = order.first() {
                    app.watch(first, Some(&id));
                }
            }
        }));
    let header = PageHeader::new("header", list.name.clone())
        .count(plural(videos.len(), "video"))
        .action(play)
        .action(shuffle);
    if list.is_later() {
        return header.description("Videos you saved to watch later.");
    }
    let delete = Button::new("delete", "Delete")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::TRASH_2)
        .on_click(hand.press(|app, _, _| app.open.deleting = true));
    let renamed = id.clone();
    let name = InlineEdit::text(
        SharedString::from(format!("name-{id}")),
        "Playlist name",
        list.name.clone(),
    )
    .title()
    .check(|name: &SharedString| name.trim().is_empty().then_some("A playlist needs a name."))
    .on_save(hand.hear(move |app, name: &SharedString, _, cx| {
        let name = name.trim().to_owned();
        app.keeps.change_list(&renamed, now(cx), |list| list.name = name);
    }));
    let says = InlineEdit::text(
        SharedString::from(format!("says-{id}")),
        "Description",
        list.description.clone(),
    )
    .placeholder("Add a description")
    .on_save(hand.hear(move |app, says: &SharedString, _, cx| {
        let says = says.trim().to_owned();
        app.keeps.change_list(&id, now(cx), |list| list.description = says);
    }));
    header.title_element(name).description_element(says).action(delete)
}

/// The videos in their order, each with a grip to put it elsewhere.
fn sorted(
    app: &VideoSite,
    list: &Playlist,
    videos: &[&'static Video],
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<VideoSite>,
) -> AnyElement {
    let id = SharedString::from(list.id.clone());
    let names = videos.iter().map(|video| (video.id.into(), video.title.into()));
    let of = id.clone();
    let moves = hand.hear(move |app, moved: &Moved, _, cx| app.put_in_order(&of, moved.from, moved.to, cx));
    let sorting = Sorting::new("videos", names, window, cx).on_move(moves);
    let mut lines = Vec::new();
    for at in sorting.order(cx) {
        let video = videos[at];
        let step = |label: &'static str, icon, to: Option<usize>| -> MenuItem {
            let id = id.clone();
            let go = hand.press(move |app, _, cx| {
                if let Some(to) = to {
                    app.put_in_order(&id, at, to, cx);
                }
            });
            MenuItem::action(label, go).icon(icon).disabled(to.is_none()).into()
        };
        let (of, name) = (id.clone(), list.name.clone());
        let remove = removes(format!("Remove from {name}"), hand, move |app, window, cx| {
            app.keeps.put_in(&of, video, false, now(cx));
            say(format!("Removed from {name}"), window, cx);
        });
        let more = vec![
            step("Move up", icons::ARROW_UP, at.checked_sub(1)),
            step(
                "Move down",
                icons::ARROW_DOWN,
                Some(at + 1).filter(|to| *to < videos.len()),
            ),
            remove.into(),
        ];
        let stands = Stands {
            beside: true,
            list: Some(&list.id),
            more,
            ..Stands::default()
        };
        let line = row()
            .w_full()
            .items_start()
            .gap(px(8.0))
            .when(sorting.moving(at, cx), |line| line.opacity(0.5))
            .child(sorting.grip(at, window, cx))
            .child(div().min_w_0().flex_1().child(app.card(video, stands, hand)));
        lines.push(sorting.item(at, line));
    }
    let lines = col().w_full().gap(px(12.0)).children(lines);
    sorting.area(lines, cx).into_any_element()
}

/// The question before a playlist is deleted.
pub fn question(list: &Playlist, hand: &Hand) -> impl IntoElement + use<> {
    let id = list.id.clone();
    let delete = hand.press(move |app, window, cx| {
        app.delete_list(&id, window, cx);
        app.go("playlists");
    });
    ConfirmDialog::new(
        "delete-list",
        format!("Delete {}?", list.name),
        DialogConfirm::new("Delete playlist", delete).destructive(),
    )
    .detail("The playlist goes; the videos in it stay on the site.")
    .on_close(hand.hear(|app, _: &DialogClose, _, _| app.open.deleting = false))
}
