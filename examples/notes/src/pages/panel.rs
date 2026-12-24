//! Beside a note: what links to it, where it is named without a link, what it links to, its tags,
//! its properties and its outline.

use std::collections::HashSet;

use gpui::{AnyElement, App, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ContentsEntry, ControlSize, DescriptionList, Fact, Item, MarkdownNote, MarkdownView, PaneTab, PanelSection,
    SidePanel, TableOfContents, TermWidth, TextExt, TextRole, col, frontmatter_properties, icons, markdown_headings,
    row, split_frontmatter, tokens,
};

use crate::app::{Hand, Notes};
use crate::model::Note;
use crate::vault::{Mention, Vault, note_icon, unlinked_mentions};

/// The deepest heading the outline lists.
const OUTLINE: u8 = 4;

/// Said where a part of the panel has nothing to list.
#[derive(IntoElement)]
struct Quiet(&'static str);

impl RenderOnce for Quiet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        div()
            .text_role(&t, TextRole::Sm)
            .text_color(t.color("muted-foreground"))
            .child(self.0)
    }
}

/// Rows one under another, or what is said without any.
fn rows(rows: Vec<Item>, none: &'static str) -> AnyElement {
    if rows.is_empty() {
        return Quiet(none).into_any_element();
    }
    col().children(rows).into_any_element()
}

fn row_of(kind: &str, note: &Note, hand: &Hand) -> Item {
    let id = note.id.clone();
    Item::new(SharedString::from(format!("{kind}-{id}")), note.title.clone())
        .small()
        .icon(note_icon(note))
        .on_click(hand.press(move |app, _, _| app.open(&id, None)))
}

/// A note's line about this one, drawn as markdown with the words marked.
fn line(id: &str, line: &str, mark: &str) -> MarkdownView {
    MarkdownView::new(SharedString::from(format!("line-{id}")), line.to_owned())
        .inline(TextRole::Xs, "muted-foreground")
        .live(false)
        .highlight(mark.to_owned())
}

impl Notes {
    /// Turns the first place another note names this one into a link to it.
    fn link_mention(&mut self, title: &str, mention: &Mention, window: &mut Window, cx: &mut Context<Self>) {
        let now = sokkel_gpui::now(cx);
        let linked = self.backend.rewrite(
            &mention.from,
            |body| {
                let written = &body[mention.at.clone()];
                let link = if written == title {
                    format!("[[{title}]]")
                } else {
                    format!("[[{title}|{written}]]")
                };
                let mut body = body.to_owned();
                body.replace_range(mention.at.clone(), &link);
                body
            },
            now,
        );
        if let Err(why) = linked {
            self.refuse("Not linked", why, window, cx);
        }
    }
}

fn links(vault: &Vault, note: &Note, hand: &Hand) -> AnyElement {
    let linked = vault.backlinks(&note.id).iter().filter_map(|back| {
        let mark = back.link.label.as_ref().unwrap_or(&back.link.target);
        let from = vault.note(&back.from)?;
        Some(row_of("linked", from, hand).description_element(line(&from.id, &back.line, mark)))
    });
    let linked: Vec<Item> = linked.collect();

    let named = unlinked_mentions(vault, note).into_iter().filter_map(|mention| {
        let from = vault.note(&mention.from)?;
        let row = row_of("named", from, hand).description_element(line(&from.id, &mention.line, &note.title));
        let title = note.title.clone();
        let link = Button::new(SharedString::from(format!("link-{}", from.id)), "Link")
            .outline()
            .size(ControlSize::Xs)
            .icon(icons::LINK_2)
            .on_click(hand.press(move |app, window, cx| app.link_mention(&title, &mention, window, cx)));
        Some(row.action(link))
    });
    let named: Vec<Item> = named.collect();

    let mut told = HashSet::new();
    let out = vault
        .links(&note.id)
        .iter()
        .filter(|link| told.insert(link.target.to_lowercase()));
    let out = out.map(|link| match vault.resolve(&link.target) {
        Some(to) => {
            let row = row_of("out", to, hand);
            match &to.folder {
                Some(folder) => row.description(vault.path(Some(folder))),
                None => row,
            }
        }
        None => {
            let (from, to) = (
                note.id.clone(),
                MarkdownNote {
                    note: link.target.clone().into(),
                    heading: None,
                },
            );
            let id = SharedString::from(format!("make-{}", link.target));
            let make = Button::new(id.clone(), "Make")
                .outline()
                .size(ControlSize::Xs)
                .icon(icons::FILE_PLUS)
                .on_click(hand.press(move |app, window, cx| app.follow(&to, Some(&from), window, cx)));
            Item::new(id, link.target.clone())
                .small()
                .icon(icons::FILE_X)
                .description("Not made yet")
                .action(make)
        }
    });
    let out: Vec<Item> = out.collect();

    let tags = vault.tags_of(&note.id).iter().map(|tag| {
        let go = hand.go(format!("tags/{tag}"));
        Button::new(SharedString::from(format!("tag-{tag}")), format!("#{tag}"))
            .outline()
            .size(ControlSize::Xs)
            .on_click(move |_, window, cx| go(window, cx))
    });
    let tags: Vec<Button> = tags.collect();
    let tags = if tags.is_empty() {
        Quiet("No tags. Write # and a word to tag the note.").into_any_element()
    } else {
        row().flex_wrap().gap(px(4.0)).children(tags).into_any_element()
    };

    let headed = |title: &str, count: usize| PanelSection::new(format!("{title} {count}"));
    col()
        .child(headed("Linked mentions", linked.len()).child(rows(linked, "No note links here yet.")))
        .child(headed("Unlinked mentions", named.len()).child(rows(named, "No note names it without a link.")))
        .child(headed("Links out", out.len()).child(rows(out, "This note links nowhere. Type [[ to link one.")))
        .child(PanelSection::new("Tags").last(true).child(tags))
        .into_any_element()
}

fn properties(body: &str) -> AnyElement {
    let facts = split_frontmatter(body)
        .0
        .map(frontmatter_properties)
        .unwrap_or_default();
    if facts.is_empty() {
        let none = "No properties. Put key: value lines between two --- lines at the top.";
        return Quiet(none).into_any_element();
    }
    DescriptionList::new(facts.into_iter().map(|(term, value)| Fact::new(term, value)))
        .small()
        .term_width(TermWidth::Auto)
        .into_any_element()
}

fn outline(note: &Note, body: &str, hand: &Hand) -> AnyElement {
    let headings = markdown_headings(body)
        .into_iter()
        .filter(|heading| heading.level <= OUTLINE);
    let entries: Vec<_> = headings
        .map(|heading| ContentsEntry::new(heading.id, heading.text, heading.level))
        .collect();
    if entries.is_empty() {
        return Quiet("No headings. Start a line with # to make one.").into_any_element();
    }
    TableOfContents::new("outline", entries)
        .title(note.title.clone())
        .on_jump(hand.hear(|app, id: &SharedString, _, _| app.heading = Some(id.clone())))
        .into_any_element()
}

pub fn draw(app: &Notes, id: &str, hand: &Hand) -> SidePanel {
    let vault = app.vault();
    let body = app.backend.body_of(id);
    let tabs = vault.note(id).into_iter().flat_map(|note| {
        let padded = |inside: AnyElement| div().p(px(16.0)).child(inside);
        [
            PaneTab::new("links", "Links").content(links(vault, note, hand)),
            PaneTab::new("properties", "Properties").content(padded(properties(&body))),
            PaneTab::new("outline", "Outline").content(padded(outline(note, &body, hand))),
        ]
    });
    SidePanel::new("note-panel", tabs)
        .value(Some(app.panel_tab.clone()))
        .on_change(hand.hear(|app, tab: &SharedString, _, _| app.panel_tab = tab.clone()))
}
