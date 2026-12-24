//! A capture beside the log: what it holds, where and when it came from, its hash checked again, and
//! the findings that cite it.

use std::sync::Arc;

use gpui::{App, Image, ImageFormat, ImageSource, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::files::format_size;
use sokkel_gpui::{
    Button, Callout, CalloutTone, Cell, CheckboxField, CodeLanguage, Column, ControlSize, CopyButton, DescriptionList,
    Fact, FilePreview, ImageAnnotations, ImageBox, ImageLightbox, ImageRect, InlineEdit, PaneTab, PanelSection,
    RowAction, SidePanel, StackPlace, Table, TagChips, Tokens, col, icons, row, tokens,
};
use tidevann_shared::Demo as _;

use super::evidence::picture_format;
use super::muted;
use crate::app::{Casework, Hand};
use crate::collect::content_bytes;
use crate::desk::CaseView;
use crate::dialogs::Asked;
use crate::format::Clock;
use crate::model::{Capture, Content, Mark};
use crate::sim::sha256;

/// The capture's picture, when it is one.
fn picture_of(capture: &Capture) -> Option<ImageSource> {
    let format = match capture.content {
        Content::Scene(..) => ImageFormat::Svg,
        Content::Picture(_) => picture_format(&capture.name)?,
        _ => return None,
    };
    let picture = Image::from_bytes(format, content_bytes(&capture.content));
    Some(Arc::new(picture).into())
}

/// The language a capture's text is read in.
fn language(capture: &Capture) -> CodeLanguage {
    let ending = capture.name.rsplit_once('.').map_or("", |(_, ending)| ending);
    CodeLanguage::named(ending).unwrap_or_default()
}

fn boxes(marks: &[Mark]) -> impl Iterator<Item = ImageBox> {
    marks.iter().map(|mark| {
        let [x, y, w, h] = [mark.x, mark.y, mark.w, mark.h].map(|share| share as f32);
        ImageBox::new(mark.id.clone(), ImageRect::new(x, y, w, h))
            .label(mark.label.clone())
            .confidence(mark.confidence.map(|share| share as f32))
    })
}

/// What a capture holds, with a button that saves it where the log keeps it whole.
fn preview(capture: &Capture, picture: Option<&ImageSource>, hand: &Hand) -> PanelSection {
    let id = SharedString::from(format!("preview-{}", capture.id));
    let shown = match picture {
        Some(picture) => ImageLightbox::new(id, picture.clone(), capture.name.clone())
            .fill()
            .boxes(boxes(&capture.marks))
            .numbered()
            .into_any_element(),
        None => {
            let preview = FilePreview::new(id, capture.name.clone(), capture.file());
            match &capture.content {
                Content::Text(text) => preview.text(text.clone()).language(language(capture)),
                _ => preview,
            }
            .into_any_element()
        }
    };
    let section = PanelSection::new("Capture").child(shown);
    if matches!(capture.content, Content::Nothing) {
        return section;
    }
    let (name, content) = (capture.name.clone(), capture.content.clone());
    let save = hand.press(move |app, window, cx| app.save(&name, content_bytes(&content), |_| {}, window, cx));
    let button = Button::new("download", "Download").ghost().size(ControlSize::Sm);
    section.action(button.icon(icons::DOWNLOAD).on_click(save))
}

fn record(app: &Casework, view: &CaseView, capture: &Capture, hand: &Hand, t: &Tokens, cx: &App) -> PanelSection {
    let from = capture.came_from();
    let source = capture.source.as_ref().and_then(|id| view.source(id));
    let source = source.map_or(from.to_owned(), |source| format!("{} ({from})", source.name));
    let hash = row()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(px(6.0))
        .child(div().flex_1().min_w_0().child(capture.hash.clone()))
        .child(CopyButton::new("copy", capture.hash.clone()));
    let facts = DescriptionList::new([
        Fact::new("Name", capture.name.clone()).code(),
        Fact::new("Source", source),
        Fact::new("Captured", Clock::read(cx).when(capture.at)).numeric(),
        Fact::new("Collected by", capture.by.clone()),
        Fact::new("Size", format_size(capture.size)).numeric(),
        Fact::element("SHA-256", hash).wide().code(),
    ]);
    let answer = app.beside.checked.map(|matches| {
        let (tone, words) = match matches {
            true => (
                CalloutTone::Good,
                "The content hashes to the same SHA-256: it has not changed since it was captured.",
            ),
            false => (
                CalloutTone::Critical,
                "The content no longer hashes to the SHA-256 it was captured with.",
            ),
        };
        Callout::new("answer", words).tone(tone)
    });
    let (content, hash) = (capture.content.clone(), capture.hash.clone());
    let check = hand.press(move |app, _, _| {
        app.beside.checked = Some(sha256(&content_bytes(&content)) == hash.as_ref());
    });
    let whole = !matches!(capture.content, Content::Nothing);
    let check = Button::new("check", "Check the hash")
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::SHIELD_CHECK)
        .on_click(check);
    let (id, reviewed) = (capture.id.clone(), capture.reviewed);
    let words = if reviewed { "Mark not reviewed" } else { "Mark reviewed" };
    let review = Button::new("review", words)
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::CHECK_CHECK)
        .on_click(hand.press(move |app, _, cx| {
            app.change(|rows| rows.captures.update(&id, |row| row.reviewed = !reviewed), cx);
        }));
    let buttons = row()
        .flex_wrap()
        .gap(px(8.0))
        .children(whole.then_some(check))
        .child(review);
    PanelSection::new("Record").child(
        col()
            .gap(px(12.0))
            .text_color(t.color("foreground"))
            .child(facts.small())
            .children(answer)
            .child(buttons),
    )
}

fn about(view: &CaseView, capture: &Capture, hand: &Hand, t: &Tokens) -> PanelSection {
    let named: Vec<_> = capture.entities.iter().filter_map(|id| view.entity(id)).collect();
    let section = PanelSection::new("About");
    if named.is_empty() {
        return section.child(muted("It names no entity of the case.", t));
    }
    let to: Vec<_> = named.iter().map(|row| (row.name.clone(), row.id.clone())).collect();
    let case = capture.case.clone();
    let chips = TagChips::new("about", named.iter().map(|row| row.name.clone()))
        .outline()
        .wrap()
        .on_select(hand.hear(move |app, name: &SharedString, _, _| {
            if let Some((_, id)) = to.iter().find(|(one, _)| one == name) {
                app.go(&format!("cases/{case}/entities/{id}"));
            }
        }));
    section.child(chips)
}

fn cited(view: &CaseView, capture: &Capture, hand: &Hand, t: &Tokens) -> PanelSection {
    let (case, id) = (capture.case.clone(), capture.id.clone());
    let state = Button::new("finding", "New finding")
        .ghost()
        .size(ControlSize::Sm)
        .icon(icons::SCALE)
        .on_click(hand.press(move |app, window, cx| {
            app.asked = Some(Asked::finding(&case, vec![id.clone()], window, cx));
        }));
    let section = PanelSection::new("Cited in").last(true).action(state);
    if view.findings.is_empty() {
        return section.child(muted("The case has no finding yet.", t));
    }
    let boxes = view.findings.iter().map(|finding| {
        let (to, id) = (finding.id.clone(), capture.id.clone());
        CheckboxField::new(finding.id.clone(), finding.statement.clone())
            .checked(finding.evidence.contains(&capture.id))
            .on_change(hand.hear(move |app, cite: &bool, _, cx| {
                let put = |row: &mut crate::model::Finding| {
                    row.evidence.retain(|one| *one != id);
                    if *cite {
                        row.evidence.push(id.clone());
                    }
                };
                app.change(|rows| rows.findings.update(&to, put), cx);
            }))
    });
    section.child(col().gap(px(8.0)).children(boxes))
}

/// A mark as the list under the picture has it.
#[derive(Clone)]
struct Listed {
    mark: Mark,
    number: usize,
}

fn change_marks(
    app: &mut Casework,
    capture: &str,
    change: impl FnOnce(&mut Vec<Mark>),
    cx: &mut gpui::Context<Casework>,
) {
    app.change(|rows| rows.captures.update(capture, |row| change(&mut row.marks)), cx);
}

/// The id of the next mark drawn on a picture.
fn next_mark(marks: &[Mark]) -> SharedString {
    let mut ids = (marks.len() + 1..).map(|number| SharedString::from(format!("drawn-{number}")));
    ids.find(|id| marks.iter().all(|mark| mark.id != *id))
        .unwrap_or_default()
}

fn marks(app: &Casework, capture: &Capture, picture: &ImageSource, hand: &Hand) -> PanelSection {
    let id = capture.id.clone();
    let drawn = hand.hear(move |app, rect: &ImageRect, _, cx| {
        let Some(row) = app.desk.captures.get(&id) else { return };
        let mark = next_mark(&row.marks);
        let [x, y, w, h] = [rect.x, rect.y, rect.w, rect.h].map(f64::from);
        let new = Mark {
            id: mark.clone(),
            x,
            y,
            w,
            h,
            label: None,
            confidence: None,
        };
        change_marks(app, &id, |marks| marks.push(new), cx);
        (app.beside.mark, app.beside.naming) = (Some(mark.clone()), Some(mark));
    });
    let picture = ImageAnnotations::new("marks", picture.clone(), capture.name.clone(), boxes(&capture.marks))
        .numbered()
        .active(app.beside.mark.clone())
        .on_active(hand.hear(|app, id: &Option<SharedString>, _, _| app.beside.mark = id.clone()))
        .on_draw(drawn);
    let rows = capture.marks.iter().zip(1..).map(|(mark, number)| Listed {
        mark: mark.clone(),
        number,
    });
    let (named, naming, hears) = (capture.id.clone(), app.beside.naming.clone(), hand.clone());
    let columns = [
        Column::new("number", "Number", |row: &Listed| row.number.to_string())
            .width(px(48.0))
            .stack(StackPlace::Lead),
        Column::drawn("label", "Label", move |row: &Listed, _, _| {
            let (capture, mark) = (named.clone(), row.mark.id.clone());
            let id = SharedString::from(format!("label-{mark}"));
            let label = InlineEdit::text(
                id,
                format!("Label of mark {}", row.number),
                row.mark.label.clone().unwrap_or_default(),
            )
            .placeholder("Name it")
            .editing(naming.as_ref() == Some(&row.mark.id))
            .on_save(hears.hear(move |app, label: &SharedString, _, cx| {
                let label = label.trim().to_owned();
                let put = |marks: &mut Vec<Mark>| {
                    if let Some(mark) = marks.iter_mut().find(|one| one.id == mark) {
                        mark.label = Some(label.into());
                    }
                };
                change_marks(app, &capture, put, cx);
            }));
            Cell::element(label)
        })
        .share(px(128.0), 1.0)
        .free_title(),
        Column::new("confidence", "Finder", |row: &Listed| match row.mark.confidence {
            Some(share) => format!("{:.0}%", share * 100.0),
            None => "By hand".to_owned(),
        })
        .width(px(72.0))
        .end()
        .stack(StackPlace::Secondary),
    ];
    let (id, acts) = (capture.id.clone(), hand.clone());
    let list = Table::new(
        "mark-list",
        "Marks",
        rows.collect::<Vec<_>>(),
        |row| row.mark.id.clone(),
        columns,
    )
    .named(|row| format!("Mark {}", row.number))
    .auto_rows()
    .list()
    .unframed()
    .min_width(None)
    .opened(app.beside.mark.clone())
    .on_open(hand.hear(|app, row: &Listed, _, _| app.beside.mark = Some(row.mark.id.clone())))
    .actions(move |row| {
        let (id, mark) = (id.clone(), row.mark.id.clone());
        let remove = acts.act(move |app, _, cx| {
            change_marks(app, &id, |marks| marks.retain(|one| one.id != mark), cx);
        });
        vec![
            RowAction::new("Remove the mark", remove)
                .icon(icons::TRASH_2)
                .destructive(),
        ]
    })
    .empty("No mark on the picture. Drag on it to draw one.");
    PanelSection::new("What the picture shows")
        .last(true)
        .child(col().gap(px(12.0)).child(picture).child(list))
}

pub fn panel(app: &mut Casework, view: &CaseView, id: &str, hand: &Hand, window: &Window, cx: &App) -> SidePanel {
    let panel = |tabs: Vec<PaneTab>| SidePanel::new("capture", tabs).default_size(px(440.0));
    let Some(capture) = view.capture(id) else {
        let gone = PanelSection::new("Not found")
            .last(true)
            .child("This capture has left the log.");
        return panel(vec![PaneTab::new("capture", "Capture").content(gone)]);
    };
    let t = tokens(window, cx);
    if app.beside.picture.is_none() {
        app.beside.picture = picture_of(capture);
    }
    let picture = app.beside.picture.as_ref();
    let details = col()
        .child(preview(capture, picture, hand))
        .child(record(app, view, capture, hand, &t, cx))
        .child(about(view, capture, hand, &t))
        .child(cited(view, capture, hand, &t));
    let mut tabs = vec![
        PaneTab::new("capture", "Capture")
            .icon(icons::FILE_SEARCH)
            .content(details),
    ];
    if let Some(picture) = picture {
        let label = format!("Marks {}", capture.marks.len());
        let marks = marks(app, capture, picture, hand);
        tabs.push(PaneTab::new("marks", label).icon(icons::SCAN_SEARCH).content(marks));
    }
    panel(tabs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_mark_has_an_id_of_its_own() {
        let mark = |id: &str| Mark {
            id: id.to_owned().into(),
            x: 0.0,
            y: 0.0,
            w: 0.1,
            h: 0.1,
            label: None,
            confidence: None,
        };
        assert_eq!(next_mark(&[]), "drawn-1");
        // the first of two was removed
        assert_eq!(next_mark(&[mark("drawn-2")]), "drawn-3");
        assert_eq!(next_mark(&[mark("found-1"), mark("drawn-3")]), "drawn-4");
    }
}
