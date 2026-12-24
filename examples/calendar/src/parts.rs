//! What an event opens as, and the calendars shown or hidden and put in order.

use std::rc::Rc;

use gpui::{App, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, CalendarEvent, CheckboxField, ControlSize, EventDetails, EventPerson, EventReply, GroupLabel, Moved,
    QuietWhen, Sorting, Zone, col, describe_repeat, icons, row, tokens,
};

use crate::app::Hand;
use crate::data::{CalendarId, ME};
use crate::prefs::Prefs;
use crate::shown::Shown;

/// An event's popover: what it is, who comes and how they answered. Its organizer edits or deletes
/// it, a guest answers.
pub fn detail(
    shown: Rc<Vec<Shown>>,
    prefs: &Prefs,
    zone: Zone,
    hand: &Hand,
) -> impl Fn(&CalendarEvent, &mut Window, &mut App) -> gpui::AnyElement + 'static {
    let (hand, week_start) = (hand.clone(), prefs.week_start());
    move |event, _, cx| {
        let Some(one) = shown.iter().find(|one| one.event.id == event.id) else {
            return gpui::Empty.into_any_element();
        };
        let row = &one.row;
        let organizer = EventPerson::new(row.organizer.clone()).organizer();
        let guests = row
            .guests
            .iter()
            .map(|guest| EventPerson::new(guest.name.clone()).reply(EventReply::from(guest.reply)));
        let mut details = EventDetails::new(event)
            .zone(zone.clone())
            .fact(icons::CALENDAR_DAYS, row.calendar.name())
            .location(row.location.clone().map(SharedString::from))
            .people([organizer].into_iter().chain(guests))
            .notes(row.notes.clone().map(SharedString::from));
        if let Some(rule) = row.rule() {
            let words = describe_repeat(rule, zone.day_at(event.start), week_start, cx);
            details = details.fact(icons::REPEAT, words);
        }
        if row.mine() {
            let (delete, edit) = (one.clone(), one.clone());
            return details
                .action(
                    Button::new("delete", "Delete")
                        .size(ControlSize::Sm)
                        .ghost()
                        .on_click(hand.press(move |app, window, cx| app.ask_delete(&delete, window, cx))),
                )
                .action(
                    Button::new("edit", "Edit")
                        .size(ControlSize::Sm)
                        .outline()
                        .on_click(hand.press(move |app, window, cx| app.edit(&edit, window, cx))),
                )
                .into_any_element();
        }
        let Some(reply) = row.reply_of(ME) else {
            return details.into_any_element();
        };
        let id = row.id.clone();
        details
            .reply(reply.into())
            .on_reply(hand.hear(move |app, reply: &EventReply, window, cx| {
                app.reply(&id, (*reply).into(), window, cx);
            }))
            .into_any_element()
    }
}

/// The calendars, each shown or hidden by its box in its color, and put in the reader's order by
/// its grip.
pub fn calendar_toggles(prefs: &Prefs, hand: &Hand, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let names = prefs
        .order
        .iter()
        .map(|calendar| (calendar.id().into(), calendar.name().into()));
    let sorting = Sorting::new("calendars", names, window, cx).on_move(hand.hear(|app, moved: &Moved, _, cx| {
        app.set_prefs(cx, |prefs| {
            let calendar = prefs.order.remove(moved.from);
            prefs.order.insert(moved.to, calendar);
        });
    }));
    let mut rows = Vec::new();
    for at in sorting.order(cx) {
        let calendar: CalendarId = prefs.order[at];
        let toggle = CheckboxField::new(calendar.id(), calendar.name())
            .dot(calendar.color().fill(&t))
            .quiet(QuietWhen::Unchecked)
            .checked(!prefs.hidden.contains(&calendar))
            .on_change(hand.hear(move |app, on: &bool, _, cx| {
                app.set_prefs(cx, |prefs| prefs.set_hidden(calendar, !*on));
            }));
        let line = row()
            .w_full()
            .gap(px(4.0))
            .when(sorting.moving(at, cx), |line| line.opacity(0.5))
            .child(div().min_w_0().flex_1().child(toggle))
            .child(sorting.grip(at, window, cx));
        rows.push(sorting.item(at, line));
    }
    let list = sorting.area(col().w_full().gap(px(2.0)).children(rows), cx);
    col()
        .w_full()
        .gap(px(4.0))
        .child(
            div()
                .px(px(6.0))
                .pb(px(4.0))
                .child(GroupLabel::new("Calendars").heading(3)),
        )
        .child(list)
}
