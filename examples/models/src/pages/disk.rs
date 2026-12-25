//! What the library takes on the disk its root is on: the whole disk, by source, by format, model
//! by model, and copies kept twice.

use std::rc::Rc;

use gpui::{AnyElement, Context, Window, prelude::*, px};
use sokkel_gpui::{Cell, Column, Columns, PageHeader, RowAction, Section, Stat, Table, icons, row, tokens};
use sokkel_gpui_charts::data::{Cell as Value, Row};
use sokkel_gpui_charts::{ChartKind, ChartPanel, ChartSpec, PanelLegend, Stack};

use super::{code, help, small};
use crate::app::{Hand, Models};
use crate::data::disk::{Usage, path_of, usage_of};
use crate::data::format::{GB, bytes, counted};
use crate::data::model::{FORMATS, Model, Source};
use crate::js::fixed;

/// A model kept in more than one format or rounding, the smallest first, and what keeping only that
/// one would free.
#[derive(Clone)]
struct Copies {
    name: String,
    kept: Vec<Model>,
    reclaim: f64,
}

fn copies(models: &[Model]) -> Vec<Copies> {
    let mut named: Vec<Copies> = Vec::new();
    for model in models {
        match named.iter_mut().find(|one| one.name == model.name) {
            Some(one) => one.kept.push(model.clone()),
            None => named.push(Copies {
                name: model.name.clone(),
                kept: vec![model.clone()],
                reclaim: 0.0,
            }),
        }
    }
    named.retain(|one| one.kept.len() > 1);
    for one in &mut named {
        one.kept.sort_by(|a, b| a.size.total_cmp(&b.size));
        one.reclaim = one.kept[1..].iter().map(|model| model.size).sum();
    }
    named
}

fn columns() -> [Column<Copies>; 3] {
    [
        Column::new("name", "Model", |row: &Copies| Cell::code(row.name.clone())).share(px(160.0), 1.0),
        Column::new("kept", "Copies", |row: &Copies| {
            let said = row
                .kept
                .iter()
                .map(|model| format!("{} {} ({})", model.quant, model.format.key(), bytes(model.size)));
            said.collect::<Vec<_>>().join(", ")
        })
        .share(px(192.0), 1.4),
        Column::new("reclaim", "Frees", |row: &Copies| bytes(row.reclaim))
            .width(px(112.0))
            .end()
            .sort(|row| row.reclaim),
    ]
}

/// Bytes in GB, as the charts read them.
fn gb(value: f64) -> f64 {
    fixed(value / GB, 1)
}

fn written(value: f64) -> String {
    bytes(value * GB)
}

fn whole(usage: &Usage) -> ChartPanel {
    const PARTS: [(&str, &str); 4] = [
        ("Models", "primary"),
        ("Downloads under way", "status-running"),
        ("Other files", "muted-foreground"),
        ("Free", "border"),
    ];
    let sizes = [usage.models, usage.partial, usage.disk.other, usage.free];
    let rows: Vec<Row> = PARTS
        .iter()
        .zip(sizes)
        .map(|((part, _), size)| {
            Row::of([
                ("disk", Value::from(usage.disk.name.as_str())),
                ("part", (*part).into()),
                ("size", gb(size).into()),
            ])
        })
        .collect();
    let spec = ChartSpec::new(rows)
        .x("disk")
        .y("size")
        .series("part")
        .stack(Stack::Stacked)
        .horizontal(true)
        .series_order(PARTS.map(|(part, _)| part))
        .format(written);
    let spec = PARTS.iter().fold(spec, |spec, (part, color)| spec.color(*part, *color));
    ChartPanel::new("whole", "The disk", ChartKind::Bar, spec)
        .subtitle(usage.disk.name.clone())
        .height(px(176.0))
}

pub fn draw(app: &Models, hand: &Hand, window: &Window, cx: &Context<Models>) -> Vec<AnyElement> {
    let gap = tokens(window, cx).density("inspector-gap");
    let engine = &app.engine;
    let (models, pulls, root) = (engine.models.rows(), engine.downloads.rows(), &engine.prefs.root);
    let usage = usage_of(root, models, pulls);
    let going = pulls.iter().filter(|pull| pull.state.going()).count();
    let settings = hand.go("settings");
    let header = PageHeader::new("header", "Disk usage")
        .description(format!("The library's root, {root}, is on {}.", usage.disk.name))
        .action(
            small("root", "Change the root")
                .outline()
                .icon(icons::SETTINGS_2)
                .on_click(move |_, window, cx| settings(window, cx)),
        );
    let tile = |id: &'static str, label, value: f64, note: String| Stat::new(id, label, bytes(value)).note(note).tile();
    let tiles = Columns::fitting("tiles", 4, px(160.0)).gap(gap).children([
        tile("models", "Models", usage.models, counted(models.len() as f64, "model")),
        tile("free", "Free", usage.free, format!("of {}", bytes(usage.disk.capacity))).good(usage.free > 100.0 * GB),
        tile("other", "Other files", usage.disk.other, "Not the library's".to_owned()),
        tile(
            "partial",
            "Downloads under way",
            usage.partial,
            counted(going as f64, "pull"),
        ),
    ]);

    let rows: Rc<[Row]> = models
        .iter()
        .map(|model| {
            Row::of([
                ("source", Value::from(model.source.label())),
                ("format", model.format.key().into()),
                ("name", format!("{} {}", model.name, model.quant).into()),
                ("size", gb(model.size).into()),
            ])
        })
        .collect();
    let spec = || ChartSpec::new(rows.clone()).y("size").format(written);
    let sources = ChartPanel::new(
        "sources",
        "By source",
        ChartKind::Donut,
        spec().x("source").total("on disk"),
    )
    .subtitle("where the models came from")
    .height(px(320.0));
    let formats = ChartPanel::new(
        "formats",
        "By format",
        ChartKind::Bar,
        spec().x("format").order(FORMATS.map(|format| format.key())),
    )
    .subtitle("how the weights are written")
    .legend(PanelLegend::None)
    .height(px(320.0));
    let every = ChartPanel::new(
        "every",
        "Every model",
        ChartKind::Treemap,
        spec().path(["source", "format", "name"]),
    )
    .subtitle("by source, then format, sized by what it takes")
    .legend(PanelLegend::None)
    .height(px(384.0));

    let twice = copies(models);
    let mut section = Section::new("twice", "Kept more than once")
        .description(
            "Models on the disk in more than one rounding or format. Keeping only the smallest copy frees the rest.",
        )
        .flush();
    if !twice.is_empty() {
        let free: f64 = twice.iter().map(|one| one.reclaim).sum();
        section = section.meta(format!("{} to free", bytes(free)));
    }
    let (opens, trims) = (hand.clone(), hand.clone());
    let table = Table::new(
        "copies",
        "Kept more than once",
        twice,
        |row: &Copies| row.name.clone().into(),
        columns(),
    )
    .list()
    .unframed()
    .fixed_columns()
    .empty("Every model is kept once.")
    .on_open(move |row, window, cx| opens.go(format!("library/{}", row.kept[0].id))(window, cx))
    .actions(move |row| {
        let rest: Vec<String> = row.kept[1..].iter().map(|model| model.id.clone()).collect();
        let trim = trims.act(move |app, window, cx| app.ask_delete(rest.clone(), window, cx));
        vec![
            RowAction::new("Delete all but the smallest", trim)
                .icon(icons::TRASH_2)
                .destructive(),
        ]
    });
    let place = path_of(root, Source::Hub, "<publisher>", "<name>", "<rounding>");
    vec![
        header.into_any_element(),
        tiles.into_any_element(),
        whole(&usage).into_any_element(),
        Columns::fitting("shares", 2, px(288.0))
            .gap(gap)
            .child(sources)
            .child(formats)
            .into_any_element(),
        every.into_any_element(),
        section.child(table).into_any_element(),
        Place(place).into_any_element(),
    ]
}

/// Where the files are kept, in words.
#[derive(IntoElement)]
struct Place(String);

impl RenderOnce for Place {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let line = row()
            .flex_wrap()
            .child("Models are kept under\u{a0}")
            .child(code(self.0, window, cx))
            .child(".");
        help(line, window, cx)
    }
}
