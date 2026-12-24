//! A new event, or the changes to one, as a form: its title, calendar, times or days, how it
//! repeats, where, who is invited (with how each has answered) and notes.

use gpui::{App, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::dates::{at_clock, on_clock};
use sokkel_gpui::{
    AvatarSize, ChoicesField, Columns, DateField, DateTimeField, Day, Dialog, DialogClose, DialogConfirm, DialogWidth,
    EventReply, Fielded, InputEvent, InputState, PersonAvatar, RepeatField, RepeatRule, SearchSource, SelectField,
    SelectOption, SwitchField, TextField, TextareaState, Toast, ToastKind, Typed, Zone, col, now, row, tokens,
};

use crate::app::{Asked, Calendar, Hand};
use crate::book::{save, shifted};
use crate::data::{CalendarId, EventRow, Guest, ME, PEOPLE, Reply, Rule, When, zone_label};
use crate::shown::Shown;

const HOUR: i64 = 3_600_000;

pub struct EventForm {
    /// The time being changed; none for a new event.
    editing: Option<Shown>,
    title: Entity<InputState>,
    calendar: CalendarId,
    all_day: bool,
    /// The moments typed, by the midnights of the days with `all_day`.
    start: Option<i64>,
    end: Option<i64>,
    /// The day and the minute it started at as the form opened.
    first: (Day, i64),
    repeat: Option<RepeatRule>,
    location: Entity<InputState>,
    notes: Entity<TextareaState>,
    guests: Vec<SharedString>,
    zone: Zone,
}

/// Hears a change of the form that is open.
fn edit<T: Clone + 'static>(
    hand: &Hand,
    put: impl Fn(&mut EventForm, &T) + 'static,
) -> impl Fn(&T, &mut Window, &mut App) + 'static {
    hand.hear(move |app, value: &T, _, _| {
        if let Some(Asked::Form(form)) = &mut app.asked {
            put(form, value);
        }
    })
}

impl EventForm {
    /// A new event from `start` to `end`.
    pub fn new(
        start: i64,
        end: i64,
        all_day: bool,
        zone: Zone,
        window: &mut Window,
        cx: &mut Context<Calendar>,
    ) -> Self {
        let title = Calendar::words("", window, cx);
        title.update(cx, |title, cx| title.focus(window, cx));
        cx.subscribe_in(&title, window, |app, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                Self::save(app, window, cx);
            }
        })
        .detach();
        let notes = cx.new(|cx| TextareaState::new(window, cx));
        Self {
            editing: None,
            title,
            calendar: CalendarId::Team,
            all_day,
            start: Some(start),
            end: Some(end),
            first: on_clock(start, &zone),
            repeat: None,
            location: Calendar::words("", window, cx),
            notes,
            guests: Vec::new(),
            zone,
        }
    }

    pub fn edit(shown: Shown, zone: Zone, window: &mut Window, cx: &mut Context<Calendar>) -> Self {
        let (event, row) = (&shown.event, shown.row.clone());
        let mut form = Self::new(event.start, event.end, event.all_day, zone, window, cx);
        let words = |text: Option<String>| text.unwrap_or_default();
        form.title
            .update(cx, |title, cx| title.set_value(row.title, window, cx));
        form.location
            .update(cx, |place, cx| place.set_value(words(row.location), window, cx));
        form.notes
            .update(cx, |notes, cx| notes.set_value(words(row.notes), window, cx));
        form.calendar = row.calendar;
        form.repeat = row.repeat.map(|rule| rule.0);
        form.guests = row.guests.into_iter().map(|guest| guest.name.into()).collect();
        form.editing = Some(shown);
        form
    }

    fn title(&self, cx: &App) -> String {
        self.title.read(cx).value().trim().to_owned()
    }

    fn why(&self, cx: &App) -> Option<SharedString> {
        if self.title(cx).is_empty() {
            return Some("Give it a title.".into());
        }
        let Some((start, end)) = self.start.zip(self.end) else {
            return Some("Give it a start and an end.".into());
        };
        if self.all_day {
            let day = |at| self.zone.day_at(at);
            (day(end) < day(start)).then(|| "It cannot end before it starts.".into())
        } else {
            (end <= start).then(|| "It has to end after it starts.".into())
        }
    }

    /// Turns whole days on or off, keeping the days; off, the event starts at the time it had.
    fn switch_all_day(&mut self, all_day: bool) {
        self.all_day = all_day;
        let Some((start, end)) = self.start.zip(self.end).filter(|_| !all_day) else {
            return;
        };
        let at = |at| at_clock(self.zone.day_at(at), self.first.1, &self.zone);
        (self.start, self.end) = (Some(at(start)), Some(at(end) + HOUR));
    }

    /// Moves the end with the start, so the event keeps its length.
    fn move_start(&mut self, start: Option<i64>) {
        if let (Some(from), Some(to), Some(end)) = (self.start, start, self.end) {
            let day = |at| self.zone.day_at(at);
            self.end = Some(if self.all_day {
                at_clock(day(end).plus(day(to).0 - day(from).0), 0, &self.zone)
            } else {
                end + to - from
            });
        }
        self.start = start;
    }

    /// The event as the form has it; an id of none is a new event's.
    fn row(&self, cx: &App) -> Option<EventRow> {
        let (start, end) = self.start.zip(self.end)?;
        let was = self.editing.as_ref();
        let row = was.map(|shown| &shown.row);
        let mut when = When::of(self.all_day, start, end, &self.zone);
        // a series keeps its first time where it was, moved by as much as this one moved
        if let Some(shown) = was.filter(|shown| shown.row.repeat.is_some() && self.repeat.is_some()) {
            when = shifted(shown.row.when, when, shown, &self.zone);
        }
        let words = |text: SharedString| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
        let guest = |name: &SharedString| {
            let known = row.and_then(|row| row.guests.iter().find(|guest| guest.name == name.as_ref()));
            known.cloned().unwrap_or_else(|| Guest::new(name, Reply::Waiting))
        };
        let skip = row.filter(|_| self.repeat.is_some()).map(|row| row.skip.clone());
        Some(EventRow {
            id: row.map(|row| row.id.clone()).unwrap_or_default(),
            title: self.title(cx),
            calendar: self.calendar,
            when,
            zone: row.map_or_else(|| self.zone.name().to_owned(), |row| row.zone.clone()),
            location: words(self.location.read(cx).value()),
            notes: words(self.notes.read(cx).value()),
            organizer: row.map_or(ME, |row| &row.organizer).to_owned(),
            guests: self.guests.iter().map(guest).collect(),
            repeat: self.repeat.clone().map(Rule),
            skip: skip.unwrap_or_default(),
        })
    }

    pub fn save(app: &mut Calendar, window: &mut Window, cx: &mut Context<Calendar>) {
        let Some(Asked::Form(form)) = &app.asked else { return };
        let Some(row) = form.row(cx).filter(|_| form.why(cx).is_none()) else {
            return;
        };
        let done = if form.editing.is_some() { "saved" } else { "made" };
        let words = format!("{} {done}", row.title);
        let answer = save(&mut app.book, row, now(cx));
        if app.told(answer, "Not saved", window, cx).is_some() {
            Toast::new(words).kind(ToastKind::Success).show(window, cx);
            app.asked = None;
        }
    }

    fn when(&self, app: &Calendar, today: Day, hand: &Hand) -> Columns {
        let (zone, week) = (&self.zone, app.prefs.week_start());
        let columns = Columns::fitting("when", 2, px(224.0)).fields();
        if self.all_day {
            let day = |at: Option<i64>| at.map(|at| zone.day_at(at));
            let put = |put: fn(&mut EventForm, Option<i64>)| {
                edit(hand, move |form: &mut EventForm, day: &Option<Day>| {
                    let at = day.map(|day| at_clock(day, 0, &form.zone));
                    put(form, at);
                })
            };
            let field = |id: &'static str, label: &'static str, at| {
                DateField::new(id, label)
                    .value(day(at))
                    .today(today)
                    .week_start(week)
                    .required(true)
            };
            return columns
                .child(field("start-day", "Starts", self.start).on_change(put(Self::move_start)))
                .child(
                    field("end-day", "Ends", self.end)
                        .min(day(self.start))
                        .on_change(put(|form, at| form.end = at)),
                );
        }
        let field = |id: &'static str, label: &'static str, at, put: fn(&mut EventForm, Option<i64>)| {
            DateTimeField::new(id, label)
                .instant(
                    zone.clone(),
                    at,
                    edit(hand, move |form, at: &Option<i64>| put(form, *at)),
                )
                .zone(zone_label(zone.name()).to_owned())
                .step(15)
                .today(today)
                .week_start(week)
                .required(true)
        };
        columns
            .child(field("start", "Starts", self.start, Self::move_start))
            .child(field("end", "Ends", self.end, |form, at| form.end = at))
    }

    /// Who may be invited, each with how they answered.
    fn people(&self, organizer: &str, cx: &App) -> Vec<SelectOption> {
        let guests = self.editing.as_ref().map(|shown| shown.row.guests.as_slice());
        PEOPLE
            .into_iter()
            .filter(|name| *name != organizer)
            .map(|name| {
                let guest = guests.unwrap_or_default().iter().find(|guest| guest.name == name);
                let answer = guest.map(|guest| EventReply::from(guest.reply).label(cx));
                let option = SelectOption::new(name, name).row(move || {
                    row()
                        .gap(px(8.0))
                        .child(PersonAvatar::new(name).size(AvatarSize::Xxs))
                        .child(name)
                });
                match answer {
                    Some(answer) => option.detail(answer),
                    None => option,
                }
            })
            .collect()
    }

    pub fn draw(&self, app: &Calendar, today: Day, hand: &Hand, window: &Window, cx: &App) -> Dialog {
        let t = tokens(window, cx);
        let row = self.editing.as_ref().map(|shown| &shown.row);
        let organizer = row.map_or(ME, |row| &row.organizer);
        let (title, act) = if row.is_some() {
            ("Edit event", "Save")
        } else {
            ("New event", "Create")
        };
        let calendars = CalendarId::ALL
            .map(|calendar| SelectOption::new(calendar.id(), calendar.name()).dot(calendar.color().fill(&t)));
        let calendar = SelectField::new("calendar", "Calendar", calendars)
            .value(SharedString::from(self.calendar.id()))
            .on_change(edit(hand, |form, id: &SharedString| {
                form.calendar = CalendarId::of(id).unwrap_or(form.calendar);
            }));
        let all_day = SwitchField::new("all-day", "All day")
            .checked(self.all_day)
            .on_change(edit(hand, |form, on: &bool| form.switch_all_day(*on)));
        let first = self.start.map_or(self.first.0, |start| self.zone.day_at(start));
        let repeat = RepeatField::new("repeat", first)
            .value(self.repeat.clone())
            .week_start(app.prefs.week_start())
            .today(today)
            .on_change(edit(hand, |form, rule: &Option<RepeatRule>| {
                form.repeat.clone_from(rule)
            }));
        let people = self.people(organizer, cx);
        let invited = self
            .guests
            .iter()
            .filter_map(|name| people.iter().find(|option| option.value == *name).cloned());
        let invitees = ChoicesField::new("invitees", "Invitees", SearchSource::held(people.clone()))
            .value(invited.collect::<Vec<_>>())
            .placeholder("Add people")
            .on_change(hand.hear(|app, chosen: &[SelectOption], _, _| {
                if let Some(Asked::Form(form)) = &mut app.asked {
                    form.guests = chosen.iter().map(|option| option.value.clone()).collect();
                }
            }))
            .description(format!("Organized by {organizer}."));
        let confirm = DialogConfirm::new(act, hand.press(Self::save)).reason(self.why(cx));
        let dialog = Dialog::new("event", title)
            .width(DialogWidth::Lg)
            .confirm(confirm)
            .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None))
            .child(
                col()
                    .gap(px(16.0))
                    .child(TextField::new(&self.title, "Title").required(true))
                    .child(calendar)
                    .child(all_day)
                    .child(self.when(app, today, hand))
                    .child(repeat)
                    .child(TextField::new(&self.location, "Location").placeholder("Room Fjord"))
                    .child(invitees)
                    .child(TextField::area(&self.notes, "Notes").rows(3).max_rows(8)),
            );
        match row.is_some_and(|row| row.repeat.is_some()) {
            true => dialog.description("This event repeats: the changes reach every time it happens."),
            false => dialog,
        }
    }
}
