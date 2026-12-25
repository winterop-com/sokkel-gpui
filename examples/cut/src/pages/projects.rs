//! Every project, the one edited last first: each opened, renamed, duplicated or deleted.

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*};
use sokkel_gpui::{Button, ControlSize, Empty, Icon, MenuItem, MetaLine, PageHeader, RelativeTime, icons, row, tokens};
use sokkel_gpui_media::{Artwork, MediaCard, MediaGrid};

use crate::app::{Asking, Cut, Hand};
use crate::media::Source;
use crate::model::{Edit, Project, TrackKind, length_text};
use crate::render::picture_at;

/// The source and the second of it that stand for an edit: its picture a second in.
pub fn cover_of(edit: &Edit) -> Option<(&'static Source, f64)> {
    let pictures = edit.clips.iter().filter(|clip| {
        let source = clip.source();
        source.is_some_and(|source| source.kind == TrackKind::Video)
    });
    let first = pictures.min_by(|a, b| a.start.total_cmp(&b.start))?;
    let at = first.start + (first.duration / 2.0).min(1.0);
    let clip = picture_at(edit, at)?;
    Some((clip.source()?, clip.in_point + at - clip.start))
}

/// So many of a thing, in words.
pub fn count(many: usize, one: &str) -> String {
    format!("{many} {one}{}", if many == 1 { "" } else { "s" })
}

/// A row of a project's menu.
type Row = (&'static str, Icon, fn(&mut Cut, &str, &mut Window, &mut Context<Cut>));

const MENU: [Row; 4] = [
    ("Open", icons::EXTERNAL_LINK, |app, id, _, _| {
        app.frame.go(&format!("p/{id}"))
    }),
    ("Rename", icons::PENCIL_LINE, |app, id, window, cx| {
        app.ask(Asking::Rename(id.to_owned()), window, cx);
    }),
    ("Duplicate", icons::COPY, |app, id, window, cx| {
        app.duplicate(id, window, cx)
    }),
    ("Delete", icons::TRASH_2, |app, id, window, cx| {
        app.ask(Asking::Delete(id.to_owned()), window, cx);
    }),
];

fn menu(id: &str, hand: &Hand) -> Vec<MenuItem> {
    let mut items: Vec<MenuItem> = Vec::new();
    for (label, icon, act) in MENU {
        let id = id.to_owned();
        let press = hand.press(move |app, window, cx| act(app, &id, window, cx));
        let item = MenuItem::action(label, press).icon(icon);
        if label == "Delete" {
            items.extend([MenuItem::Separator, item.destructive().into()]);
        } else {
            items.push(item.into());
        }
    }
    items
}

fn card(app: &mut Cut, project: &Project, hand: &Hand, window: &mut Window, cx: &mut Context<Cut>) -> MediaCard {
    let id = project.id.clone();
    let go = hand.go(format!("p/{id}"));
    let edited = row()
        .child("Edited\u{a0}")
        .child(RelativeTime::new(format!("{id}-edited"), project.updated));
    let card = MediaCard::new(SharedString::from(id.clone()), project.name.clone())
        .wide()
        .badge(length_text(project.edit.length()))
        .subtitle_element(
            MetaLine::new()
                .item(count(project.edit.clips.len(), "clip"))
                .item(edited),
        )
        .menu(menu(&id, hand))
        .on_open(move |_, window, cx| go(window, cx));
    match cover_of(&project.edit) {
        None => card.cover(Artwork::new(&id).wide()),
        Some((source, t)) => match app.stills.picture(source, t, window, cx) {
            Some(still) => card.cover(Artwork::picture(still).wide()),
            None => card.cover_element(blank(window, cx)),
        },
    }
}

/// What stands where a picture is still being painted.
pub fn blank(window: &Window, cx: &App) -> impl IntoElement + use<> {
    div().size_full().bg(tokens(window, cx).color("muted"))
}

pub fn draw(app: &mut Cut, hand: &Hand, window: &mut Window, cx: &mut Context<Cut>) -> Vec<AnyElement> {
    let projects: Vec<Project> = app.by_updated().into_iter().cloned().collect();
    let new = || hand.press(|app, window, cx| app.ask(Asking::New, window, cx));
    let header = PageHeader::new("header", "Projects")
        .count(count(projects.len(), "project"))
        .description("Edits cut from the clips in the media bin. Changes are saved as they are made.")
        .action(
            Button::new("new", "New")
                .icon(icons::PLUS)
                .size(ControlSize::Sm)
                .on_click(new()),
        );
    let content = if projects.is_empty() {
        Empty::new("none", "No projects")
            .description("Make a project to cut clips from the media bin into an edit.")
            .action(
                Button::new("first", "New project")
                    .size(ControlSize::Sm)
                    .outline()
                    .on_click(new()),
            )
            .into_any_element()
    } else {
        let cards: Vec<MediaCard> = projects
            .iter()
            .map(|project| card(app, project, hand, window, cx))
            .collect();
        MediaGrid::new("projects", cards)
            .wide()
            .label("Projects")
            .into_any_element()
    };
    vec![header.into_any_element(), content]
}
