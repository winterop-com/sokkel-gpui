//! Who is on call now and since when, the rotation week by week with each week's person changed in
//! place, and the handovers.

use gpui::{AnyElement, IntoElement, SharedString, prelude::*, px};
use sokkel_gpui::{
    AsideWidth, Button, Cell, CellEditor, Chip, Column, PageHeader, PersonRow, SavedCell, Section, Split, StackPlace,
    Table, Timeline, TimelineEvent, col, icons, today,
};

use super::incident::Stacked;
use crate::board::{Board, Hand};
use crate::data::{PEOPLE, Shift};
use crate::parts::{Cx, person, state, when};
use crate::words::day;

fn rotation(shifts: Vec<Shift>, today: sokkel_gpui::Day, hand: &Hand) -> Table<Shift> {
    let columns = [
        Column::new("week", "Week", |shift: &Shift| {
            format!("{} to {}", day(shift.starts), day(shift.ends().plus(-1)))
        })
        .share(px(192.0), 1.0)
        .sort(|shift| shift.starts),
        Column::drawn("when", "When", move |shift: &Shift, _, cx| {
            if shift.holds(today) {
                Cell::element(state(&shift.id, "on_call", cx).label("this week"))
            } else if shift.starts < today {
                "past".into()
            } else {
                "ahead".into()
            }
        })
        .width(px(128.0))
        .stack(StackPlace::Secondary),
        Column::new("person", "On call", |shift: &Shift| {
            Cell::element(person(&shift.person))
        })
        .width(px(160.0))
        .sort(|shift| shift.person.clone())
        .edit(
            CellEditor::Choice(PEOPLE.map(|name| (name.into(), name.into())).into()),
            |shift| shift.person.clone().into(),
        )
        .on_save(hand.hear(|board, cell: &SavedCell, window, cx| {
            let answer = board
                .shifts
                .update(&cell.row, |shift| shift.person = cell.value.to_string());
            board.saved(answer, window, cx);
        })),
    ];
    Table::new("rotation", "Rotation", shifts, |shift| shift.id.clone().into(), columns)
        .named(|shift| day(shift.starts))
        .list()
        .unframed()
        .min_width(None)
}

/// Whoever had last week takes it if nobody answers, unless they have the pager now or next.
fn escalation(rotation: &[Shift], now: &str, next: Option<&str>, today: sokkel_gpui::Day) -> Option<String> {
    let free = |name: &str| name != now && Some(name) != next;
    let current = rotation.iter().position(|shift| shift.holds(today));
    let before = current.and_then(|at| rotation.get(at.checked_sub(1)?));
    let before = before.map(|shift| shift.person.as_str()).filter(|name| free(name));
    let anyone = || PEOPLE.into_iter().find(|name| free(name));
    before.or_else(anyone).map(str::to_owned)
}

fn now(board: &Board, rotation: &[Shift], today: sokkel_gpui::Day, cx: &Cx) -> Option<Section> {
    let now = board.on_call.rows().first()?;
    let next = rotation.iter().find(|shift| shift.starts > today);
    let escalates = escalation(rotation, &now.person, next.map(|shift| shift.person.as_str()), today);
    let since = board.clock(cx).moment(now.since);
    let first = PersonRow::new(now.person.clone())
        .detail(format!("on call since {since}"))
        .aside(state("now", "on_call", cx));
    let chip = |id: &'static str, word: &str, label: &'static str| Chip::status(id, word, cx).label(label);
    let second = escalates.map(|name| {
        PersonRow::new(name)
            .detail("takes it if nobody answers in 15 minutes")
            .aside(chip("escalation", "waiting", "escalation"))
    });
    let third = next.map(|shift| {
        PersonRow::new(shift.person.clone())
            .detail(format!("on call from {}", day(shift.starts)))
            .aside(chip("next", "queued", "next week"))
    });
    let section = Section::new("now", "Now");
    let section = match now.note.is_empty() {
        true => section,
        false => section.description(format!("From the handover: {}", now.note)),
    };
    Some(section.child(col().gap(px(12.0)).child(first).children(second).children(third)))
}

pub fn draw(board: &Board, hand: &Hand, cx: &mut Cx) -> Vec<AnyElement> {
    let today = today(cx);
    let mut shifts = board.shifts.rows().to_vec();
    shifts.sort_by_key(|shift| shift.starts);
    let header = PageHeader::new("header", "On call")
        .description("Who answers when something goes wrong, and the weeks ahead.")
        .action(
            Button::new("hand-over", "Hand over")
                .icon(icons::ARROW_RIGHT_LEFT)
                .on_click(hand.press(|board, window, cx| board.hand_over(window, cx))),
        );
    let mut handovers: Vec<_> = board.handovers.rows().iter().collect();
    handovers.sort_by_key(|one| std::cmp::Reverse(one.at));
    let clock = board.clock(cx);
    let events = handovers.iter().map(|one| {
        let words = match one.note.is_empty() {
            true => clock.moment(one.at),
            false => one.note.clone(),
        };
        TimelineEvent::new(
            SharedString::from(one.id.clone()),
            format!("{} to {}", one.from, one.to),
        )
        .at(when(&one.id, one.at))
        .detail(words)
        .icon(icons::PHONE_CALL)
    });
    let aside = Section::new("handovers", "Handovers")
        .meta(handovers.len().to_string())
        .child(Timeline::new("handover-list", events.collect::<Vec<_>>()));
    let now =
        now(board, &shifts, today, cx).map_or_else(|| gpui::Empty.into_any_element(), IntoElement::into_any_element);
    let rotation = Section::new("rotation-section", "Rotation")
        .description("A week each, Monday to Monday. Press a name to change who takes the week.")
        .flush()
        .child(rotation(shifts, today, hand));
    vec![
        header.into_any_element(),
        Split::new("split", Stacked([now, rotation.into_any_element()]), aside)
            .width(AsideWidth::Lg)
            .into_any_element(),
    ]
}
