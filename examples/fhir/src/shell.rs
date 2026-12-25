//! What stands around the pages: the rail, the trail, the palette, the keys and the foot.

use gpui::{App, Context, IntoElement, Render, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    CommandPalette, Crumb, NotFound, PaletteCommand, PaletteFoot, PaletteGroup, PaletteSearch, Rail, RailEntry,
    RailGroup, SearchGroup, SearchHit, SearchResult, Shell, ShellPage, Shortcut, ShortcutGroup, StatusItem, StatusLine,
    TopBar, icons, listen, place_commands,
};
use tidevann_shared::{Demo as _, MARK, account_menu, demo_commands, reset_question};

use crate::app::{Fhir, Hand, Place};
use crate::data::server::{ME, SERVER_ADDRESS, SERVER_NAME};
use crate::data::types::TYPE_NAMES;
use crate::pages::{cql, fhirpath, overview, panel, resource, resources, search};
use crate::settings;
use crate::ui::title_of;

pub const NAME: &str = "FHIR Workbench";

/// How many resources of a type the palette lists.
const MOST_FOUND: usize = 6;

impl Fhir {
    fn places(&self, hand: &Hand) -> [RailGroup; 3] {
        let place = self.place();
        let rows = self.backend.resources.rows();
        let held = |kind: &str| rows.iter().filter(|row| row.kind == kind).count();
        let entry = |id: SharedString, label: &'static str, path: &str, active: bool| {
            let go = hand.go(path);
            RailEntry::new(id, label)
                .active(active)
                .on_go(move |_, window, cx| go(window, cx))
        };
        let types = TYPE_NAMES.map(|kind| {
            let active = matches!(place, Place::Listing(shown) | Place::Resource(shown, _) if shown == kind);
            let path = format!("resources/{kind}");
            entry(format!("resources-{kind}").into(), kind, &path, active).count(held(kind))
        });
        let server = [
            entry("overview".into(), "Overview", "", place == Place::Overview)
                .description("What the server holds")
                .icon(icons::LAYOUT_DASHBOARD),
            entry("resources".into(), "Resources", "resources/Patient", false)
                .description("Read and edit as JSON")
                .icon(icons::DATABASE)
                .entries(types),
        ];
        let library = matches!(place, Place::Libraries | Place::Library(_));
        let tools = [
            entry(
                "fhirpath".into(),
                "FHIRPath",
                "fhirpath",
                matches!(place, Place::FhirPath(_)),
            )
            .description("Evaluate expressions")
            .icon(icons::BRACES),
            entry("cql".into(), "CQL", "cql", library)
                .description("Libraries in versions")
                .icon(icons::FILE_CODE_2)
                .count(held("Library")),
            entry("search".into(), "Search", "search", place == Place::Search)
                .description("By search parameters")
                .icon(icons::SEARCH)
                .keywords(["query", "find"]),
        ];
        let settings = entry("settings".into(), "Settings", "settings", false)
            .description("Look, editors, demo server")
            .icon(icons::SETTINGS)
            .keywords(["preferences", "theme"]);
        [
            RailGroup::new("server", server),
            RailGroup::new("tools", tools).title("Tools"),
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
            .foot(move |room, _, _| account_menu(room, ME, &account).location(SERVER_ADDRESS))
    }

    fn trail(&self, hand: &Hand) -> Vec<Crumb> {
        let to = |label: &str, path: &str| {
            let go = hand.go(path);
            Crumb::new(label.to_owned()).on_click(move |_, window, cx| go(window, cx))
        };
        let own = match self.place() {
            Place::Overview => vec![Crumb::new("Overview")],
            Place::Listing(kind) => vec![to("Resources", "resources/Patient"), Crumb::new(kind)],
            Place::Resource(kind, id) => vec![
                to("Resources", "resources/Patient"),
                to(kind, &format!("resources/{kind}")),
                match id.as_str() {
                    "new" => Crumb::new("New"),
                    _ => Crumb::new(id).code(),
                },
            ],
            Place::FhirPath(_) => vec![Crumb::new("FHIRPath")],
            Place::Libraries => vec![Crumb::new("CQL")],
            Place::Library(id) => vec![to("CQL", "cql"), Crumb::new(id).code()],
            Place::Search => vec![Crumb::new("Search")],
            Place::Missing => vec![Crumb::new("Not found")],
        };
        [to(SERVER_NAME, "").code()].into_iter().chain(own).collect()
    }

    fn commands(&self, hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let new = TYPE_NAMES.map(|kind| {
            let go = hand.go(format!("resources/{kind}/new"));
            PaletteCommand::new(format!("new-{kind}"), format!("New {kind}"), go).icon(icons::DATABASE)
        });
        let pages = place_commands(&self.places(hand), cx).into_iter();
        pages
            .map(|group| group.title("Pages"))
            .chain([PaletteGroup::new("Actions", new)])
            .chain(demo_commands(hand, cx))
            .collect()
    }

    /// The resources whose title or id holds the words, some of each type.
    fn find(&self, words: &str) -> Vec<SearchGroup> {
        let asked = words.trim().to_lowercase();
        let rows = self.backend.resources.rows();
        let groups = TYPE_NAMES.map(|kind| {
            let found = rows
                .iter()
                .filter(|row| row.kind == kind && resources::holds(row, &asked));
            let found = found.take(MOST_FOUND).map(|row| {
                SearchResult::new(row.id.clone(), title_of(&row.resource))
                    .meta(SharedString::from(row.id.clone()))
                    .icon(icons::DATABASE)
            });
            SearchGroup::new(kind, kind, found)
        });
        groups.into()
    }

    /// What the foot says, on the pages that report their own state.
    fn foot(&self, cx: &App) -> Option<StatusLine> {
        let (note, unsaved) = match self.place() {
            Place::Resource(..) => self.resource_foot(cx)?,
            Place::Library(_) => self.library_foot()?,
            Place::FhirPath(_) => (self.playground_foot(), false),
            _ => return None,
        };
        let line = StatusLine::new().note(note);
        Some(if unsaved {
            line.item(StatusItem::new("unsaved").label("edit"))
        } else {
            line
        })
    }

    fn keys(&self, hand: &Hand) -> Vec<Shortcut> {
        let save = match self.place() {
            Place::Resource(..) => hand.act(Fhir::save_resource),
            Place::Library(_) => return vec![saves(hand.act(|app, window, cx| app.save_library(None, window, cx)))],
            _ => return Vec::new(),
        };
        vec![saves(save)]
    }
}

fn saves(act: impl Fn(&mut Window, &mut App) + 'static) -> Shortcut {
    Shortcut::new("mod-s", act).in_fields()
}

/// The editors' own keys, for the list of keys.
fn editor_keys() -> ShortcutGroup {
    ShortcutGroup::new(
        "Editors",
        [
            ("mod-s", "Save the resource or library"),
            ("mod-enter", "Evaluate the expression"),
            ("enter", "Run the search"),
        ],
    )
}

/// What the palette says and searches beside its commands.
fn dress(hand: &Hand) -> impl FnOnce(CommandPalette) -> CommandPalette + 'static {
    let (reads, opens) = (hand.clone(), hand.clone());
    move |palette| {
        let ask = move |words: &SharedString, cx: &mut App| {
            let found = reads.read(cx, |app| app.find(words));
            Task::ready(Ok(found.unwrap_or_default()))
        };
        let open = opens.hear(|app, hit: &SearchHit, _, _| app.go(&format!("resources/{}", hit.result.id)));
        palette
            .placeholder("Go to a page, find a resource")
            .foot(PaletteFoot::new().mark(MARK).name(NAME))
            .search(PaletteSearch::results(ask, open).least(2))
    }
}

fn gone(address: String, hand: &Hand) -> ShellPage {
    ShellPage::new().child(NotFound::new("gone", address).on_home(hand.press(|app, _, _| app.go(""))))
}

impl Render for Fhir {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        self.arrive(window, cx);
        listen("keys", self.keys(&hand), window, cx);

        let panel = panel::draw(self, &hand, window, cx);
        let blank = || div().into_any_element();
        let content = match self.place() {
            Place::Overview => overview::draw(self, &hand, cx).into_any_element(),
            Place::Listing(kind) => resources::draw(self, kind, &hand, cx).into_any_element(),
            Place::Resource(..) => {
                let page = self.resource.as_ref();
                page.map_or_else(blank, |open| resource::draw(self, open, &hand, cx).into_any_element())
            }
            Place::FhirPath(_) => fhirpath::draw(self, &hand).into_any_element(),
            Place::Libraries => cql::libraries(self, &hand, cx).into_any_element(),
            Place::Library(_) => {
                let page = self.library.as_ref();
                page.map_or_else(blank, |open| {
                    cql::draw(self, open, &hand, window, cx).into_any_element()
                })
            }
            Place::Search => search::draw(self, &hand, cx).into_any_element(),
            Place::Missing => gone(self.frame.path.join("/"), &hand).into_any_element(),
        };
        let mut shell = Shell::new("fhir")
            .rail(self.rail(&hand))
            .top(TopBar::new("top").trail(self.trail(&hand)))
            .route(self.frame.path.join("/"))
            .commands(self.commands(&hand, cx))
            .shortcut_groups([editor_keys()])
            .palette(dress(&hand));
        if let Some(panel) = panel {
            shell = shell.panel(panel);
        }
        if let Some(foot) = self.foot(cx) {
            shell = shell.foot(foot);
        }
        let settings = self.frame.settings.clone();
        let settings = settings.map(|section| settings::draw(self, section, &hand, cx));
        div()
            .size_full()
            .child(shell.child(content))
            .children(settings)
            .children(self.resource.as_ref().and_then(|open| resource::question(open, &hand)))
            .children(search::naming(self, &hand, cx))
            .children(reset_question(&self.frame, &hand))
    }
}
