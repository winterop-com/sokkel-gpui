//! What stands around the pages: the rail with the cases and their sections, the palette, the
//! trail, the strip at the foot and the dialogs.

use gpui::{App, Context, IntoElement, Render, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    Crumb, Icon, NotFound, PaletteCommand, PaletteFilter, PaletteGroup, PaletteSearch, Rail, RailEntry, RailGroup,
    Shell, ShellPage, StatusItem, StatusLine, StatusTone, TopBar, icons, place_commands,
};
use tidevann_shared::backend::Saving;
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Casework, Hand, Place};
use crate::dialogs::{self, Asked};
use crate::format::Clock;
use crate::model::{Case, CaseStatus, ME};
use crate::search::{address, search};
use crate::{pages, settings};

/// The sections of a case, in the order the rail lists them; the first is the case's own address.
pub const SECTIONS: [(&str, &str, Icon); 9] = [
    ("", "Overview", icons::LAYOUT_DASHBOARD),
    ("entities", "Entities", icons::BOXES),
    ("evidence", "Evidence", icons::FILE_SEARCH),
    ("graph", "Graph", icons::NETWORK),
    ("timeline", "Timeline", icons::HISTORY),
    ("map", "Map", icons::MAP),
    ("notes", "Notes", icons::BOOK_OPEN_TEXT),
    ("sources", "Sources", icons::RADAR),
    ("report", "Report", icons::SCALE),
];

impl Casework {
    /// A case in the rail, its sections folded under it.
    fn case_entry(&self, row: &Case, here: Option<&str>, hand: &Hand) -> RailEntry {
        let unreviewed = self.desk.view(&row.id).map_or(0, |view| view.unreviewed());
        let counted = |entry: RailEntry| match unreviewed {
            0 => entry,
            count => entry.count(count),
        };
        let to = |entry: RailEntry, path: String| {
            let go = hand.go(path);
            entry.on_go(move |_, window, cx| go(window, cx))
        };
        let (icon, says) = match row.status {
            CaseStatus::Closed => (icons::FOLDER_OPEN, "Closed".to_owned()),
            CaseStatus::Review => (icons::BRIEFCASE_BUSINESS, "In review".to_owned()),
            CaseStatus::Open => (icons::BRIEFCASE_BUSINESS, format!("Lead {}", row.lead)),
        };
        let sections = SECTIONS[1..].iter().map(|(section, label, icon)| {
            let entry = RailEntry::new(format!("case-{}-{section}", row.id), *label)
                .icon(*icon)
                .keywords([row.name.clone()])
                .active(here == Some(section));
            let entry = to(entry, format!("cases/{}/{section}", row.id));
            if *section == "evidence" { counted(entry) } else { entry }
        });
        let entry = RailEntry::new(format!("case-{}", row.id), row.name.clone())
            .icon(icon)
            .description(says)
            .keywords(row.tags.iter().cloned())
            .active(here == Some(""))
            .entries(sections.collect::<Vec<_>>());
        counted(to(entry, format!("cases/{}", row.id)))
    }

    fn places(&self, place: &Place, hand: &Hand) -> [RailGroup; 3] {
        let entry = |id: &'static str, label: &'static str, says: &'static str, icon, active| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .description(says)
                .icon(icon)
                .active(active)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let mut cases: Vec<_> = self.desk.cases.rows().iter().collect();
        cases.sort_by_key(|row| (row.status == CaseStatus::Closed, std::cmp::Reverse(row.updated)));
        let cases = cases.into_iter().map(|row| {
            let here = match place {
                Place::Case(view, section) if view.row.id == row.id => Some(*section),
                _ => None,
            };
            self.case_entry(row, here, hand)
        });
        let (all, found) = (matches!(place, Place::Cases), matches!(place, Place::Search));
        [
            RailGroup::new(
                "desk",
                [
                    entry("cases", "Cases", "Every case", icons::BRIEFCASE_BUSINESS, all),
                    entry("search", "Search", "Across every case", icons::SEARCH, found),
                ],
            ),
            RailGroup::new("cases", cases.collect::<Vec<_>>()).title("Cases"),
            RailGroup::new(
                "system",
                [entry(
                    "settings",
                    "Settings",
                    "Collectors, report, look",
                    icons::SETTINGS,
                    false,
                )],
            ),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let new = hand.act(|app, window, cx| app.asked = Some(Asked::case(window, cx)));
        let collecting = self.prefs.collecting;
        let turn = hand.act(move |app, _, _| app.set_prefs(|prefs| prefs.collecting = !collecting));
        let turn = match collecting {
            true => PaletteCommand::new("pause", "Pause the collectors", turn).icon(icons::PAUSE),
            false => PaletteCommand::new("resume", "Resume the collectors", turn).icon(icons::PLAY),
        };
        let own = [PaletteCommand::new("new-case", "New case", new).icon(icons::PLUS), turn];
        let places = place_commands(places, cx).into_iter().map(|group| group.title("Go to"));
        [PaletteGroup::new("Casework", own).rank(1)]
            .into_iter()
            .chain(places)
            .chain(demo_commands(hand, cx))
            .collect()
    }

    fn trail(&self, place: &Place, hand: &Hand) -> Vec<Crumb> {
        let up = |label: SharedString, path: String| {
            let go = hand.go(path);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let home = up("Casework".into(), "cases".to_owned());
        let (view, section) = match place {
            Place::Cases => return vec![home, Crumb::new("Cases")],
            Place::Search => return vec![home, Crumb::new("Search")],
            Place::Nowhere => return vec![home, Crumb::new("Not found")],
            Place::Case(view, section) => (view, *section),
        };
        if section.is_empty() {
            return vec![home, Crumb::new(view.row.name.clone())];
        }
        let case = up(view.row.name.clone(), format!("cases/{}", view.row.id));
        let label = SECTIONS.iter().find(|one| one.0 == section).map_or("", |one| one.1);
        match self.item().filter(|_| section == "notes") {
            Some(note) => {
                let title = view.note(&note).map_or("Not found".into(), |note| note.title.clone());
                let notes = up(label.into(), format!("cases/{}/notes", view.row.id));
                vec![home, case, notes, Crumb::new(title)]
            }
            None => vec![home, case, Crumb::new(label)],
        }
    }

    fn foot(&self, clock: &Clock) -> StatusLine {
        let line = match self.prefs.collecting {
            true => StatusLine::new()
                .live()
                .tone(StatusTone::Live)
                .note(format!("Collecting, last run {}", clock.ago(self.desk.last_run()))),
            false => StatusLine::new().note("Collectors paused"),
        };
        let unreviewed = self.desk.captures.rows().iter().filter(|capture| !capture.reviewed);
        let saving = match self.frame.saving() {
            Saving::Saved => "All changes saved".to_owned(),
            Saving::Saving => "Saving".to_owned(),
            Saving::Failed(why) => format!("Not saved: {why}"),
        };
        let item = |count: usize, label: &'static str| StatusItem::new(count.to_string()).label(label);
        line.item(item(self.desk.collecting().count(), "sources collecting"))
            .item(item(unreviewed.count(), "not reviewed"))
            .item(StatusItem::new(saving))
    }

    /// What the palette finds in the cases as it is typed in.
    fn finder(hand: &Hand) -> PaletteSearch {
        let desk = hand.clone();
        PaletteSearch::new(move |typed, cx| {
            let clock = Clock::read(cx);
            let groups = desk
                .read(cx, |app| search(&app.desk, typed, &clock))
                .unwrap_or_default();
            let found = groups.into_iter().map(|group| {
                let commands = group.results.into_iter().map(|result| {
                    let command = PaletteCommand::new(result.id.clone(), result.title, desk.go(address(&result.id)));
                    let command = match result.detail {
                        Some(detail) => command.detail(detail),
                        None => command,
                    };
                    command.icon(result.icon)
                });
                PaletteGroup::new(group.title, commands.collect::<Vec<_>>())
            });
            Task::ready(Ok(found.collect()))
        })
        .least(2)
        .on_see_all(hand.hear(|app, query: &SharedString, _, _| app.go(&format!("search/{query}"))))
    }
}

impl Render for Casework {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.mount(cx);
        let hand = Hand::new(cx);
        let place = self.place();
        let places = self.places(&place, &hand);
        let commands = self.commands(&places, &hand, cx);
        let trail = self.trail(&place, &hand);

        let item = self.item();
        let panel = match (&place, item) {
            (Place::Case(view, "entities" | "map"), Some(item)) => {
                Some(pages::entity::panel(self, view, &item, &hand, window, cx))
            }
            (Place::Case(view, "evidence"), Some(item)) => {
                Some(pages::capture::panel(self, view, &item, &hand, window, cx))
            }
            _ => None,
        };
        let page = match &place {
            Place::Cases => pages::cases::draw(self, &hand, cx).into_any_element(),
            Place::Search => pages::search::draw(self, &hand, window, cx).into_any_element(),
            Place::Case(view, section) => pages::draw(self, view, section, &hand, window, cx),
            Place::Nowhere => {
                let home = hand.press(|app, _, _| app.go("cases"));
                let missing = NotFound::new("missing", format!("#/{}", self.frame.path.join("/"))).on_home(home);
                ShellPage::new().child(missing).into_any_element()
            }
        };

        // the search page's address follows what is typed there, which is not going to another page
        let route = match place {
            Place::Search => "search".to_owned(),
            _ => self.frame.path.join("/"),
        };
        let (home, account) = (hand.go("cases"), hand.clone());
        let rail = Rail::new("rail", "Casework", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, ME, &account));
        let finder = Self::finder(&hand);
        let mut shell = Shell::new("casework")
            .rail(rail)
            .top(TopBar::new("top").trail(trail))
            .foot(self.foot(&Clock::read(cx)))
            .route(route)
            .commands(commands)
            .palette(|palette| palette.filter(PaletteFilter::Terms).search(finder));
        if let Some(panel) = panel {
            shell = shell.panel(panel);
        }
        let section = self.frame.settings.clone();
        let settings = section.map(|section| settings::draw(self, section, &hand, cx));
        div()
            .size_full()
            .child(shell.child(page))
            .children(settings)
            .children(dialogs::draw(self, &hand, cx))
            .children(reset_question(&self.frame, &hand))
    }
}
