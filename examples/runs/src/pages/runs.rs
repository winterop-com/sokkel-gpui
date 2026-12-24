//! Every run, newest first: searched, filtered, sorted and kept as saved views; a run opens beside
//! the list or on its page.

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{AnyElement, App, Entity, SharedString, prelude::*};
use sokkel_gpui::{
    Button, Chip, ControlSize, Day, FilterBar, FilterField, FilterType, FilterValue, InputState, Menu, MenuItem,
    PageHeader, SavedView, SavedViews, SearchField, SelectOption, Table, TableLayout, filter_rows, icons, row,
    status_look,
};

use crate::console::{Console, Hand, LiveRun};
use crate::model::{ListSetup, PEOPLE, PROJECTS, RunView, STATES, counted, day_of, js_round};
use crate::parts::{run_columns, run_menu};

/// How the listing stands: its search, its setup and the view that came from, and what is chosen.
pub struct Listing {
    pub search: Entity<InputState>,
    pub setup: ListSetup,
    pub view: Option<String>,
    pub selected: Vec<SharedString>,
}

impl Listing {
    pub fn new(search: Entity<InputState>) -> Self {
        Self {
            search,
            setup: ListSetup::default(),
            view: Some("all".to_owned()),
            selected: Vec::new(),
        }
    }
}

fn fields(console: &Console, cx: &App) -> Vec<FilterField<LiveRun>> {
    let set = |word: String| FilterValue::Set(vec![word.into()]);
    let named = |word: &str| SelectOption::new(word.to_owned(), word.to_owned());
    let own = console.backend.jobs.iter().map(|job| job.id.clone());
    let jobs: BTreeSet<String> = own.chain(console.runs.iter().map(|run| run.run.job.clone())).collect();
    let people = PEOPLE.iter().map(|one| one.word()).chain(["schedule"]);
    vec![
        FilterField::new("job", "Job", FilterType::Set, move |run: &LiveRun| {
            set(run.run.job.clone())
        })
        .options(jobs.iter().map(|job| named(job))),
        FilterField::new("state", "State", FilterType::Set, move |run: &LiveRun| {
            set(run.at.state.word().to_owned())
        })
        .options(STATES.map(|state| {
            let look = status_look(state.word(), cx);
            named(state.word()).row(move || Chip::look(state.word(), look.clone()).no_dot())
        })),
        FilterField::new("project", "Project", FilterType::Set, move |run: &LiveRun| {
            set(run.run.project.word().to_owned())
        })
        .options(PROJECTS.map(|project| named(project.word()))),
        FilterField::new("by", "Started by", FilterType::Set, move |run: &LiveRun| {
            set(run.run.by.word().to_owned())
        })
        .options(people.map(named)),
        FilterField::new("step", "Step", FilterType::Text, |run: &LiveRun| {
            FilterValue::Text(run.at.step.clone().unwrap_or_default().into())
        }),
        FilterField::new("started", "Started", FilterType::Date, |run: &LiveRun| {
            Day::parse(&day_of(run.run.created)).map_or(FilterValue::None, FilterValue::Day)
        }),
        FilterField::new("duration", "Duration", FilterType::Number, |run: &LiveRun| {
            FilterValue::Number(js_round(run.at.duration as f64 / 1000.0))
        })
        .unit("s"),
    ]
}

fn views(console: &Console, hand: &Hand) -> SavedViews<ListSetup> {
    let listing = &console.list;
    let views = console.backend.views.iter().map(|view| {
        let shown = SavedView::new(view.id.clone(), view.name.clone(), view.state.clone());
        if view.locked { shown.locked() } else { shown }
    });
    let chosen = listing.view.clone().map(SharedString::from);
    SavedViews::new("views", views, chosen, listing.setup.clone())
        .on_change(hand.hear(|console, view: &SavedView<ListSetup>, _, _| {
            console.list.view = Some(view.id.to_string());
            console.list.setup = view.state.clone();
        }))
        .on_save(hand.hear(|console, view: &SavedView<ListSetup>, _, _| {
            if let Some(kept) = console.backend.views.iter_mut().find(|kept| kept.id == *view.id) {
                kept.state = view.state.clone();
            }
        }))
        .on_save_new({
            let hand = hand.clone();
            move |state, name, window, cx| {
                let (state, name) = (state.clone(), name.to_string());
                let save = hand.act(move |console, _, _| {
                    let id = format!("view-{}-{}", console.now(), console.backend.views.len());
                    console.list.view = Some(id.clone());
                    console.backend.views.push(RunView {
                        id,
                        name: name.clone(),
                        state: state.clone(),
                        locked: false,
                    });
                });
                save(window, cx);
            }
        })
        .on_rename({
            let hand = hand.clone();
            move |view, name, window, cx| {
                let (id, name) = (view.id.clone(), name.to_string());
                let rename = hand.act(move |console, _, _| {
                    if let Some(kept) = console.backend.views.iter_mut().find(|kept| kept.id == *id) {
                        kept.name = name.clone();
                    }
                });
                rename(window, cx);
            }
        })
        .on_delete(hand.hear(|console, view: &SavedView<ListSetup>, _, _| {
            console.backend.views.retain(|kept| kept.id != *view.id);
            console.list.view = Some("all".to_owned());
            console.list.setup = ListSetup::default();
        }))
}

pub fn draw(console: &Console, hand: &Hand, cx: &App) -> [AnyElement; 2] {
    let listing = &console.list;
    let prefs = console.prefs();
    let fields = Rc::new(fields(console, cx));
    let query = listing.search.read(cx).value().trim().to_lowercase();
    let shown = filter_rows(&console.runs, &listing.setup.filters, &fields)
        .into_iter()
        .filter(|run| {
            let words = format!("{} {} {}", run.run.id, run.run.job, run.run.project.word());
            words.contains(&query)
        });
    let shown: Vec<LiveRun> = shown.cloned().collect();

    let quick: Vec<MenuItem> = console
        .backend
        .jobs
        .iter()
        .filter(|job| !job.paused)
        .map(|job| {
            let id = job.id.clone();
            let start = hand.act(move |console, window, cx| console.run_now(&id, window, cx));
            MenuItem::action(job.id.clone(), move |_, window, cx| start(window, cx)).into()
        })
        .collect();
    let none = quick.is_empty();
    let run_a_job = Menu::new("run-a-job", quick)
        .align(sokkel_gpui::Align::End)
        .trigger(move |menu, _, cx| {
            Button::new("run-a-job", "Run a job")
                .size(ControlSize::Sm)
                .icon(icons::PLAY)
                .chevron()
                .disabled(none)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        });
    let header = PageHeader::new("header", "Runs")
        .count(counted(console.runs.len() as i64, "run"))
        .action(views(console, hand))
        .action(run_a_job);

    let search = SearchField::new(&listing.search).placeholder("Search");
    let bar = FilterBar::new("filters", fields)
        .filters(listing.setup.filters.clone())
        .on_change(hand.hear(|console, filters: &[sokkel_gpui::Filter], _, _| {
            console.list.setup.filters = filters.to_vec();
        }));
    let (menus, opens) = (hand.clone(), hand.clone());
    let table = Table::new(
        "runs",
        "Runs",
        shown,
        |run: &LiveRun| run.run.id.clone().into(),
        run_columns(prefs.times, false),
    )
    .fill()
    .row_words(|rows| counted(rows as i64, "run"))
    .search(search)
    .toolbar(bar)
    .layout(listing.setup.layout.clone())
    .on_layout(hand.hear(|console, layout: &TableLayout, _, _| {
        console.list.setup.layout = layout.clone();
    }))
    .selected(listing.selected.clone())
    .on_select(hand.hear(|console, keys: &[SharedString], _, _| console.list.selected = keys.to_vec()))
    .bulk({
        let (hand, runs) = (hand.clone(), console.runs.clone());
        move |keys, _, _| {
            let of = |live: bool| -> Vec<String> {
                let chosen = |run: &&LiveRun| run.live() == live && keys.iter().any(|key| *key == run.run.id);
                runs.iter().filter(chosen).map(|run| run.run.id.clone()).collect()
            };
            bulk(of(false), of(true), &hand)
        }
    })
    .actions(move |run| run_menu(run, &menus))
    .on_open(move |run, window, cx| {
        let id = run.run.id.clone();
        opens.act(move |console, _, _| console.open(&id))(window, cx);
    })
    .opened(console.opened().map(|id| SharedString::from(id.clone())));
    [header.into_any_element(), table.into_any_element()]
}

/// What is done with every run chosen: the finished are retried, those going cancelled.
fn bulk(finished: Vec<String>, going: Vec<String>, hand: &Hand) -> impl IntoElement + use<> {
    let button = |id: &'static str, label: String, icon, none: Option<&'static str>| {
        Button::new(id, label)
            .size(ControlSize::Sm)
            .outline()
            .icon(icon)
            .reason(none.map(Into::into))
    };
    let retry = format!("Retry {}", finished.len());
    let retry = button(
        "retry-all",
        retry,
        icons::ROTATE_CCW,
        finished.is_empty().then_some("None of these has finished."),
    );
    let cancel = format!("Cancel {}", going.len());
    let cancel = button(
        "cancel-all",
        cancel,
        icons::X,
        going.is_empty().then_some("None of these is going."),
    );
    row()
        .gap(gpui::px(8.0))
        .child(retry.on_click(hand.press(move |console, window, cx| {
            for id in &finished {
                console.retry(id, window, cx);
            }
            console.list.selected.clear();
        })))
        .child(cancel.on_click(hand.press(move |console, window, cx| {
            console.cancel(&going, window, cx);
            console.list.selected.clear();
        })))
}
