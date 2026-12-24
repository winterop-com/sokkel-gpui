//! An open conversation: its tools, its subject and labels, and its letters, the read ones folded.

use gpui::{App, Context, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    AttachmentFile, AttachmentList, Badge, BadgeVariant, Button, ControlSize, Dialog, DialogClose, DialogWidth,
    FilePreview, Icon, IconButton, ImageLightbox, LightboxImage, MarkdownView, Menu, PaneHeader, SplitSide, StarButton,
    Tokens, col, icons, row, scroll_area, shortcut_label, split_alone, tokens,
};

use crate::app::{Hand, Mail};
use crate::files::picture;
use crate::menus::{self, On};
use crate::model::{DraftMode, Folder, LABELS, Letter, ME, MailFile, Thread, name_of};
use crate::words::{Clock, counted, on_one_line};

const ANSWERS: [(DraftMode, Icon, &str); 3] = [
    (DraftMode::Reply, icons::REPLY, "r"),
    (DraftMode::All, icons::REPLY_ALL, "a"),
    (DraftMode::Forward, icons::FORWARD, "f"),
];

/// The tools over the open conversation, with a way back to the list where it is shown alone.
#[derive(IntoElement)]
struct Tools {
    folder: Folder,
    snooze: Menu,
    labels: Menu,
    hand: Hand,
}

impl RenderOnce for Tools {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let hand = &self.hand;
        let trashed = self.folder == Folder::Trash;
        let to = |folder: Folder| {
            hand.press(move |app, window, cx| {
                app.leave(window, cx, |app, ids, window, cx| app.move_to(ids, folder, window, cx));
            })
        };
        let kept = match self.folder {
            Folder::Inbox => IconButton::new("archive", icons::ARCHIVE, "Archive")
                .shortcut(shortcut_label("e", cx))
                .on_click(to(Folder::Archive)),
            folder => {
                let icon = match folder {
                    Folder::Trash => icons::ARCHIVE_RESTORE,
                    _ => icons::INBOX,
                };
                IconButton::new("restore", icon, "Move to the inbox").on_click(to(Folder::Inbox))
            }
        };
        let delete = IconButton::new(
            "delete",
            icons::TRASH_2,
            if trashed { "Delete forever" } else { "Delete" },
        )
        .shortcut(shortcut_label("#", cx))
        .destructive()
        .on_click(hand.press(move |app, window, cx| {
            app.leave(window, cx, |app, ids, window, cx| app.delete(ids, trashed, window, cx));
        }));
        let unread = IconButton::new("unread", icons::MAIL_OPEN, "Mark as unread")
            .shortcut(shortcut_label("shift-u", cx))
            .on_click(hand.press(|app, _, _| {
                let id = app.open_id().map(str::to_owned);
                app.open(None);
                app.set_unread(&Vec::from_iter(id), true);
            }));
        let mut head = PaneHeader::new();
        if split_alone(cx) == Some(SplitSide::Second) {
            head = head.start(
                Button::new("back", "Back")
                    .ghost()
                    .size(ControlSize::Sm)
                    .icon(icons::ARROW_LEFT)
                    .on_click(hand.press(|app, _, _| app.open(None))),
            );
        }
        let head = head
            .start(kept)
            .start(delete)
            .start(unread)
            .start(self.snooze)
            .start(self.labels);
        ANSWERS.into_iter().fold(head, |head, (mode, icon, key)| {
            head.action(
                IconButton::new(mode.title(), icon, mode.title())
                    .shortcut(shortcut_label(key, cx))
                    .on_click(hand.press(move |app, window, cx| app.compose_from(mode, window, cx))),
            )
        })
    }
}

/// The files of a letter: its pictures, each opening full screen among the others, then the rest,
/// with a look inside those that can be read. A file opens whole in a dialog when it can be read, and
/// in the system's app when it cannot.
fn files(files: &[MailFile], hand: &Hand) -> impl IntoElement + use<> {
    let photos: Vec<LightboxImage> = files
        .iter()
        .filter_map(|file| Some(LightboxImage::new(picture(file)?, file.name.clone())))
        .collect();
    let shown = files.iter().filter_map(|file| Some((file, picture(file)?))).enumerate();
    let shown = shown.map(|(at, (file, image))| {
        ImageLightbox::new(SharedString::from(file.id.clone()), image, file.name.clone())
            .images(photos.clone(), at)
            .width(px(160.0))
    });
    let shown: Vec<_> = shown.collect();
    let others: Vec<MailFile> = files.iter().filter(|file| picture(file).is_none()).cloned().collect();
    let rows = others.iter().map(|file| {
        AttachmentFile::new(file.id.clone(), file.name.clone())
            .detail(file.detail())
            .kind(file.kind())
    });
    let named = |others: &[MailFile], id: &SharedString| others.iter().find(|file| file.id == id.as_ref()).cloned();
    let list = (!others.is_empty()).then(|| {
        let (open, save) = (others.clone(), others.clone());
        AttachmentList::new("files", rows)
            .on_open(
                hand.hear(move |app, id: &SharedString, window, cx| match named(&open, id) {
                    Some(file) if file.read().is_some() => app.shown = Some(file),
                    Some(file) => app.open_file(&file, window, cx),
                    None => {}
                }),
            )
            .on_download(hand.hear(move |app, id: &SharedString, window, cx| {
                if let Some(file) = named(&save, id) {
                    app.save_file(&file, window, cx);
                }
            }))
    });
    let previews = others.iter().filter_map(|file| Some(preview(file)?.max_rows(6)));
    col()
        .w_full()
        .gap(px(12.0))
        .children((!shown.is_empty()).then(|| row().flex_wrap().items_start().gap(px(8.0)).children(shown)))
        .children(list)
        .children(previews.collect::<Vec<_>>())
}

fn preview(file: &MailFile) -> Option<FilePreview> {
    let id = SharedString::from(format!("preview-{}", file.id));
    Some(FilePreview::new(id, file.name.clone(), file.kind()).text(file.read()?.to_owned()))
}

/// A letter's file whole, in a dialog.
pub fn shown(app: &Mail, hand: &Hand) -> Option<Dialog> {
    let file = app.shown.as_ref()?;
    let save = hand.press(|app, window, cx| {
        if let Some(file) = app.shown.clone() {
            app.save_file(&file, window, cx);
        }
    });
    Some(
        Dialog::new("shown", file.name.clone())
            .width(DialogWidth::Xl)
            .action(
                Button::new("download", "Download")
                    .ghost()
                    .icon(icons::DOWNLOAD)
                    .on_click(save),
            )
            .on_close(hand.hear(|app, _: &DialogClose, _, _| app.shown = None))
            .children(preview(file)),
    )
}

fn letter(letter: &Letter, open: bool, last: bool, clock: &Clock, hand: &Hand) -> sokkel_gpui::Letter {
    let me = letter.from == ME;
    let names = letter.to.iter().chain(&letter.cc);
    let names = names.map(|address| if address == ME { "me" } else { name_of(address) }.to_owned());
    let id = letter.id.clone();
    let part = sokkel_gpui::Letter::new(
        SharedString::from(letter.id.clone()),
        if me { "Ada (me)" } else { name_of(&letter.from) }.to_owned(),
        clock.sent(letter.at),
    )
    .address(letter.from.clone())
    .to(names)
    .attached(!letter.files.is_empty())
    .snippet(on_one_line(&letter.body))
    .open(open)
    .on_open_change(hand.hear(move |app, open: &bool, _, _| {
        app.unfolded.retain(|one| *one != id);
        if *open {
            app.unfolded.push(id.clone());
        }
    }))
    .child(MarkdownView::new("body", letter.body.clone()))
    .children((!letter.files.is_empty()).then(|| files(&letter.files, hand)));
    if !last {
        return part;
    }
    let answers = ANSWERS.map(|(mode, icon, _)| {
        Button::new(mode.title(), mode.title())
            .outline()
            .size(ControlSize::Sm)
            .icon(icon)
            .on_click(hand.press(move |app, window, cx| app.compose_from(mode, window, cx)))
    });
    part.fixed().child(row().flex_wrap().gap(px(8.0)).children(answers))
}

/// The subject with its star, and what the conversation wears.
fn head(thread: &Thread, clock: &Clock, hand: &Hand, t: &Tokens, cx: &App) -> PaneHeader {
    let badge = |id: &'static str, words: String| Badge::new(id, words).variant(BadgeVariant::Outline);
    let worn = LABELS
        .iter()
        .filter(|(label, _)| thread.labels.iter().any(|one| one == label));
    let worn = worn.map(|(label, color)| badge(label, (*label).to_owned()).dot(t.color(color)));
    let until = thread.snoozed_until.filter(|_| thread.snoozed(clock.now));
    let badges = row()
        .flex_wrap()
        .gap(px(4.0))
        .children(worn)
        .child(badge("letters", counted(thread.letters.len(), "letter")))
        .children(until.map(|until| badge("until", format!("Snoozed until {}", clock.ahead(until)))))
        .children(
            thread
                .reply_due
                .as_ref()
                .map(|due| badge("writing", format!("{} is writing back", name_of(&due.from)))),
        );
    let id = thread.id.clone();
    let star = StarButton::new("star", thread.starred)
        .words("Star", "Remove the star")
        .shortcut(shortcut_label("s", cx))
        .on_change(hand.hear(move |app, on: &bool, _, _| app.set_starred(std::slice::from_ref(&id), *on)));
    PaneHeader::new()
        .large()
        .title(thread.subject.clone())
        .action(star)
        .child(badges)
}

pub fn draw(app: &Mail, hand: &Hand, window: &mut Window, cx: &mut Context<Mail>) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let clock = app.clock(cx);
    let thread = app.open_thread();
    let tools = thread.map(|thread| Tools {
        folder: thread.folder,
        snooze: menus::snooze("snooze", On::Open, thread.snoozed(clock.now), &clock, hand),
        labels: menus::labels("labels", app, On::Open, hand, &t, cx),
        hand: hand.clone(),
    });
    let body = thread.map(|thread| {
        let count = thread.letters.len();
        let letters = thread.letters.iter().enumerate().map(|(nth, one)| {
            let last = nth + 1 == count;
            letter(one, last || app.unfolded.contains(&one.id), last, &clock, hand)
        });
        let letters: Vec<_> = letters.collect();
        let head = head(thread, &clock, hand, &t, cx);
        // each conversation starts at its top
        scroll_area(
            SharedString::from(format!("letters-{}", thread.id)),
            window,
            cx,
            |area| area.child(head).children(letters),
        )
        .flex_1()
        .min_h_0()
    });
    col().size_full().id("reading").children(tools).children(body)
}
