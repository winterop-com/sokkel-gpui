//! A mailbox or a label: the list of its conversations with their search, filters and bulk actions,
//! beside the one that is open.

use gpui::{AnyElement, App, Context, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Button, Checkbox, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, DragData, Empty, FilterChip, IconButton,
    MessageLabel, MessageRow, MessageRowDensity, SearchField, SelectOption, SelectionBar, SplitNarrow, SplitPane,
    SplitSide, TextExt, TextRole, Tokens, Toolbar, col, icons, row, scroll_area, tokens,
};

use super::reading;
use crate::app::{Hand, Mail};
use crate::menus::{self, On};
use crate::model::{Draft, Folder, LABELS, ME, Mailbox, PEOPLE, Pane, State, Thread, View};
use crate::words::{Clock, counted, on_one_line, plain};

/// What a conversation drags as, onto a mailbox or a label in the rail.
pub const CONVERSATION: &str = "conversation";

fn empty_words(view: &View) -> (&'static str, &'static str) {
    match view {
        View::Mailbox(Mailbox::Inbox) => ("Nothing in the inbox", "New mail lands here."),
        View::Mailbox(Mailbox::Starred) => ("Nothing starred", "Star a conversation to keep it here."),
        View::Mailbox(Mailbox::Snoozed) => (
            "Nothing snoozed",
            "A snoozed conversation waits here until its time, then comes back to the inbox.",
        ),
        View::Mailbox(Mailbox::Sent) => ("Nothing sent", "Mail you send is kept here."),
        View::Mailbox(Mailbox::Drafts) => (
            "No drafts",
            "A letter you start and do not send is kept here until you finish it.",
        ),
        View::Mailbox(Mailbox::Archive) => (
            "Nothing archived",
            "Archived conversations leave the inbox and wait here.",
        ),
        View::Mailbox(Mailbox::Trash) => (
            "Trash is empty",
            "Deleted conversations wait here until you delete them for good.",
        ),
        View::Label(_) => (
            "Nothing with this label",
            "Drag a conversation onto the label in the rail to give it one.",
        ),
    }
}

/// The list's row of tools: its search, then its filters, or what the selection offers.
fn tools(
    app: &Mail,
    view: &View,
    count: usize,
    selected: &[String],
    hand: &Hand,
    t: &Tokens,
    cx: &mut Context<Mail>,
) -> Toolbar {
    let drafts = view.is(Mailbox::Drafts);
    let filtering = app.filters_in(view).any() || !app.query.read(cx).value().trim().is_empty();
    let all = count > 0 && selected.len() == count;
    let label = match selected.is_empty() {
        true => "Select every conversation",
        false => "Clear the selection",
    };
    let every = Checkbox::new("every", label)
        .checked(all)
        .indeterminate(!selected.is_empty() && !all)
        .disabled(count == 0)
        .on_change(hand.hear(|app, _: &bool, _, cx| {
            app.checked = match app.selected(cx).is_empty() {
                true => app.shown_ids(cx),
                false => Vec::new(),
            };
        }));
    let bar = Toolbar::new("tools", [])
        .pane()
        .search(
            SearchField::new(&app.query)
                .label("Search mail")
                .placeholder("Search mail"),
        )
        .child(every);
    if !selected.is_empty() {
        let clear = hand.act(|app, _, _| app.checked.clear());
        let actions = match drafts {
            true => vec![
                IconButton::new("discard", icons::TRASH_2, "Discard")
                    .destructive()
                    .on_click(hand.press(|app, window, cx| {
                        let ids = app.selected(cx);
                        app.discard(&ids, window, cx);
                    }))
                    .into_any_element(),
            ],
            false => bulk(app, view, selected, hand, t, cx),
        };
        return bar.child(actions.into_iter().fold(
            SelectionBar::new("selection", selected.len()).on_clear(clear),
            SelectionBar::action,
        ));
    }
    let words = match (filtering, drafts) {
        (true, _) => counted(count, "result"),
        (_, true) => counted(count, "draft"),
        _ => counted(count, "conversation"),
    };
    let end = row()
        .gap(px(4.0))
        .child(
            gpui::div()
                .text_role(t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .whitespace_nowrap()
                .child(words),
        )
        .children((view.is(Mailbox::Trash) && count > 0 && !filtering).then(|| {
            Button::new("empty-trash", "Empty trash")
                .ghost()
                .size(ControlSize::Sm)
                .on_click(hand.press(|app, _, _| app.emptying = true))
        }));
    bar.children((!drafts).then(|| chips(app, view, hand, t)).into_iter().flatten())
        .end(end)
}

fn chips(app: &Mail, view: &View, hand: &Hand, t: &Tokens) -> Vec<FilterChip> {
    let owned = |ids: &[SharedString]| ids.iter().map(ToString::to_string).collect::<Vec<_>>();
    let people = PEOPLE.iter().filter(|(address, _)| *address != ME);
    let from = FilterChip::new("from", "From")
        .options(people.map(|(address, name)| SelectOption::new(*address, *name)))
        .multiple()
        .selected(app.filters.from.clone())
        .on_select(hand.hear(move |app, ids: &[SharedString], _, _| app.filters.from = owned(ids)))
        .on_clear(hand.act(|app, _, _| app.filters.from.clear()));
    let label = matches!(view, View::Mailbox(_)).then(|| {
        FilterChip::new("label", "Label")
            .options(LABELS.map(|(label, color)| SelectOption::new(label, label).dot(t.color(color))))
            .multiple()
            .selected(app.filters.labels.clone())
            .on_select(hand.hear(move |app, ids: &[SharedString], _, _| app.filters.labels = owned(ids)))
            .on_clear(hand.act(|app, _, _| app.filters.labels.clear()))
    });
    let has = FilterChip::new("has", "Has")
        .options([SelectOption::new("files", "Attachments")])
        .selected(app.filters.attachments.then_some("files"))
        .on_select(hand.hear(|app, ids: &[SharedString], _, _| app.filters.attachments = !ids.is_empty()))
        .on_clear(hand.act(|app, _, _| app.filters.attachments = false));
    let state = State::ALL.iter().find(|(state, _)| Some(*state) == app.filters.state);
    let is = FilterChip::new("is", "Is")
        .options(State::ALL.map(|(_, name)| SelectOption::new(name, name)))
        .selected(state.map(|(_, name)| *name))
        .on_select(hand.hear(|app, ids: &[SharedString], _, _| {
            let state = State::ALL.iter().find(|(_, name)| ids.iter().any(|id| id == name));
            app.filters.state = state.map(|(state, _)| *state);
        }))
        .on_clear(hand.act(|app, _, _| app.filters.state = None));
    [from].into_iter().chain(label).chain([has, is]).collect()
}

/// What is offered for the ticked conversations.
fn bulk(app: &Mail, view: &View, selected: &[String], hand: &Hand, t: &Tokens, cx: &App) -> Vec<AnyElement> {
    let trash = view.is(Mailbox::Trash);
    let to = |folder: Folder| {
        hand.press(move |app, window, cx| {
            let ids = app.selected(cx);
            app.move_to(&ids, folder, window, cx);
            app.checked.clear();
        })
    };
    let kept = match trash || view.is(Mailbox::Archive) {
        true => IconButton::new("restore", icons::ARCHIVE_RESTORE, "Move to the inbox").on_click(to(Folder::Inbox)),
        false => IconButton::new("archive", icons::ARCHIVE, "Archive").on_click(to(Folder::Archive)),
    };
    let delete = IconButton::new(
        "delete",
        icons::TRASH_2,
        if trash { "Delete forever" } else { "Delete" },
    )
    .destructive()
    .on_click(hand.press(move |app, window, cx| {
        let ids = app.selected(cx);
        app.delete(&ids, trash, window, cx);
        app.checked.clear();
    }));
    let unread = app.chosen(selected).any(|thread| thread.unread);
    let mark = match unread {
        true => IconButton::new("read", icons::MAIL_CHECK, "Mark as read"),
        false => IconButton::new("unread", icons::MAIL_OPEN, "Mark as unread"),
    };
    let mark = mark.on_click(hand.press(move |app, _, cx| {
        let ids = app.selected(cx);
        app.set_unread(&ids, !unread);
    }));
    let sleeping = view.is(Mailbox::Snoozed);
    vec![
        kept.into_any_element(),
        delete.into_any_element(),
        mark.into_any_element(),
        menus::snooze("snooze", On::Selection, sleeping, &app.clock(cx), hand).into_any_element(),
        menus::labels("labels", app, On::Selection, hand, t, cx).into_any_element(),
    ]
}

fn density(app: &Mail) -> MessageRowDensity {
    match app.prefs.compact {
        true => MessageRowDensity::Compact,
        false => MessageRowDensity::Comfortable,
    }
}

fn draft_row(app: &Mail, draft: &Draft, clock: &Clock, query: &SharedString, on: bool, hand: &Hand) -> MessageRow {
    let to = match draft.to.is_empty() {
        true => "No recipients yet".to_owned(),
        false => format!("To: {}", draft.party()),
    };
    let subject = match draft.subject.trim() {
        "" => "(no subject)".to_owned(),
        _ => draft.subject.clone(),
    };
    let (id, opened) = (draft.id.clone(), draft.id.clone());
    MessageRow::new(
        SharedString::from(draft.id.clone()),
        to,
        subject,
        clock.listed(draft.at),
    )
    .snippet(on_one_line(&draft.body))
    .density(density(app))
    .attachment(!draft.files.is_empty())
    .checked(on)
    .highlight(query.clone())
    .on_check(hand.hear(move |app, on: &bool, _, _| app.check(&id, *on)))
    .on_open(hand.press(move |app, window, cx| {
        if let Some(draft) = app.post.drafts.get(&opened).cloned() {
            app.open_draft(draft, window, cx);
        }
    }))
}

fn thread_row(
    app: &Mail,
    view: &View,
    thread: &Thread,
    clock: &Clock,
    query: &SharedString,
    selected: &[String],
    hand: &Hand,
    t: &Tokens,
) -> MessageRow {
    let time = match thread.snoozed_until.filter(|_| view.is(Mailbox::Snoozed)) {
        Some(until) => clock.ahead(until),
        None => clock.listed(thread.at),
    };
    let worn = LABELS.iter().filter(|(label, _)| {
        let own = matches!(view, View::Label(own) if own == label);
        !own && thread.labels.iter().any(|one| one == label)
    });
    let on = selected.contains(&thread.id);
    let carried = match on && selected.len() > 1 {
        true => counted(selected.len(), "conversation"),
        false => thread.subject.clone(),
    };
    let mut drag = DragData::new(CONVERSATION, thread.id.clone(), carried).icon(icons::MAIL);
    if on {
        drag = drag.ids(selected.to_vec());
    }
    let [check, star, open] = [(); 3].map(|()| thread.id.clone());
    MessageRow::new(
        SharedString::from(thread.id.clone()),
        thread.party(view.is(Mailbox::Sent)),
        thread.subject.clone(),
        time,
    )
    .snippet(plain(&thread.last().body))
    .density(density(app))
    .unread(thread.unread)
    .starred(thread.starred)
    .attachment(thread.letters.iter().any(|letter| !letter.files.is_empty()))
    .count(thread.letters.len())
    .labels(worn.map(|(label, color)| MessageLabel::new(*label).color(t.color(color))))
    .open(app.open_id() == Some(&thread.id))
    .checked(on)
    .highlight(query.clone())
    .drag(drag)
    .on_check(hand.hear(move |app, on: &bool, _, _| app.check(&check, *on)))
    .on_star(hand.hear(move |app, on: &bool, _, _| app.set_starred(std::slice::from_ref(&star), *on)))
    .on_open(hand.press(move |app, _, _| app.open(Some(&open))))
}

fn list(
    app: &Mail,
    view: &View,
    selected: &[String],
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Mail>,
) -> AnyElement {
    let t = tokens(window, cx);
    let clock = app.clock(cx);
    let query = app.query.read(cx).value();
    let rows: Vec<MessageRow> = match view.is(Mailbox::Drafts) {
        true => {
            let drafts = app.drafts(cx).into_iter();
            drafts
                .map(|draft| draft_row(app, draft, &clock, &query, selected.contains(&draft.id), hand))
                .collect()
        }
        false => {
            let threads = app.listed(view, cx).into_iter();
            threads
                .map(|thread| thread_row(app, view, thread, &clock, &query, selected, hand, &t))
                .collect()
        }
    };
    let bar = tools(app, view, rows.len(), selected, hand, &t, cx);
    let content = if rows.is_empty() {
        let filtering = app.filters_in(view).any() || !query.trim().is_empty();
        let (icon, (title, text)) = match filtering {
            true => (
                icons::SEARCH_X,
                ("No mail matches", "Nothing here matches the search and the filters."),
            ),
            false => (icons::INBOX, empty_words(view)),
        };
        let empty = Empty::new("empty", title).icon(icon).description(text);
        col().flex_1().min_h_0().child(empty).into_any_element()
    } else {
        // another view starts at its top
        scroll_area(SharedString::from(view.path(None)), window, cx, |area| {
            area.children(rows)
        })
        .flex_1()
        .min_h_0()
        .into_any_element()
    };
    col().size_full().child(bar).child(content).into_any_element()
}

pub fn draw(
    app: &mut Mail,
    view: &View,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Mail>,
) -> impl IntoElement + use<> {
    let selected = app.selected(cx);
    let list = list(app, view, &selected, hand, window, cx);
    let open = app.open_thread().is_some();
    let reading = match open {
        true => reading::draw(app, hand, window, cx).into_any_element(),
        false => {
            let (title, words) = match selected.len() {
                0 => {
                    let place = match view {
                        View::Label(label) => format!("the {label} label"),
                        View::Mailbox(mailbox) => mailbox.name().to_owned(),
                    };
                    (
                        "No conversation open".to_owned(),
                        format!("Pick a conversation from {place} to read it here."),
                    )
                }
                count => (
                    format!("{} selected", counted(count, "conversation")),
                    "The actions over the list work on all of them at once.".to_owned(),
                ),
            };
            Empty::new("unread", title)
                .icon(icons::MAIL_OPEN)
                .description(words)
                .into_any_element()
        }
    };
    let side = if open { SplitSide::Second } else { SplitSide::First };
    let pane = app.prefs.pane;
    let (id, start) = match pane {
        Pane::Below => ("below", 0.45),
        _ => ("right", 0.38),
    };
    let split = SplitPane::new(id, list, reading)
        .default_share(start)
        .limits(0.25, 0.7)
        .share(*app.share())
        .on_share_change(hand.hear(|app, share: &f32, _, _| *app.share() = Some(*share)))
        .narrow(SplitNarrow::Only(side))
        .narrow_below(px(720.0))
        .only((pane == Pane::Off).then_some(side));
    if pane == Pane::Below { split.down() } else { split }
}

/// The question before the trash is emptied.
pub fn emptying(app: &Mail, hand: &Hand, cx: &App) -> Option<ConfirmDialog> {
    let count = app.shown_ids(cx).len();
    app.emptying.then(|| {
        let empty = hand.press(|app, window, cx| {
            let ids = app.shown_ids(cx);
            app.destroy(&ids, window, cx);
            app.emptying = false;
            app.open(None);
        });
        ConfirmDialog::new(
            "empty-trash",
            "Empty the trash?",
            DialogConfirm::new("Empty trash", empty).destructive(),
        )
        .detail(format!("{} will be deleted for good.", counted(count, "conversation")))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.emptying = false))
    })
}
