//! Every model on the disk: searched, filtered, sorted and kept as saved views, as a table or as
//! cards, with what the runner holds of each.

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, Pixels, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, Filter, FilterBar, FilterField, FilterType, FilterValue, ItemCard, PageHeader, RowAction,
    SavedView, SavedViews, SearchField, SelectOption, StackPlace, Table, TableLayout, TagChips, Zone, filter_rows,
    icons, zone,
};

use super::{format_badge, memory_chip, small};
use crate::app::{ALL, Hand, LibraryView, Listing, Models};
use crate::data::format::{GB, bytes, context, counted, day, params};
use crate::data::model::{CAPABILITIES, FORMATS, Loaded, Model, SOURCE_IDS};
use crate::js::{fixed, round};

/// How tall a model's card is.
const CARD: Pixels = px(256.0);

/// A model and what the runner holds of it.
#[derive(Clone)]
struct Line {
    model: Model,
    held: Option<Loaded>,
}

fn set(words: impl IntoIterator<Item = String>) -> FilterValue {
    FilterValue::Set(words.into_iter().map(Into::into).collect())
}

fn fields(models: &[Model], zone: &Zone) -> Vec<FilterField<Model>> {
    let quants: BTreeSet<&String> = models.iter().map(|model| &model.quant).collect();
    let tags: BTreeSet<&String> = models.iter().flat_map(|model| &model.tags).collect();
    let named = |word: &str| SelectOption::new(word.to_owned(), word.to_owned());
    let zone = zone.clone();
    vec![
        FilterField::new("format", "Format", FilterType::Set, |model: &Model| {
            set([model.format.key().to_owned()])
        })
        .options(FORMATS.map(|format| named(format.key()))),
        FilterField::new("source", "Source", FilterType::Set, |model: &Model| {
            set([model.source.key().to_owned()])
        })
        .options(SOURCE_IDS.map(|source| SelectOption::new(source.key(), source.label()))),
        FilterField::new("capabilities", "Can do", FilterType::Set, |model: &Model| {
            set(model.capabilities.iter().map(|one| one.key().to_owned()))
        })
        .options(CAPABILITIES.map(|one| named(one.key()))),
        FilterField::new("quant", "Rounding", FilterType::Set, |model: &Model| {
            set([model.quant.clone()])
        })
        .options(quants.into_iter().map(|quant| named(quant))),
        FilterField::new("tags", "Tag", FilterType::Set, |model: &Model| set(model.tags.clone()))
            .options(tags.into_iter().map(|tag| named(tag))),
        FilterField::new("size", "Size", FilterType::Number, |model: &Model| {
            FilterValue::Number(fixed(model.size / GB, 2))
        })
        .unit("GB"),
        FilterField::new("params", "Parameters", FilterType::Number, |model: &Model| {
            FilterValue::Number(model.params)
        })
        .unit("B"),
        FilterField::new("context", "Context", FilterType::Number, |model: &Model| {
            FilterValue::Number(round(model.context / 1024.0))
        })
        .unit("K tokens"),
        FilterField::new("added", "Added", FilterType::Date, move |model: &Model| {
            FilterValue::Day(zone.day_at(model.added))
        }),
        FilterField::new("name", "Name", FilterType::Text, |model: &Model| {
            FilterValue::Text(model.name.clone().into())
        }),
    ]
}

fn columns(zone: Zone) -> [Column<Line>; 9] {
    [
        Column::new("name", "Name", |line: &Line| Cell::code(line.model.name.clone()))
            .share(px(192.0), 2.0)
            .sort(|line| line.model.name.clone())
            .always(),
        Column::new("quant", "Rounding", |line: &Line| Cell::code(line.model.quant.clone()))
            .width(px(104.0))
            .sort(|line| line.model.quant.clone()),
        Column::new("format", "Format", |line: &Line| {
            Cell::element(format_badge(line.model.format))
        })
        .width(px(112.0))
        .sort(|line| line.model.format.key()),
        Column::new("params", "Params", |line: &Line| params(line.model.params))
            .width(px(80.0))
            .end()
            .sort(|line| line.model.params),
        Column::new("size", "Size", |line: &Line| bytes(line.model.size))
            .width(px(96.0))
            .end()
            .sort(|line| line.model.size)
            .aggregate(|lines| bytes(lines.iter().map(|line| line.model.size).sum())),
        Column::new("context", "Context", |line: &Line| context(line.model.context))
            .width(px(80.0))
            .end()
            .sort(|line| line.model.context),
        Column::new("source", "Source", |line: &Line| line.model.source.label())
            .width(px(128.0))
            .sort(|line| line.model.source.key()),
        Column::new("added", "Added", move |line: &Line| {
            Cell::text(day(line.model.added, &zone)).muted()
        })
        .width(px(112.0))
        .sort(|line| line.model.added)
        .stack(StackPlace::Secondary),
        Column::drawn("memory", "Runner", |line: &Line, window, cx| {
            Cell::element(memory_chip(line.held.as_ref(), window, cx))
        })
        .width(px(120.0))
        .sort(|line| i32::from(line.held.is_some())),
    ]
}

fn actions(line: &Line, hand: &Hand) -> Vec<RowAction> {
    let id = line.model.id.clone();
    let (chat, turn, delete) = (id.clone(), id.clone(), id);
    let held = line.held.is_some();
    let (label, icon) = match held {
        true => ("Unload", icons::POWER_OFF),
        false => ("Load in the runner", icons::CPU),
    };
    let turn = hand.act(move |app, window, cx| match held {
        true => app.unload(&turn, window, cx),
        false => app.load(&turn, window, cx),
    });
    vec![
        RowAction::new(
            "Chat with it",
            hand.act(move |app, window, cx| app.chat_with(&chat, window, cx)),
        )
        .icon(icons::MESSAGE_SQUARE_PLUS)
        .inline(),
        RowAction::new(label, turn).icon(icon),
        RowAction::new(
            "Delete",
            hand.act(move |app, window, cx| app.ask_delete(vec![delete.clone()], window, cx)),
        )
        .icon(icons::TRASH_2)
        .destructive()
        .apart(),
    ]
}

fn views(app: &Models, hand: &Hand) -> SavedViews<Listing> {
    let views = app.views.iter().map(|view| {
        let shown = SavedView::new(view.id.clone(), view.name.clone(), view.state.clone());
        if view.locked { shown.locked() } else { shown }
    });
    let chosen = app.library.view.clone().map(SharedString::from);
    let (saves, renames) = (hand.clone(), hand.clone());
    SavedViews::new("views", views, chosen, app.library.listing.clone())
        .on_change(hand.hear(|app, view: &SavedView<Listing>, _, _| {
            app.library.view = Some(view.id.to_string());
            app.library.listing = view.state.clone();
        }))
        .on_save(hand.hear(|app, view: &SavedView<Listing>, _, _| {
            if let Some(kept) = app.views.iter_mut().find(|kept| kept.id == *view.id) {
                kept.state = view.state.clone();
            }
        }))
        .on_save_new(move |state, name, window, cx| {
            let (state, name) = (state.clone(), name.to_string());
            let save = saves.act(move |app, _, _| {
                let id = app.engine.new_id("view");
                app.library.view = Some(id.clone());
                app.views.push(LibraryView {
                    id,
                    name: name.clone(),
                    state: state.clone(),
                    locked: false,
                });
            });
            save(window, cx);
        })
        .on_rename(move |view, name, window, cx| {
            let (id, name) = (view.id.clone(), name.to_string());
            let rename = renames.act(move |app, _, _| {
                if let Some(kept) = app.views.iter_mut().find(|kept| kept.id == *id) {
                    kept.name.clone_from(&name);
                }
            });
            rename(window, cx);
        })
        .on_delete(hand.hear(|app, view: &SavedView<Listing>, _, _| {
            app.views.retain(|kept| kept.id != *view.id);
            app.library.view = Some(ALL.to_owned());
            app.library.listing = Listing::default();
        }))
}

/// Whether every word typed is in what a model is found by.
fn matches(model: &Model, words: &[&str]) -> bool {
    let found = [&model.name, &model.publisher, &model.family, &model.quant]
        .into_iter()
        .chain(&model.tags)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    words.iter().all(|word| found.contains(word))
}

fn card(line: &Line, hand: &Hand, window: &gpui::Window, cx: &App) -> impl IntoElement + use<> {
    let model = &line.model;
    let mut tags = vec![model.format.key().to_owned()];
    for tag in model
        .capabilities
        .iter()
        .map(|one| one.key().to_owned())
        .chain(model.tags.clone())
    {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    let open = hand.go(format!("library/{}", model.id));
    ItemCard::new("card", model.name.clone())
        .code(format!("{} \u{b7} {}", model.publisher, model.quant))
        .description_element(TagChips::new("tags", tags))
        .status(memory_chip(line.held.as_ref(), window, cx))
        .fact("Size", bytes(model.size))
        .fact("Context", context(model.context))
        .fill()
        .on_select(move |_, window, cx| open(window, cx))
}

pub fn draw(app: &Models, hand: &Hand, cx: &mut Context<Models>) -> Vec<AnyElement> {
    let (models, library) = (app.engine.models.rows(), &app.library);
    let zone = zone(cx);
    let fields = Rc::new(fields(models, &zone));
    let query = library.search.read(cx).value().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let shown: Vec<Line> = filter_rows(models, &library.listing.filters, &fields)
        .into_iter()
        .filter(|model| matches(model, &words))
        .map(|model| Line {
            model: model.clone(),
            held: app.held(&model.id).cloned(),
        })
        .collect();

    let total: f64 = models.iter().map(|model| model.size).sum();
    let pull = |id: &'static str, label: &'static str| {
        let go = hand.go("discover");
        small(id, label)
            .icon(icons::ARROW_DOWN_TO_LINE)
            .on_click(move |_, window, cx| go(window, cx))
    };
    let header = PageHeader::new("header", "Models")
        .count(format!(
            "{} \u{b7} {}",
            counted(models.len() as f64, "model"),
            bytes(total)
        ))
        .action(views(app, hand))
        .action(pull("pull", "Pull"));
    let bar = FilterBar::new("filters", fields)
        .filters(library.listing.filters.clone())
        .on_change(hand.hear(|app, filters: &[Filter], _, _| app.library.listing.filters = filters.to_vec()));
    let (bulk, menus, opens, cards) = (hand.clone(), hand.clone(), hand.clone(), hand.clone());
    let mut table = Table::new(
        "models",
        "Models",
        shown,
        |line: &Line| line.model.id.clone().into(),
        columns(zone),
    )
    .named(|line| format!("{} {}", line.model.name, line.model.quant))
    .fill()
    .min_width(px(896.0))
    .row_words(|rows| counted(rows as f64, "model"))
    .search(SearchField::new(&library.search).placeholder("Search"))
    .toolbar(bar)
    .layout(library.listing.layout.clone())
    .on_layout(hand.hear(|app, layout: &TableLayout, _, _| app.library.listing.layout = layout.clone()))
    .selected(library.selected.clone())
    .on_select(hand.hear(|app, keys: &[SharedString], _, _| app.library.selected = keys.to_vec()))
    .bulk(move |keys, _, _| {
        let chosen: Vec<String> = keys.iter().map(ToString::to_string).collect();
        Button::new("delete", format!("Delete {}", keys.len()))
            .size(sokkel_gpui::ControlSize::Sm)
            .outline()
            .icon(icons::TRASH_2)
            .on_click(bulk.press(move |app, window, cx| app.ask_delete(chosen.clone(), window, cx)))
    })
    .actions(move |line| actions(line, &menus))
    .on_open(move |line, window, cx| opens.go(format!("library/{}", line.model.id))(window, cx))
    .card(px(256.0), CARD, move |line, window, cx| card(line, &cards, window, cx))
    .bare_cards();
    if models.is_empty() {
        let first = pull("first", "Pull a first model").outline();
        table = table.empty_element(div().py(px(8.0)).child(first));
    }
    vec![header.into_any_element(), table.into_any_element()]
}
