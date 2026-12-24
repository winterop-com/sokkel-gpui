//! One note: the open notes as tabs over it, its name to rename in place, and its markdown beside
//! the page it makes.

use gpui::{Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, CodeCompletion, CodeEditor, CodeLanguage, CodeSize, CodeVariant, CompletionKind, ControlSize, DocumentTab,
    DocumentTabs, EditPreview, Icon, IconButton, InlineEdit, MarkdownFrontmatter, MarkdownNote, MarkdownScale,
    MarkdownView, Menu, MenuItem, PaneHeader, Segment, Segmented, col, icons, markdown_section, scroll_area,
    scroll_state, split_frontmatter,
};
use tidevann_shared::Demo as _;

use crate::app::{Hand, Notes};
use crate::backend::Asking;
use crate::model::{FontSize, Note, View};
use crate::vault::{Vault, note_icon};

/// A menu behind an icon.
fn icon_menu(id: &'static str, icon: Icon, label: &'static str, size: ControlSize, items: Vec<MenuItem>) -> Menu {
    Menu::new(id, items).align(Align::End).trigger(move |menu, _, cx| {
        IconButton::new(id, icon, label)
            .size(size)
            .menu(menu.is_open(cx))
            .on_click(menu.toggles())
    })
}

/// The open notes, the last opened, and a new one.
fn tabs(app: &Notes, note: &Note, hand: &Hand) -> DocumentTabs {
    let vault = app.vault();
    let prefs = &app.backend.prefs;
    let open = prefs.tabs.iter().filter_map(|id| vault.note(id)).map(|one| {
        let place = vault.path(one.folder.as_deref());
        let title = if place.is_empty() {
            one.title.clone()
        } else {
            format!("{place} / {}", one.title)
        };
        DocumentTab::new(one.id.clone(), one.title.clone())
            .icon(note_icon(one))
            .dirty(app.backend.draft(&one.id).is_some())
            .title(title)
    });
    let mut recent = vec![MenuItem::label("Recent")];
    let others = prefs.recent.iter().filter(|id| **id != note.id);
    recent.extend(others.filter_map(|id| vault.note(id)).map(|one| {
        let id = one.id.clone();
        let show = hand.press(move |app, _, _| app.open(&id, None));
        MenuItem::action(one.title.clone(), show).icon(note_icon(one)).into()
    }));
    if recent.len() == 1 {
        recent.push(
            MenuItem::action("No other note opened yet", |_, _, _| {})
                .disabled(true)
                .into(),
        );
    }
    let beside = note.folder.clone();
    let new = IconButton::new("new-tab", icons::FILE_PLUS, "New note")
        .size(ControlSize::Xs)
        .on_click(hand.press(move |app, window, cx| app.new_note(beside.clone(), window, cx)));
    let recent = icon_menu("recent", icons::HISTORY, "Recent notes", ControlSize::Xs, recent).min_width(px(256.0));
    DocumentTabs::new("open-notes", open.collect::<Vec<_>>())
        .active(Some(note.id.clone().into()))
        .on_active_change(hand.hear(|app, id: &SharedString, _, _| app.open(id, None)))
        .on_remove(hand.hear(|app, id: &SharedString, _, cx| app.close_tab(id, cx)))
        .end(recent)
        .end(new)
}

/// The note's name, how it shows, and what can be done with it.
fn header(app: &Notes, note: &Note, hand: &Hand) -> PaneHeader {
    let ask = |label: &'static str, icon, asking: Asking| {
        let act = hand.press(move |app, window, cx| app.ask(asking.clone(), window, cx));
        MenuItem::action(label, act).icon(icon)
    };
    let id = note.id.clone();
    let close = id.clone();
    let close = hand.press(move |app, _, cx| app.close_tab(&close, cx));
    let more = vec![
        ask("Rename", icons::PENCIL, Asking::RenameNote { id: id.clone() }).into(),
        ask("Move to", icons::FOLDER_INPUT, Asking::MoveNote { id: id.clone() }).into(),
        MenuItem::action("Close tab", close).icon(icons::FILE_TEXT).into(),
        MenuItem::Separator,
        ask("Delete", icons::TRASH_2, Asking::DeleteNote { id: id.clone() })
            .destructive()
            .into(),
    ];
    let (vault, renamed, viewed) = (app.vault().clone(), id.clone(), id.clone());
    let name = InlineEdit::text(SharedString::from(format!("name-{id}")), "Name", note.title.clone())
        .check(move |name: &SharedString| vault.title_refusal(&renamed, name))
        .on_save(hand.hear(move |app, name: &SharedString, window, cx| {
            // the name was checked as it was typed
            let _ = app.rename_note(&id, name, window, cx);
        }));
    let view = Segmented::new("view", "Show", View::ALL.map(|(_, label)| Segment::from(label)))
        .value(SharedString::from(app.backend.view(&note.id).label()))
        .on_change(hand.hear(move |app, to: &SharedString, _, _| {
            if let Some((view, _)) = View::ALL.into_iter().find(|(_, label)| to == label) {
                app.backend.set_view(&viewed, view);
            }
        }));
    PaneHeader::new()
        .title_element(name)
        .action(view)
        .action(icon_menu("more", icons::ELLIPSIS, "More", ControlSize::Sm, more).min_width(px(192.0)))
}

/// The names `[[` offers: every other note's, with where it is.
fn completions(vault: &Vault, note: &Note) -> Vec<CodeCompletion> {
    let others = vault.notes.iter().filter(|one| one.id != note.id);
    let named = others.map(|one| {
        CodeCompletion::new(one.title.clone())
            .kind(CompletionKind::Text)
            .detail(vault.place(one))
    });
    named.collect()
}

/// The page the note's markdown makes, its links and tags pressed to go where they lead.
fn page(app: &Notes, note: &Note, heading: Option<SharedString>, hand: &Hand) -> MarkdownView {
    let (known, held) = (app.vault().clone(), app.vault().clone());
    let from = note.id.clone();
    let frontmatter = if app.backend.prefs.properties {
        MarkdownFrontmatter::Show
    } else {
        MarkdownFrontmatter::Hide
    };
    MarkdownView::new(
        SharedString::from(format!("page-{}", note.id)),
        app.backend.body_of(&note.id),
    )
    .scale(MarkdownScale::Document)
    .frontmatter(frontmatter)
    .links(move |name| known.resolve(name).is_some())
    .embed(move |link| {
        let body = split_frontmatter(&held.resolve(&link.note)?.body).1;
        match &link.heading {
            Some(heading) => markdown_section(body, heading).map(Into::into),
            None => Some(body.to_owned().into()),
        }
    })
    .on_open(hand.hear(move |app, link: &MarkdownNote, window, cx| app.follow(link, Some(&from), window, cx)))
    .on_tag(hand.hear(|app, tag: &SharedString, _, _| app.go(&format!("tags/{tag}"))))
    .reveal(heading)
}

pub fn draw(
    app: &mut Notes,
    id: &str,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Notes>,
) -> impl IntoElement + use<> {
    let state = app.editor(id, window, cx);
    // a note opened at a heading goes there once
    let heading = app.heading.take();
    let vault = app.vault().clone();
    let Some(note) = vault.note(id) else { return col() };
    let prefs = &app.backend.prefs;
    let size = match prefs.font_size {
        FontSize::Sm => CodeSize::Sm,
        FontSize::Md => CodeSize::Md,
        FontSize::Lg => CodeSize::Lg,
    };
    let editor = CodeEditor::new(&state, format!("{} as markdown", note.title))
        .language(CodeLanguage::Markdown)
        .variant(CodeVariant::Pane)
        .links(completions(&vault, note))
        .wrap(prefs.wrap)
        .line_numbers(prefs.line_numbers)
        .size(size)
        .search(true)
        .placeholder("Write in markdown; [[ links to a note, # tags it");
    let scroll = SharedString::from(format!("read-{id}"));
    let page = page(app, note, heading, hand).scrolls(&scroll_state(scroll.clone(), window, cx));
    let read = scroll_area(scroll, window, cx, |area| area.child(div().p(px(16.0)).child(page)));
    let both = EditPreview::new("notes-split", editor, read.size_full())
        .pane()
        .flush_preview()
        .view(app.backend.view(id).panes());
    col()
        .size_full()
        .min_h_0()
        .child(tabs(app, note, hand))
        .child(header(app, note, hand))
        .child(div().flex_1().min_h_0().child(both))
}
