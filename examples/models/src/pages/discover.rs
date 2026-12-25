//! Searches the sources, a public hub and the runners on this machine, and pulls a model from them
//! into the library.

use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Cell, Chip, Column, DetailSheet, PageHeader, SearchField, Section, Segment, Segmented, StackPlace, Table, TagChips,
    TextExt, TextRole, col, icons, row, tokens,
};

use super::pull::{pull_button, usual_variant};
use super::{format_badge, help, small};
use crate::app::{Hand, Models};
use crate::data::catalog::{CatalogEntry, QUANTS, Variant, catalog, model_id};
use crate::data::format::{GB, bytes, context, counted, params};
use crate::data::model::{FORMATS, Format, SOURCE_IDS, Source};
use crate::data::seed::memory_of;

/// What the library holds of an entry.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    /// One of its variants.
    Kept,
    /// The same model from elsewhere.
    Other,
    No,
}

impl Held {
    fn key(self) -> &'static str {
        match self {
            Held::Kept => "kept",
            Held::Other => "other",
            Held::No => "none",
        }
    }
}

fn held(app: &Models, entry: &CatalogEntry) -> Held {
    let variants = &entry.variants;
    if variants
        .iter()
        .any(|variant| app.engine.model(&model_id(&entry.name, &variant.quant)).is_some())
    {
        return Held::Kept;
    }
    match app.engine.models.rows().iter().any(|model| model.name == entry.name) {
        true => Held::Other,
        false => Held::No,
    }
}

type Entry = (&'static CatalogEntry, Held);

fn columns(hand: &Hand) -> [Column<Entry>; 7] {
    let hand = hand.clone();
    [
        Column::new("name", "Model", |(entry, _): &Entry| Cell::code(entry.name.clone()))
            .share(px(208.0), 2.0)
            .sort(|(entry, _)| entry.name.clone()),
        Column::new("publisher", "Publisher", |(entry, _): &Entry| entry.publisher.clone())
            .width(px(112.0))
            .sort(|(entry, _)| entry.publisher.clone()),
        Column::new("source", "Source", |(entry, _): &Entry| entry.source.label())
            .width(px(136.0))
            .sort(|(entry, _)| entry.source.key()),
        Column::new("params", "Params", |(entry, _): &Entry| params(entry.params))
            .width(px(88.0))
            .end()
            .sort(|(entry, _)| entry.params),
        Column::new("downloads", "Pulls", |(entry, _): &Entry| match entry.downloads {
            0.0 => "-".to_owned(),
            pulls => locale_number(pulls),
        })
        .width(px(112.0))
        .end()
        .sort(|(entry, _)| entry.downloads)
        .stack(StackPlace::Secondary),
        Column::drawn("library", "Library", |(_, held): &Entry, _, cx| match held {
            Held::Kept => Cell::element(Chip::status("held", "ready", cx).label("in library")),
            Held::Other => Cell::element(Chip::status("held", "pending", cx).label("other copy")),
            Held::No => Cell::text("-").muted(),
        })
        .width(px(128.0))
        .sort(|(_, held)| held.key()),
        Column::drawn("pull", "Pull", move |(entry, _): &Entry, _, cx| {
            let button = hand.read(cx, |app| {
                pull_button(app, entry, usual_variant(entry), &hand).compact_on_phone()
            });
            button.map_or_else(Cell::missing, Cell::element)
        })
        .width(px(192.0)),
    ]
}

/// One entry's variants, each with its size, whether it fits the runner's memory, and its own pull.
fn variants(app: &Models, entry: &'static CatalogEntry, hand: &Hand) -> Table<&'static Variant> {
    let (hand, limit) = (hand.clone(), app.engine.prefs.memory * GB);
    let columns = [
        Column::new("quant", "Rounding", |variant: &&'static Variant| {
            Cell::code(variant.quant.clone())
        })
        .share(px(96.0), 1.0),
        Column::new("format", "Format", |variant: &&'static Variant| {
            Cell::element(format_badge(variant.format))
        })
        .width(px(112.0)),
        Column::new("size", "Size", |variant: &&'static Variant| bytes(variant.size))
            .width(px(96.0))
            .end(),
        Column::drawn("fits", "Memory", move |variant: &&'static Variant, _, cx| {
            let need = memory_of(variant.size, entry.context, entry.params);
            match need <= limit {
                true => Cell::text(bytes(need)).muted(),
                false => Cell::element(Chip::status("fits", "failed", cx).label("too large")),
            }
        })
        .width(px(112.0)),
        Column::drawn("pull", "Pull", move |variant: &&'static Variant, _, cx| {
            let button = hand.read(cx, |app| pull_button(app, entry, variant, &hand));
            button.map_or_else(Cell::missing, Cell::element)
        })
        .width(px(176.0)),
    ];
    Table::new(
        "variants",
        "Variants",
        entry.variants.iter().collect::<Vec<_>>(),
        |variant: &&'static Variant| format!("{}-{}", variant.format.key(), variant.quant).into(),
        columns,
    )
    .list()
    .unframed()
    .fixed_columns()
}

/// The sheet of the entry open: its variants, and what is known of it.
pub fn sheet(app: &Models, hand: &Hand, window: &Window, cx: &Context<Models>) -> Option<DetailSheet> {
    let open = app.discover.open.as_ref()?;
    let entry = catalog().iter().find(|entry| entry.id.as_str() == open.as_ref())?;
    let t = tokens(window, cx);
    let mut tags: Vec<&str> = entry.capabilities.iter().map(|one| one.key()).collect();
    for tag in &entry.tags {
        if !tags.contains(&tag.as_str()) {
            tags.push(tag);
        }
    }
    let mut said = format!(
        "{} parameters, {} tokens of context.",
        params(entry.params),
        context(entry.context)
    );
    if entry.downloads > 0.0 {
        said += &format!(
            " Pulled {} times last month, {} likes.",
            locale_number(entry.downloads),
            locale_number(entry.likes)
        );
    }
    said += &format!(" Changed {} ago.", counted(entry.updated, "day"));
    let roundings = QUANTS
        .iter()
        .filter(|(quant, _)| entry.variants.iter().any(|variant| variant.quant.as_str() == *quant))
        .map(|(quant, note)| format!("{quant}: {note}."))
        .collect::<Vec<_>>()
        .join(" ");
    let about = col()
        .gap(px(8.0))
        .child(div().text_role(&t, TextRole::Sm).child(said))
        .child(help(format!("{}.", entry.source.detail()), window, cx))
        .child(help(roundings, window, cx));
    let close = hand.act(|app, _, _| app.discover.open = None);
    let sheet = DetailSheet::new("entry", entry.name.clone())
        .code(format!("{} \u{b7} {}", entry.publisher, entry.source.label()))
        .description(entry.summary.clone())
        .item(TagChips::new("tags", tags.into_iter().map(str::to_owned)).wrap())
        .default_size(px(576.0))
        .on_close(close)
        .child(
            Section::new("variants", "Variants")
                .meta(entry.variants.len().to_string())
                .flush()
                .child(variants(app, entry, hand)),
        )
        .child(Section::new("about", "About").child(about));
    Some(sheet)
}

pub fn draw(app: &Models, hand: &Hand, _: &Window, _: &Context<Models>) -> Vec<AnyElement> {
    let pulls = app.engine.downloads.rows().iter();
    let going = pulls.filter(|pull| pull.state.going()).count();
    let label = match going {
        0 => "Downloads".to_owned(),
        going => format!("Downloads ({going})"),
    };
    let downloads = hand.go("downloads");
    let header = PageHeader::new("header", "Discover")
        .count(format!(
            "{} in {} sources",
            counted(catalog().len() as f64, "model"),
            SOURCE_IDS.len()
        ))
        .description("Search a public hub and the runners on this machine, then pull a model into the library.")
        .action(
            small("downloads", label)
                .outline()
                .icon(icons::ARROW_DOWN_TO_LINE)
                .on_click(move |_, window, cx| downloads(window, cx)),
        );

    let sources = SOURCE_IDS.map(|source| Segment::new(source.key(), source.label()));
    let formats = FORMATS.map(|format| Segment::new(format.key(), format.key()));
    let chosen = |key: Option<&'static str>| Some(SharedString::from(key.unwrap_or("all")));
    let tools = row()
        .flex_wrap()
        .gap(px(8.0))
        .child(
            Segmented::new(
                "source",
                "Source",
                std::iter::once(Segment::new("all", "All")).chain(sources),
            )
            .value(chosen(app.desk.source.map(Source::key)))
            .on_change(hand.hear(|app, key: &SharedString, window, cx| {
                app.desk.source = Source::from_key(key);
                app.look_up(window, cx);
            })),
        )
        .child(
            Segmented::new(
                "format",
                "Format",
                std::iter::once(Segment::new("all", "Any format")).chain(formats),
            )
            .value(chosen(app.desk.format.map(Format::key)))
            .on_change(hand.hear(|app, key: &SharedString, window, cx| {
                app.desk.format = Format::from_key(key);
                app.look_up(window, cx);
            })),
        );
    let found = app.engine.found();
    let rows: Vec<Entry> = found
        .unwrap_or_default()
        .iter()
        .map(|entry| (*entry, held(app, entry)))
        .collect();
    let open = hand.hear(|app, entry: &Entry, _, _| app.discover.open = Some(entry.0.id.clone().into()));
    let table = Table::new(
        "results",
        "Discover",
        Rc::new(rows),
        |(entry, _): &Entry| entry.id.clone().into(),
        columns(hand),
    )
    .fill()
    .loading(found.is_none())
    .min_width(px(864.0))
    .search(SearchField::new(&app.discover.search).placeholder("Search"))
    .toolbar(tools)
    .row_words(|rows| counted(rows as f64, "result"))
    .empty("Nothing matches. Try fewer words, or another source.")
    .opened(app.discover.open.clone())
    .on_open(move |entry, window, cx| open(entry, window, cx));
    vec![header.into_any_element(), table.into_any_element()]
}
