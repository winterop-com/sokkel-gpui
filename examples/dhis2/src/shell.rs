//! What stands around the pages: the rail, the trail, the server's menu, the palette and the foot.

use gpui::{App, Context, IntoElement, Render, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    CommandPalette, Crumb, Icon, MenuItem, NotFound, PaletteCommand, PaletteFoot, PaletteGroup, PaletteSearch, Rail,
    RailEntry, RailGroup, SearchGroup, SearchHit, SearchResult, ServerMenu, ServerState, Shell, ShellPage, StatusLine,
    TopBar, icons, place_commands,
};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Hand, NAME, Open, Place, Workbench};
use crate::data::metadata::{data_elements, org_units};
use crate::data::server::{ME, SERVER};
use crate::data::versions::{VERSIONS, names_of};
use crate::pages::{
    data_elements as elements, functions, indicator, indicators, org_units as units, program_rules, validation_rule,
    validation_rules,
};
use crate::settings;

/// How many rows of a kind the palette lists.
const MOST_FOUND: usize = 6;

/// A group of what the palette finds: the rows with the words asked for in one of their texts.
fn found<'a>(
    page: &'static str,
    title: &'static str,
    icon: Icon,
    asked: &str,
    rows: impl Iterator<Item = [&'a str; 3]>,
) -> SearchGroup {
    let rows = rows.filter(|texts| texts.iter().any(|text| text.to_lowercase().contains(asked)));
    let rows = rows.take(MOST_FOUND).map(|[id, name, _]| {
        SearchResult::new(id.to_owned(), name.to_owned())
            .meta(SharedString::from(id.to_owned()))
            .icon(icon)
    });
    SearchGroup::new(page, title, rows)
}

impl Workbench {
    fn places(&self, hand: &Hand) -> [RailGroup; 3] {
        let place = self.place();
        let entry = |id: &'static str, label: &'static str, active: bool| {
            let go = hand.go(id);
            RailEntry::new(id, label)
                .active(active)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let expressions = [
            entry(
                "indicators",
                "Indicators",
                matches!(place, Place::Indicators | Place::Indicator(_) | Place::Missing),
            )
            .description("Numerators over denominators")
            .icon(icons::CALCULATOR)
            .keywords(["expression"]),
            entry(
                "validation-rules",
                "Validation rules",
                matches!(place, Place::ValidationRules | Place::ValidationRule(_)),
            )
            .description("What the data must hold to")
            .icon(icons::SHIELD_CHECK)
            .keywords(["violations"]),
            entry(
                "program-rules",
                "Program rules",
                matches!(place, Place::ProgramRules(_)),
            )
            .description("How a form reacts as it is filled")
            .icon(icons::GIT_BRANCH)
            .keywords(["condition", "action"]),
        ];
        let metadata = [
            entry(
                "data-elements",
                "Data elements",
                matches!(place, Place::DataElements(_)),
            )
            .description("What is reported")
            .icon(icons::DATABASE),
            entry("org-units", "Organization units", matches!(place, Place::OrgUnits(_)))
                .description("Where it is reported from")
                .icon(icons::NETWORK)
                .keywords(["hierarchy", "places"]),
            entry("functions", "Functions", place == Place::Functions)
                .description("What the server version knows")
                .icon(icons::SQUARE_FUNCTION)
                .keywords(["variables", "version"]),
        ];
        let settings = entry("settings", "Settings", false)
            .description("Look, server, demo data")
            .icon(icons::SETTINGS)
            .keywords(["preferences", "theme", "version"]);
        [
            RailGroup::new("expressions", expressions),
            RailGroup::new("metadata", metadata).title("Metadata"),
            RailGroup::new("system", [settings]),
        ]
    }

    fn rail(&self, hand: &Hand) -> Rail {
        let (home, account) = (hand.go(""), hand.clone());
        Rail::new("rail", NAME, self.places(hand))
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, ME, &account).location(SERVER.1))
    }

    fn trail(&self, hand: &Hand) -> Vec<Crumb> {
        let to = |label: &'static str, path: &str| {
            let go = hand.go(path);
            Crumb::new(label).on_click(move |_, window, cx| go(window, cx))
        };
        let opened = |title: &'static str, path: &str, name: Option<&String>| match name {
            Some(name) => vec![to(title, path), Crumb::new(name.clone())],
            None => vec![Crumb::new(title)],
        };
        let own = match self.place() {
            Place::Indicators => vec![Crumb::new("Indicators")],
            Place::Indicator(id) => opened(
                "Indicators",
                "indicators",
                self.indicators.get(&id).map(|one| &one.name),
            ),
            Place::ValidationRules => vec![Crumb::new("Validation rules")],
            Place::ValidationRule(id) => {
                let name = self.validation_rules.get(&id).map(|one| &one.name);
                opened("Validation rules", "validation-rules", name)
            }
            Place::ProgramRules(_) => vec![Crumb::new("Program rules")],
            Place::DataElements(_) => vec![Crumb::new("Data elements")],
            Place::OrgUnits(_) => vec![Crumb::new("Organization units")],
            Place::Functions => vec![Crumb::new("Functions")],
            Place::Missing => vec![Crumb::new("Not found")],
        };
        [to("larkspur", "").code()].into_iter().chain(own).collect()
    }

    fn server(&self, hand: &Hand) -> ServerMenu {
        let names = names_of(self.version);
        let versions = VERSIONS.map(|version| {
            let run = hand.press(move |app, _, cx| app.run_as(version, cx));
            MenuItem::radio(version, version == self.version, run)
        });
        let known = hand.go("functions");
        let known = MenuItem::action("What this version knows", move |_, window, cx| known(window, cx));
        ServerMenu::new("server", SERVER.0, ServerState::Up)
            .version(self.version)
            .fact(SERVER.1)
            .fact(format!(
                "Knows {} functions and {} program variables",
                names.functions.len(),
                names.variables.len()
            ))
            .fact("Simulated: every value is made in the page")
            .item(MenuItem::sub("Server version", versions).icon(icons::LIST_CHECKS))
            .item(known.icon(icons::SQUARE_FUNCTION))
    }

    fn commands(&self, hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let versions = VERSIONS.map(|version| {
            let run = hand.act(move |app, _, cx| app.run_as(version, cx));
            PaletteCommand::new(format!("version-{version}"), format!("Run as {version}"), run)
                .icon(icons::SQUARE_FUNCTION)
                .code(version)
                .keywords(["version", "server"])
        });
        let pages = place_commands(&self.places(hand), cx).into_iter();
        pages
            .map(|group| group.title("Pages"))
            .chain([PaletteGroup::new("Server version", versions).verb("Switch")])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    /// What holds the words, some of each kind.
    fn find(&self, words: &str) -> Vec<SearchGroup> {
        let asked = words.trim().to_lowercase();
        let indicators = self.indicators.rows().iter();
        let indicators = indicators.map(|one| [one.id.as_str(), &one.name, &one.code]);
        let rules = self.validation_rules.rows().iter();
        let rules = rules.map(|one| [one.id.as_str(), &one.name, &one.code]);
        let program = self.program_rules.rows().iter();
        let program = program.map(|one| [one.id.as_str(), one.name.as_str(), ""]);
        let elements = data_elements().into_iter();
        let elements = elements.map(|one| [one.id.as_str(), &one.name, &one.code]);
        let units = org_units().iter().map(|one| [one.id.as_str(), &one.name, &one.code]);
        vec![
            found("indicators", "Indicators", icons::CALCULATOR, &asked, indicators),
            found(
                "validation-rules",
                "Validation rules",
                icons::SHIELD_CHECK,
                &asked,
                rules,
            ),
            found("program-rules", "Program rules", icons::GIT_BRANCH, &asked, program),
            found("data-elements", "Data elements", icons::DATABASE, &asked, elements),
            found("org-units", "Organization units", icons::NETWORK, &asked, units),
        ]
    }

    fn page(&self, hand: &Hand, window: &mut Window, cx: &App) -> gpui::AnyElement {
        match (self.place(), &self.open) {
            (Place::Indicators, Open::Listing(listing)) => {
                indicators::draw(self, listing, hand, window, cx).into_any_element()
            }
            (Place::Indicator(_), _) => indicator::draw(self, hand, window, cx).into_any_element(),
            (Place::ValidationRules, Open::Listing(listing)) => {
                validation_rules::draw(self, listing, hand, window, cx).into_any_element()
            }
            (Place::ValidationRule(_), _) => validation_rule::draw(self, hand, window, cx).into_any_element(),
            (Place::ProgramRules(_), _) => program_rules::draw(self, hand, window, cx).into_any_element(),
            (Place::DataElements(id), Open::Listing(listing)) => {
                elements::draw(self, id.as_deref(), listing, hand, window, cx).into_any_element()
            }
            (Place::OrgUnits(id), Open::Hierarchy(page)) => {
                units::draw(id.as_deref(), page, hand, window, cx).into_any_element()
            }
            (Place::Functions, Open::Listing(listing)) => {
                functions::draw(self, listing, hand, window, cx).into_any_element()
            }
            _ => ShellPage::new()
                .child(NotFound::new("gone", self.frame.path.join("/")).on_home(hand.press(|app, _, _| app.go(""))))
                .into_any_element(),
        }
    }
}

/// What the palette says and searches beside its commands.
fn dress(hand: &Hand) -> impl FnOnce(CommandPalette) -> CommandPalette + 'static {
    let (reads, opens) = (hand.clone(), hand.clone());
    move |palette| {
        let ask = move |words: &SharedString, cx: &mut App| {
            let found = reads.read(cx, |app| app.find(words));
            Task::ready(Ok(found.unwrap_or_default()))
        };
        let open = opens.hear(|app, hit: &SearchHit, _, _| {
            app.go(&format!("{}/{}", hit.kind, hit.result.id));
        });
        palette
            .placeholder("Go to a page, find an indicator, a rule or a data element")
            .foot(PaletteFoot::new().mark(MARK).name(NAME))
            .search(PaletteSearch::results(ask, open).least(2))
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        self.arrive(window, cx);

        let page = self.page(&hand, window, cx);
        let mut shell = Shell::new("dhis2")
            .rail(self.rail(&hand))
            .top(TopBar::new("top").trail(self.trail(&hand)).action(self.server(&hand)))
            .route(self.frame.path.join("/"))
            .commands(self.commands(&hand, cx))
            .palette(dress(&hand));
        if let Some(note) = self.foot(cx) {
            shell = shell.foot(StatusLine::new().note(note));
        }
        let settings = self.frame.settings.clone();
        let settings = settings.map(|section| settings::draw(self, section, &hand, cx));
        div()
            .size_full()
            .child(shell.child(page))
            .children(settings)
            .children(indicator::question(self, &hand))
            .children(validation_rule::question(self, &hand))
            .children(program_rules::question(self, &hand))
            .children(reset_question(&self.frame, &hand))
    }
}
