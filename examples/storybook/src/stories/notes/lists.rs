use gpui::{App, IntoElement, Window, div, prelude::*, px};
use sokkel_gpui::{
    BarItem, BarList, Cell, Column, Consequence, ConsequenceList, ContentsEntry, ContentsState, ControlSize, Day,
    IconButton, Item, ItemVariant, MiniMonth, Table, TableOfContents, TagChips, col, icons, row,
};

use crate::{Story, page, shelf, still};

fn bars(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let shares = [
        BarItem::new("Barge", 0.82).chosen(true),
        BarItem::new("Pilot boat", 0.11),
        BarItem::new("Tug", 0.07),
    ];
    let counts = [
        ("harbor", 14.0),
        ("runs", 9.0),
        ("retry", 3.0),
        ("a tag of rather many words", 1.0),
    ];
    let noted = [
        BarItem::new("Read", 0.61).note(Some("1,740 of 2,866".into())),
        BarItem::new("Skipped", 0.39).note(Some("1,126 of 2,866".into())),
    ];
    page()
        .child(shelf("Shares", window, cx).child(div().w(px(320.0)).child(BarList::new("shares", "Ships", shares))))
        .child(
            shelf("Counts", window, cx).child(
                div().w(px(280.0)).child(
                    BarList::new("counts", "Tags", counts.map(|(tag, count)| BarItem::new(tag, count)))
                        .max(14.0)
                        .active(Some("runs".into())),
                ),
            ),
        )
        .child(shelf("Notes", window, cx).child(div().w(px(420.0)).child(BarList::new("noted", "Files", noted))))
}

fn months(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let day = |day| Day::from_ymd(2026, 11, day);
    row()
        .items_start()
        .gap(px(40.0))
        .child(
            div()
                .w(px(240.0))
                .child(
                    MiniMonth::new("marked")
                        .today(day(18))
                        .value(day(12))
                        .marked([day(9), day(12), day(18)]),
                ),
        )
        .child(
            div()
                .w(px(240.0))
                .child(MiniMonth::new("range").today(day(18)).range((day(16), day(22)))),
        )
}

fn consequences(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let lost = [
        Consequence::new("Runs")
            .count(1240)
            .icon(icons::PLAY)
            .detail("Their logs and their files too."),
        Consequence::new("Schedules").count(3).icon(icons::CLOCK),
    ];
    let moved = [Consequence::new("Notes").count(4), Consequence::new("Folders").count(1)];
    col()
        .w(px(380.0))
        .gap(px(24.0))
        .child(ConsequenceList::new(lost))
        .child(ConsequenceList::new(moved).neutral().heading("Moves to grace"))
}

fn contents(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let page = [
        ContentsEntry::new("watch", "Night watch", 1),
        ContentsEntry::new("before", "Before the watch", 2),
        ContentsEntry::new("lights", "Lights on the outer breakwater and the lamps by the gate", 3),
        ContentsEntry::new("after", "After it", 2),
    ];
    let form = [
        ContentsEntry::new("who", "Who", 1).state(ContentsState::Complete),
        ContentsEntry::new("where", "Where", 1).state(ContentsState::Issues),
        ContentsEntry::new("when", "When", 1).state(ContentsState::Open),
    ];
    row()
        .items_start()
        .gap(px(40.0))
        .child(
            div()
                .w(px(240.0))
                .child(TableOfContents::new("page", page).active(Some("before".into()))),
        )
        .child(
            div()
                .w(px(200.0))
                .child(TableOfContents::new("form", form).title("The report")),
        )
}

fn items(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let small = |id: &'static str| {
        Item::new(id, "Retry a run")
            .small()
            .icon(icons::FILE_TEXT)
            .description("When a run fails at night, look at its log first, then start it again from the step it stopped at, and say so in the day's note.")
    };
    col()
        .w(px(360.0))
        .gap(px(8.0))
        .child(small("open").on_click(|_, _, _| {}))
        .child(small("act").action(IconButton::new("link", icons::LINK_2, "Link").size(ControlSize::Xs)))
        .child(Item::new("alone", "nightly-export").small().icon(icons::FILE_X))
        .child(
            Item::new("outline", "The outer harbor")
                .variant(ItemVariant::Outline)
                .icon(icons::MAP_PIN)
                .description("Three gauges, one of them silent."),
        )
        .child(
            Item::new("muted", "The inner harbor")
                .variant(ItemVariant::Muted)
                .icon(icons::MAP_PIN)
                .description("Two gauges."),
        )
}

fn tags(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let all = ["harbor", "nightly-export", "runbook", "retry", "tides"];
    let wide = |width: f32, chips: TagChips| div().flex().w(px(width)).child(chips);
    page()
        .child(shelf("All fit", window, cx).child(wide(400.0, TagChips::new("all", all))))
        .child(shelf("Some fit", window, cx).child(wide(220.0, TagChips::new("some", all))))
        .child(shelf("One", window, cx).child(wide(72.0, TagChips::new("one", all).outline())))
        .child(shelf("Pressed", window, cx).child(wide(260.0, TagChips::new("pressed", all).on_select(|_, _, _| {}))))
        .child(shelf("Wrapped", window, cx).child(wide(220.0, TagChips::new("wrapped", all).wrap().plain())))
}

/// Chips and a name drawn by the app, each a table's cell.
fn tagged(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let notes = vec![
        ("nightly-export", vec!["harbor", "runbook"]),
        (
            "sync-inventory",
            vec!["harbor", "nightly-export", "runbook", "retry", "tides"],
        ),
    ];
    let columns = [
        Column::new("note", "Note", |note: &(&'static str, Vec<&'static str>)| {
            Cell::element(row().gap(px(6.0)).child(icons::FILE_TEXT.size(px(16.0))).child(note.0)).strong()
        }),
        Column::new("tags", "Tags", |note: &(&'static str, Vec<&'static str>)| {
            Cell::element(TagChips::new(note.0, note.1.iter().copied()))
        }),
    ];
    page().child(Table::new("notes", "Notes", notes, |note| note.0.into(), columns).list())
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("bar list", "", (480.0, 440.0), |_, cx| still(cx, bars)),
        Story::new("mini month", "", (600.0, 280.0), |_, cx| still(cx, months))
            .act("keys", |s| s.keys("tab tab tab down")),
        Story::new("consequence list", "", (440.0, 340.0), |_, cx| still(cx, consequences)),
        Story::new("table of contents", "", (560.0, 240.0), |_, cx| still(cx, contents)),
        Story::new("item", "", (420.0, 460.0), |_, cx| still(cx, items)),
        Story::new("tag chips", "", (480.0, 440.0), |_, cx| still(cx, tags))
            .act("rest", |s| s.click("3 more: runbook, retry, tides"))
            .act("keys", |s| {
                s.keys("tab");
                s.advance(std::time::Duration::from_secs(1));
            }),
        Story::new("tag chips", "table", (860.0, 220.0), |_, cx| still(cx, tagged)),
    ]
}
