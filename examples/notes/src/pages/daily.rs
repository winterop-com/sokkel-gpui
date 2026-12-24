//! The journal: today's note a press away, a month to jump to any day, and the days written so far.

use gpui::{Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, ControlSize, Day, MarkdownScale, MarkdownView, MiniMonth, PageHeader, Section, ShellPage,
    Sort, StackPlace, Table, TextExt, col, icons, today, tokens,
};
use tidevann_shared::Demo as _;

use super::list::note_actions;
use crate::app::{Hand, Notes};
use crate::model::{from_template, long_day, word_count};

#[derive(Clone)]
struct Written {
    id: SharedString,
    title: SharedString,
    day: SharedString,
    long: SharedString,
    words: usize,
    links: usize,
}

pub fn draw(app: &Notes, hand: &Hand, window: &mut Window, cx: &mut Context<Notes>) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let now = today(cx);
    let vault = app.vault();
    let prefs = &app.backend.prefs;
    let mut marked = Vec::new();
    let rows: Vec<Written> = vault
        .notes
        .iter()
        .filter_map(|note| {
            let day = Day::parse(note.day.as_deref()?)?;
            marked.push(day);
            Some(Written {
                id: note.id.clone().into(),
                title: note.title.clone().into(),
                day: day.to_string().into(),
                long: long_day(day).into(),
                words: word_count(&note.body),
                links: vault.links(&note.id).len(),
            })
        })
        .collect();
    let place = match &prefs.daily_folder {
        Some(folder) => vault.path(Some(folder)),
        None => "the top of the vault".to_owned(),
    };
    let open = if marked.contains(&now) {
        "Open today's note"
    } else {
        "Start today's note"
    };
    let header = PageHeader::new("header", "Daily")
        .count(format!("{} days", rows.len()))
        .description(format!("A note a day, made from the template in {place}."))
        .action(
            Button::new("template", "Template")
                .ghost()
                .size(ControlSize::Sm)
                .icon(icons::SETTINGS)
                .on_click(hand.press(|app, _, _| app.go("settings"))),
        )
        .action(
            Button::new("today", open)
                .size(ControlSize::Sm)
                .icon(icons::CALENDAR_PLUS)
                .on_click(hand.press(move |app, window, cx| app.open_day(now, window, cx))),
        );

    let month = MiniMonth::new("month")
        .value(now)
        .today(now)
        .marked(marked)
        .on_change(hand.hear(|app, day: &Day, window, cx| app.open_day(*day, window, cx)));
    let template = MarkdownView::new("todays", from_template(&prefs.template, now)).scale(MarkdownScale::Message);
    let jump = Section::new("jump", "Jump to a day")
        .description("A day with a note carries a dot; any other starts one.")
        .child(month);
    let template = Section::new("starts-with", "Template")
        .description("What a new day's note starts with; {{date}} is the day.")
        .child(template);

    let columns = [
        Column::new("day", "Day", |note: &Written| {
            Cell::element(div().tabular().child(note.day.clone()))
        })
        .width(px(120.0))
        .sort(|note| note.day.clone()),
        Column::new("long", "Date", |note: &Written| note.long.clone()).share(px(192.0), 1.0),
        Column::new("words", "Words", |note: &Written| note.words.to_string())
            .width(px(96.0))
            .end()
            .stack(StackPlace::Secondary)
            .sort(|note| note.words as f64),
        Column::new("links", "Links out", |note: &Written| note.links.to_string())
            .width(px(104.0))
            .end()
            .stack(StackPlace::Secondary),
    ];
    let acts = hand.clone();
    let table = Table::new("days", "Days written", rows, |note: &Written| note.id.clone(), columns)
        .named(|note| note.title.clone())
        .list()
        .compact()
        .min_width(None)
        .unframed()
        .default_sort(Sort::down("day"))
        .on_open(hand.hear(|app, note: &Written, _, _| app.open(&note.id, None)))
        .actions(move |note| note_actions(&note.id, &acts))
        .empty("No day written yet. Start today's note.");
    let days = Section::new("written", "Days written").flush().child(table);

    let beside = window.viewport_size().width >= t.length("breakpoint-md");
    let gap = t.density("section-gap");
    let page = div()
        .flex()
        .gap(gap)
        .when(!beside, |page| page.flex_col())
        .when(beside, |page| page.items_start())
        .child(
            col()
                .gap(gap)
                .when(beside, |left| left.flex_none().w(px(288.0)))
                .child(jump)
                .child(template),
        )
        .child(div().min_w_0().when(beside, |days| days.flex_1()).child(days));
    ShellPage::new().child(header).child(page)
}
