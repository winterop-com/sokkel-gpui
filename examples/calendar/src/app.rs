//! The app's state and its frame: the rail, the search, the view the address names, and the
//! dialogs over it.

use std::time::Duration;

use gpui::{App, Context, Entity, Render, SharedString, Task, Window, prelude::*, px};
use serde::{Deserialize, Serialize};
use sokkel_gpui::dates::day_words;
use sokkel_gpui::{
    CalendarChange, CalendarSlot, Crumb, Day, DialogClose, EventReply, InputState, NotFound, PaletteCommand,
    PaletteGroup, Rail, RailEntry, RailGroup, Search, SearchHit, SeriesAction, SeriesScope, SeriesScopeDialog, Shell,
    ShellPage, Toast, ToastKind, TopBar, Zone, icons, locale, now, place_commands,
};
use tidevann_shared::backend::{Answer, Collection};
use tidevann_shared::{Demo, Frame, MARK, account_menu, demo_commands, reset_question};

use crate::book::{Book, Deleted, answer, change_times, delete, new_at, put_back, reply};
use crate::data::{CalendarId, EventRow, HOME_ZONE, Reply, seed, zone_of};
use crate::dialog::EventForm;
use crate::prefs::{Prefs, View};
use crate::shown::{Shown, find, quick_search};
use crate::{pages, settings};

pub type Hand = tidevann_shared::Hand<Calendar>;

/// What is kept for the next start; no events while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    events: Option<Vec<EventRow>>,
}

/// What stands over the page: an event made or changed, or the question a repeating event's change
/// asks.
pub enum Asked {
    Form(Box<EventForm>),
    Change(Shown, (i64, i64)),
    Delete(Shown),
}

pub struct Calendar {
    pub frame: Frame,
    pub prefs: Prefs,
    pub book: Book,
    /// The event whose details are open.
    pub open: Option<SharedString>,
    pub asked: Option<Asked>,
    /// The agenda's search.
    pub query: Entity<InputState>,
    /// The mini month's month, and the day shown as it was last turned to follow it.
    pub mini: (Day, Day),
    /// The grid last shown, which the rail goes back to.
    last_grid: Option<View>,
    /// The half minute last drawn.
    drawn: i64,
}

impl Demo for Calendar {
    const NAME: &'static str = "calendar";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "steel", "contrast"];
    type Kept = Kept;

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let today = zone_of(HOME_ZONE).day_at(now(cx));
        Self {
            frame: Frame::new("calendar", window, cx),
            prefs: Prefs::default(),
            book: Collection::new("calendar", seed(today)),
            open: None,
            asked: None,
            query: Frame::input(window, cx),
            mini: (today, today),
            last_grid: None,
            drawn: 0,
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            events: self.book.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.book.restore(kept.events);
    }

    /// The guests asked answer, and the line at the time moves each half minute.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        for (title, guest) in answer(&mut self.book, at) {
            let words = EventReply::from(guest.reply).label(cx);
            Toast::new(format!("{}: {words}", guest.name))
                .description(title)
                .timeout(Duration::from_secs(5))
                .show(window, cx);
            cx.notify();
        }
        if at / 30_000 != self.drawn {
            self.drawn = at / 30_000;
            cx.notify();
        }
    }

    fn go(&mut self, path: &str) {
        self.frame.go(path);
        // an event's details give way to the settings opened over the page
        if self.frame.settings.is_some() {
            self.open = None;
        }
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let fresh = Prefs::default();
        self.set_prefs(cx, |prefs| match section {
            "calendar" => {
                prefs.default_view = fresh.default_view;
                (prefs.sunday_first, prefs.weekends) = (fresh.sunday_first, fresh.weekends);
            }
            "hours" => {
                (prefs.day_start, prefs.day_end) = (fresh.day_start, fresh.day_end);
                (prefs.zone, prefs.second_zone) = (fresh.zone, fresh.second_zone);
            }
            _ => {}
        });
    }
}

impl Calendar {
    /// An input with words in it already.
    pub fn words(words: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let input = Frame::input(window, cx);
        input.update(cx, |input, cx| input.set_value(words.to_owned(), window, cx));
        input
    }

    pub fn zone(&self) -> Zone {
        zone_of(&self.prefs.zone)
    }

    pub fn today(&self, cx: &App) -> Day {
        self.zone().day_at(now(cx))
    }

    /// The view and the day the address names; none at one that leads nowhere.
    pub fn place(&self, today: Day) -> Option<(View, Day)> {
        let mut path = self.frame.path.iter();
        let view = path.next().map_or(Some(self.prefs.default_view), |id| View::of(id))?;
        let day = path.next().map_or(Some(today), |day| Day::parse(day))?;
        path.next().is_none().then_some((view, day))
    }

    pub fn show(&mut self, view: View, day: Day) {
        self.go(&format!("{}/{day}", view.id()));
    }

    pub fn set_prefs(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.prefs);
        self.frame.follow(Ok(()), cx);
    }

    /// Follows a change of the events, and says why it was refused under `title`.
    pub fn told<T>(
        &mut self,
        answer: Answer<T>,
        title: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        if let Err(why) = &answer {
            Toast::new(title)
                .kind(ToastKind::Error)
                .description(why.clone())
                .show(window, cx);
        }
        self.frame.follow(answer, cx)
    }

    /// Asks for a new event, on the stretch pressed or dragged or else on the day shown.
    pub fn ask_new(&mut self, slot: Option<&CalendarSlot>, window: &mut Window, cx: &mut Context<Self>) {
        let (zone, today) = (self.zone(), self.today(cx));
        let day = self.place(today).map_or(today, |(_, day)| day);
        let hours = (self.prefs.day_start, self.prefs.day_end);
        let (start, end, all_day) = match slot {
            Some(slot) => (slot.start, slot.end, slot.all_day),
            None => {
                let (start, end) = new_at(day, now(cx), hours, &zone);
                (start, end, false)
            }
        };
        self.open = None;
        self.asked = Some(Asked::Form(
            EventForm::new(start, end, all_day, zone, window, cx).into(),
        ));
    }

    pub fn edit(&mut self, shown: &Shown, window: &mut Window, cx: &mut Context<Self>) {
        let form = EventForm::edit(shown.clone(), self.zone(), window, cx);
        (self.open, self.asked) = (None, Some(Asked::Form(form.into())));
    }

    /// An event moved or resized: a repeating one asks how far that reaches.
    pub fn change(&mut self, change: &CalendarChange, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = find(self.book.rows(), &change.id, &self.zone()) else {
            return;
        };
        let to = (change.start, change.end);
        if shown.row.repeat.is_some() {
            self.asked = Some(Asked::Change(shown, to));
        } else {
            self.move_to(&shown, to, SeriesScope::This, window, cx);
        }
    }

    fn move_to(
        &mut self,
        shown: &Shown,
        to: (i64, i64),
        scope: SeriesScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let zone = self.zone();
        let answer = change_times(&mut self.book, shown, to, scope, &zone);
        self.told(answer, format!("Could not move {}", shown.row.title), window, cx);
    }

    pub fn ask_delete(&mut self, shown: &Shown, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        if shown.row.repeat.is_some() {
            self.asked = Some(Asked::Delete(shown.clone()));
        } else {
            self.delete(shown, SeriesScope::This, window, cx);
        }
    }

    /// Deletes and says so, with a way to undo it.
    fn delete(&mut self, shown: &Shown, scope: SeriesScope, window: &mut Window, cx: &mut Context<Self>) {
        let title = shown.row.title.clone();
        let answer = delete(&mut self.book, shown, scope);
        let Some(gone) = self.told(answer, format!("Could not delete {title}"), window, cx) else {
            return;
        };
        let day = day_words(self.zone().day_at(shown.event.start), "EEEMMMd", locale(cx));
        let toast = match &gone {
            Deleted::Whole(row) if row.repeat.is_some() => {
                Toast::new(format!("Deleted {title}")).description("Every time it repeats went with it.")
            }
            Deleted::Whole(_) => Toast::new(format!("Deleted {title}")),
            Deleted::From(..) => Toast::new(format!("Deleted {title} from {day} on")),
            Deleted::One(..) => Toast::new(format!("Deleted {title} on {day}")),
        };
        let undo = Hand::new(cx).press(move |app, window, cx| {
            let answer = put_back(&mut app.book, &gone);
            if app
                .told(answer, format!("Could not bring {title} back"), window, cx)
                .is_some()
            {
                Toast::new(format!("{title} is back"))
                    .kind(ToastKind::Success)
                    .show(window, cx);
            }
        });
        toast
            .timeout(Duration::from_secs(8))
            .action("Undo", undo)
            .show(window, cx);
    }

    /// Answers an invitation for the person signed in.
    pub fn reply(&mut self, id: &str, answer: Reply, window: &mut Window, cx: &mut Context<Self>) {
        let answer = reply(&mut self.book, id, answer);
        self.told(answer, "Could not send the reply", window, cx);
    }

    /// The question of how far a repeating event's change reaches is answered.
    fn reach(&mut self, scope: SeriesScope, window: &mut Window, cx: &mut Context<Self>) {
        match self.asked.take() {
            Some(Asked::Change(shown, to)) => self.move_to(&shown, to, scope, window, cx),
            Some(Asked::Delete(shown)) => self.delete(&shown, scope, window, cx),
            other => self.asked = other,
        }
    }

    fn grid(&self) -> View {
        let first = Some(self.prefs.default_view).filter(|view| *view != View::Agenda);
        self.last_grid.or(first).unwrap_or(View::Week)
    }

    fn places(&self, place: Option<(View, Day)>, day: Day, hand: &Hand) -> [RailGroup; 2] {
        let agenda = place.is_some_and(|(view, _)| view == View::Agenda);
        let entry = |id: &'static str, label: &'static str, icon, words: &'static str, path: String| {
            let go = hand.go(path);
            RailEntry::new(id, label)
                .icon(icon)
                .description(words)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let grid = format!("{}/{day}", self.grid().id());
        [
            RailGroup::new(
                "calendar",
                [
                    entry(
                        "calendar",
                        "Calendar",
                        icons::CALENDAR_DAYS,
                        "Day, week and month",
                        grid,
                    )
                    .active(place.is_some() && !agenda),
                    entry(
                        "agenda",
                        "Agenda",
                        icons::LIST_TODO,
                        "The days ahead as lists",
                        format!("agenda/{day}"),
                    )
                    .active(agenda),
                ],
            ),
            RailGroup::new(
                "system",
                [entry(
                    "settings",
                    "Settings",
                    icons::SETTINGS,
                    "Views, hours, look",
                    "settings".into(),
                )],
            ),
        ]
    }

    fn commands(
        &self,
        places: &[RailGroup],
        agenda: bool,
        (day, today): (Day, Day),
        hand: &Hand,
        cx: &App,
    ) -> Vec<PaletteGroup> {
        let new = hand.act(|app, window, cx| app.ask_new(None, window, cx));
        let new = PaletteCommand::new("new-event", "New event", new).icon(icons::CALENDAR_PLUS);
        let views = View::GRIDS.map(|view| {
            let words = format!("Show the {}", view.id());
            let go = hand.act(move |app, _, _| app.show(view, day));
            PaletteCommand::new(format!("view-{}", view.id()), words, go).icon(icons::CALENDAR_DAYS)
        });
        let view = if agenda { View::Agenda } else { self.grid() };
        let to_today = hand.act(move |app, _, _| app.show(view, today));
        let to_today = PaletteCommand::new("today", "Go to today", to_today).icon(icons::CALENDAR_DAYS);
        let toggles = CalendarId::ALL.map(|calendar| {
            let off = self.prefs.hidden.contains(&calendar);
            let (verb, icon) = if off {
                ("Show", icons::EYE)
            } else {
                ("Hide", icons::EYE_OFF)
            };
            let turn = hand.act(move |app, _, cx| app.set_prefs(cx, |prefs| prefs.set_hidden(calendar, !off)));
            let words = format!("{verb} {}", calendar.name());
            PaletteCommand::new(format!("toggle-{}", calendar.id()), words, turn).icon(icon)
        });
        [
            PaletteGroup::new("Calendar", [new].into_iter().chain(views).chain([to_today])),
            PaletteGroup::new("Calendars", toggles),
        ]
        .into_iter()
        .chain(place_commands(places, cx).into_iter().map(|group| group.title("Go to")))
        .chain(demo_commands(hand, cx))
        .collect()
    }

    fn search(hand: &Hand) -> Search {
        let asked = hand.clone();
        Search::new("search", move |query, cx| {
            let (now, locale) = (now(cx), locale(cx).to_owned());
            let found = asked.read(cx, |app| {
                quick_search(app.book.rows(), query, now, &app.zone(), &locale)
            });
            Task::ready(Ok(found.into_iter().collect()))
        })
        .placeholder("Search events")
        .on_open(hand.hear(|app, hit: &SearchHit, _, _| {
            if let Some((id, day)) = hit.result.id.rsplit_once('|') {
                app.go(&format!("day/{day}"));
                app.open = Some(id.to_owned().into());
            }
        }))
        .on_see_all(hand.hear(|app, query: &SharedString, window, cx| {
            let query = query.clone();
            app.query.update(cx, |words, cx| words.set_value(query, window, cx));
            let today = app.today(cx);
            app.show(View::Agenda, today);
        }))
    }
}

impl Render for Calendar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let today = self.today(cx);
        let place = self.place(today);
        let day = place.map_or(today, |(_, day)| day);
        if let Some((view, _)) = place.filter(|(view, _)| *view != View::Agenda) {
            self.last_grid = Some(view);
        }
        // the mini month follows the day chosen elsewhere, and keeps a month turned to by its arrows
        if self.mini.1 != day {
            self.mini = (day, day);
        }
        let places = self.places(place, day, &hand);
        let agenda = place.is_some_and(|(view, _)| view == View::Agenda);
        let commands = self.commands(&places, agenda, (day, today), &hand, cx);
        let label = place.map_or("Not found", |(view, _)| view.label());

        let (home, account) = (hand.go(""), hand.clone());
        let first = home.clone();
        let rail = Rail::new("rail", "Calendar", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account));
        let trail = [
            Crumb::new("Calendar").on_click(move |_, window, cx| first(window, cx)),
            Crumb::new(label),
        ];
        let content = match place {
            Some((View::Agenda, day)) => pages::agenda::draw(self, day, &hand, window, cx).into_any_element(),
            Some((view, day)) => pages::grid::draw(self, view, day, &hand, window, cx).into_any_element(),
            None => {
                let home = hand.press(|app, _, _| app.go(""));
                let address = format!("#/{}", self.frame.path.join("/"));
                ShellPage::new()
                    .child(NotFound::new("missing", address).on_home(home))
                    .into_any_element()
            }
        };
        let asked = self.asked.as_ref().map(|asked| {
            let question = |action, shown: &Shown| {
                SeriesScopeDialog::new("scope", action, shown.row.title.clone())
                    .on_select(hand.hear(|app, scope: &SeriesScope, window, cx| app.reach(*scope, window, cx)))
                    .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None))
                    .into_any_element()
            };
            match asked {
                Asked::Form(form) => form.draw(self, today, &hand, window, cx).into_any_element(),
                Asked::Change(shown, _) => question(SeriesAction::Change, shown),
                Asked::Delete(shown) => question(SeriesAction::Delete, shown),
            }
        });
        gpui::div()
            .size_full()
            .child(
                Shell::new("calendar")
                    .rail(rail)
                    .top(TopBar::new("top").trail(trail).search(Self::search(&hand)))
                    .route(self.frame.path.join("/"))
                    .commands(commands)
                    .child(content),
            )
            .children(
                self.frame
                    .settings
                    .clone()
                    .map(|section| settings::draw(self, section, &hand, cx)),
            )
            .children(asked)
            .children(reset_question(&self.frame, &hand))
    }
}
