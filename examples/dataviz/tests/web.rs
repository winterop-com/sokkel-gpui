//! The data layer held against the web's own: `web/data.json` is what the web example's modules give
//! for the inputs in `web/inputs.json`, run under bun with the zone UTC. Long lists of rows are
//! kept as how many there are, a few of them and a digest of them all.

use std::path::Path;
use std::sync::LazyLock;

use dataviz::Visualizer;
use dataviz::model::{
    Aggregate, Choice, Column, ColumnType, Dataset, DatasetSource, DateBin, Decimals, LIMITS, NumberStyle, PALETTES,
    Preferences, SortOrder, THEME_TOKENS, ViewKind, ViewSpec, counted_as, order_boards, palette_of,
};
use dataviz::parse::{self, Format, ParsedTable};
use dataviz::seed::{REGION_NAMES, SEEDED_AT, seed_boards, seed_charts, seed_datasets};
use dataviz::shape::{self, Offer, Readings, Shaped};
use dataviz::share::{SharedChart, pack, unpack};
use serde::Serialize;
use serde_json::{Value, json};
use sokkel_gpui::{Filter, FilterType};
use sokkel_gpui_charts::data::Cell;
use tidevann_shared::Demo as _;

fn read_json(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/web").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The web's answers.
static WEB: LazyLock<Value> = LazyLock::new(|| read_json("data.json"));
static INPUTS: LazyLock<Value> = LazyLock::new(|| read_json("inputs.json"));

/// The first place two values differ, and what each holds there.
fn first_difference(ours: &Value, theirs: &Value, path: &str) -> Option<String> {
    match (ours, theirs) {
        (Value::Object(a), Value::Object(b)) => {
            let missing = a.keys().find(|key| !b.contains_key(*key));
            let differs = b.iter().find_map(|(key, value)| {
                let inner = format!("{path}.{key}");
                match a.get(key) {
                    Some(mine) => first_difference(mine, value, &inner),
                    None => Some(format!("{inner}: ours has none, the web's {value}")),
                }
            });
            differs.or(missing.map(|key| format!("{path}.{key}: the web has none")))
        }
        (Value::Array(a), Value::Array(b)) => {
            let mut both = a.iter().zip(b).enumerate();
            both.find_map(|(at, (mine, web))| first_difference(mine, web, &format!("{path}[{at}]")))
                .or_else(|| (a.len() != b.len()).then(|| format!("{path}: {} items, the web's {}", a.len(), b.len())))
        }
        (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => None,
        _ => (ours != theirs).then(|| format!("{path}: ours {ours}, the web's {theirs}")),
    }
}

fn same(ours: Value, theirs: &Value, what: &str) {
    if let Some(found) = first_difference(&ours, theirs, what) {
        panic!("{found}");
    }
}

/// What each of the inputs under `name` gives.
fn each<T: Serialize>(name: &str, give: impl Fn(&Value) -> T) -> Value {
    let inputs = INPUTS[name].as_array().expect(name);
    json!(inputs.iter().map(give).collect::<Vec<_>>())
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a text")
}

fn texts(value: &Value) -> Vec<String> {
    let texts = value.as_array().expect("texts").iter();
    texts.map(|one| text(one).to_owned()).collect()
}

fn floats(value: &Value) -> Vec<f64> {
    let numbers = value.as_array().expect("numbers").iter();
    numbers.map(|one| one.as_f64().expect("a number")).collect()
}

fn choice<T: Choice>(value: &Value) -> T {
    T::named(text(value)).expect("one of the choices")
}

fn cell(value: &Cell) -> Value {
    match value {
        Cell::Null => Value::Null,
        Cell::Number(value) => json!(value),
        Cell::Text(text) => json!(text),
    }
}

/// Rows of cells in brief, as the dump writes them: FNV-1a over them all.
fn lines(rows: Vec<Vec<Cell>>) -> Value {
    let row = |row: &Vec<Cell>| json!(row.iter().map(cell).collect::<Vec<_>>());
    let written: Vec<String> = rows
        .iter()
        .map(|row| row.iter().map(Cell::written).collect::<Vec<_>>().join("\t"))
        .collect();
    let digest = written.join("\n").bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    json!({
        "count": rows.len(),
        "head": rows.iter().take(2).map(row).collect::<Vec<_>>(),
        "last": rows.last().map(row),
        "digest": digest,
    })
}

fn rows_of(dataset: &Dataset) -> Vec<Vec<Cell>> {
    let row = |row: &dataviz::model::DataRow| {
        let cells = [&row.id].into_iter().chain(&row.cells);
        cells.map(|cell| Cell::text(cell.clone())).collect()
    };
    dataset.rows.iter().map(row).collect()
}

/// A kept thing as the web keeps it: when it changed as an ISO time.
fn kept(one: &impl Serialize) -> Value {
    let mut out = json!(one);
    if out["updatedAt"] == json!(SEEDED_AT) {
        out["updatedAt"] = json!("2025-11-03T09:00:00.000Z");
    }
    out
}

fn imported(id: &str, csv: &str) -> Dataset {
    let table = parse::parse_table(csv).map_or_else(
        |_| ParsedTable {
            names: csv.split([';', ',']).map(|one| one.trim().to_owned()).collect(),
            rows: Vec::new(),
        },
        |(table, _)| table,
    );
    let columns = parse::columns_of(&table);
    Dataset {
        id: id.to_owned(),
        name: id.to_owned(),
        description: String::new(),
        source: DatasetSource::Paste,
        rows: parse::rows_of(&table, &columns, id).into(),
        columns,
        updated_at: 0,
    }
}

/// The seed's datasets and the inputs' own, read by type.
fn readings() -> Vec<Readings> {
    let extra = INPUTS["extra"].as_object().expect("extra").iter();
    let extra = extra.map(|(id, csv)| imported(id, text(csv)));
    seed_datasets()
        .into_iter()
        .chain(extra)
        .map(|one| Readings::of(&one))
        .collect()
}

fn read<'a>(all: &'a [Readings], id: &str) -> &'a Readings {
    all.iter().find(|one| one.dataset.id == id).expect("a dataset")
}

fn brief(shaped: &Shaped) -> Value {
    let one = |text: &String| vec![Cell::text(text.clone())];
    let mut stat = json!({ "value": cell(&shaped.stat.value) });
    if let Some(line) = &shaped.stat.sparkline {
        stat["sparkline"] = json!(line);
    }
    if let Some(delta) = &shaped.stat.delta {
        stat["delta"] = json!(delta);
    }
    let mut out = json!({
        "aggregate": shaped.aggregate,
        "stat": stat,
        "read": shaped.read,
        "empty": shaped.empty,
        "order": shaped.order.as_ref().map(|order| lines(order.iter().map(one).collect())),
        "names": shaped.table.names,
        "table": lines(shaped.table.rows.clone()),
        "regions": lines(shaped.regions.iter().map(|(name, value)| vec![Cell::text(name.clone()), (*value).into()]).collect()),
        "fields": shaped.rows.first().map_or(Vec::new(), |row| row.0.iter().map(|(name, _)| name.clone()).collect()),
        "rows": lines(shaped.rows.iter().map(|row| row.0.iter().map(|(_, cell)| cell.clone()).collect()).collect()),
    });
    let fields = [
        ("x", &shaped.x),
        ("y", &shaped.y),
        ("series", &shaped.series),
        ("value", &shaped.value),
    ];
    for (name, field) in fields {
        if let Some(field) = field {
            out[name] = json!(field);
        }
    }
    if let Some(problem) = shaped.problem {
        out["problem"] = json!(problem);
    }
    out
}

fn listed<T: Choice>() -> Value {
    json!(
        T::ALL
            .iter()
            .map(|one| json!({"value": one.id(), "label": one.label()}))
            .collect::<Vec<_>>()
    )
}

#[test]
fn the_choices_and_the_seed_are_the_webs() {
    let web = &WEB["model"];
    let types = ColumnType::ALL
        .iter()
        .map(|one| json!({"value": one.id(), "label": one.label(), "description": one.description()}));
    same(json!(types.collect::<Vec<_>>()), &web["columnTypes"], "columnTypes");
    let views = ViewKind::ALL
        .iter()
        .map(|one| json!({"value": one.id(), "label": one.label(), "description": one.description()}));
    same(json!(views.collect::<Vec<_>>()), &web["views"], "views");
    same(listed::<Aggregate>(), &web["aggregates"], "aggregates");
    same(listed::<DateBin>(), &web["bins"], "bins");
    same(listed::<SortOrder>(), &web["sorts"], "sorts");
    let limits = LIMITS.map(|(value, label)| json!({"value": value, "label": label}));
    same(json!(limits), &web["limits"], "limits");
    let palettes = PALETTES.map(|one| match one.tokens {
        Some(tokens) => json!({"id": one.id, "label": one.label, "tokens": tokens}),
        None => json!({"id": one.id, "label": one.label}),
    });
    same(json!(palettes), &web["palettes"], "palettes");
    same(json!(THEME_TOKENS), &web["themeTokens"], "themeTokens");
    same(json!(Visualizer::THEMES), &web["themes"], "themes");
    let mut prefs = json!(Preferences::default());
    prefs["id"] = json!("prefs");
    prefs.as_object_mut().unwrap().remove("boardOrder");
    same(prefs, &web["defaultPrefs"], "defaultPrefs");
    let palette = each("paletteOf", |pair| {
        let prefs = Preferences {
            palette: text(&pair[1]).to_owned(),
            ..Default::default()
        };
        palette_of(text(&pair[0]), &prefs)
    });
    same(palette, &web["paletteOf"], "paletteOf");
    let boards = seed_boards();
    let orders = each("boardOrders", |order| {
        let order = order.as_array().map(|_| texts(order));
        let ordered = order_boards(&boards, order.as_deref());
        ordered.iter().map(|board| board.id.clone()).collect::<Vec<_>>()
    });
    same(orders, &web["orderBoards"], "orderBoards");
    let counted = each("counted", |one| {
        let noun = text(&one[1]);
        let plural = one[2].as_str().map_or_else(|| format!("{noun}s"), str::to_owned);
        counted_as(one[0].as_u64().unwrap() as usize, noun, &plural)
    });
    same(counted, &web["counted"], "counted");

    let web = &WEB["seed"];
    let datasets = seed_datasets().into_iter().map(|one| {
        let mut out = kept(&one);
        out["rows"] = lines(rows_of(&one));
        out
    });
    same(json!(datasets.collect::<Vec<_>>()), &web["datasets"], "datasets");
    let charts = seed_charts();
    same(
        json!(charts.iter().map(kept).collect::<Vec<_>>()),
        &web["charts"],
        "charts",
    );
    same(
        json!(boards.iter().map(kept).collect::<Vec<_>>()),
        &web["boards"],
        "boards",
    );
    same(json!(REGION_NAMES), &web["regions"], "regions");
}

/// What cannot be read is told in serde's words after the web's own, so only those are compared.
fn told(error: &str) -> &str {
    let own = "This is not JSON that can be read: ";
    if error.starts_with(own) { own } else { error }
}

#[test]
fn text_is_read_as_the_web_reads_it() {
    let web = &WEB["parse"];
    let mut theirs = web["tables"].clone();
    for table in theirs.as_array_mut().unwrap() {
        if let Some(error) = table["error"].as_str() {
            table["error"] = json!(told(error));
        } else {
            table.as_object_mut().unwrap().remove("error");
        }
    }
    let tables = each("parse", |one| match parse::parse_table(text(one)) {
        Err(error) => json!({"error": told(&error)}),
        Ok((table, format)) => {
            let columns = parse::columns_of(&table);
            let rows = parse::rows_of(&table, &columns, "p");
            let rows = rows.into_iter().map(|row| [vec![row.id], row.cells].concat());
            json!({
                "format": match format {
                    Format::Csv => "csv",
                    Format::Tsv => "tsv",
                    Format::Json => "json",
                },
                "table": {"names": table.names, "rows": table.rows},
                "columns": columns,
                "rows": rows.collect::<Vec<_>>(),
            })
        }
    });
    same(tables, &theirs, "tables");
    let delimited = each("parse", |one| parse::read_delimited(text(one), None));
    same(delimited, &web["delimited"], "delimited");
    same(
        each("names", |one| parse::unique_names(&texts(one))),
        &web["names"],
        "names",
    );
    same(
        each("numbers", |one| parse::number_of(text(one))),
        &web["numbers"],
        "numbers",
    );
    same(each("days", |one| parse::day_of(text(one))), &web["days"], "days");
    let mut places = texts(&INPUTS["days"]);
    places.extend(["Bomi", " grand kru ", "Nowhere"].map(str::to_owned));
    let regions: Vec<bool> = places.iter().map(|one| parse::is_region(one)).collect();
    same(json!(regions), &web["regions"], "regions");
    let all = [texts(&INPUTS["numbers"]), texts(&INPUTS["days"])].concat();
    let normalized = all
        .iter()
        .flat_map(|one| ColumnType::ALL.iter().map(|kind| parse::normalize(one, *kind)));
    same(json!(normalized.collect::<Vec<_>>()), &web["normalized"], "normalized");
    let csv = each("csv", |one| {
        let row = |row: &Value| {
            let cells = row.as_array().unwrap().iter();
            cells
                .map(|value| match value {
                    Value::String(text) => Cell::text(text.clone()),
                    value => value.as_f64().into(),
                })
                .collect()
        };
        let rows: Vec<Vec<Cell>> = one[1].as_array().unwrap().iter().map(row).collect();
        parse::to_csv(&texts(&one[0]), &rows)
    });
    same(csv, &web["csv"], "csv");
    same(each("files", |one| parse::file_name(text(one))), &web["files"], "files");
}

#[test]
fn values_bins_and_figures_are_the_webs() {
    let web = &WEB["shape"];
    let row = |row: &Vec<Cell>| row.iter().map(cell).collect::<Vec<_>>();
    let typed: Vec<Vec<Vec<Value>>> = readings()
        .iter()
        .map(|one| one.rows.iter().take(12).map(row).collect())
        .collect();
    same(json!(typed), &web["typed"], "typed");
    let keys = each("binKeys", |one| shape::bin_key(text(&one[0]), choice(&one[1])));
    same(keys, &web["binKeys"], "binKeys");
    let labels = each("binLabels", |one| {
        shape::bin_label(text(&one[0]), choice(&one[1]), one[2].as_bool().unwrap())
    });
    same(labels, &web["binLabels"], "binLabels");
    let formats = each("prefs", |pair| {
        let prefs = Preferences {
            numbers: choice::<NumberStyle>(&pair[0]),
            decimals: choice::<Decimals>(&pair[1]),
            ..Default::default()
        };
        let write = shape::formatter(&prefs);
        floats(&INPUTS["formats"]).into_iter().map(write).collect::<Vec<_>>()
    });
    same(formats, &web["formats"], "formats");
    same(
        each("breaks", |one| shape::breaks_of(&floats(one))),
        &web["breaks"],
        "breaks",
    );
    let collated = each("collate", |names| {
        shape::names_to_tick(texts(names).iter().map(String::as_str))
    });
    same(collated, &web["collated"], "collated");
}

#[test]
fn every_view_and_its_suggestions_are_the_webs() {
    let all = readings();
    let web = WEB["shape"]["combos"].as_array().unwrap();
    for (at, combo) in INPUTS["combos"].as_array().unwrap().iter().enumerate() {
        let read = read(&all, text(&combo[0]));
        let mut spec = json!(ViewSpec::base());
        for (key, value) in combo[1].as_object().unwrap() {
            spec[key] = value.clone();
        }
        let spec: ViewSpec = serde_json::from_value(spec).unwrap();
        let suggest = shape::suggest(&read.dataset, &spec);
        let suggest = suggest
            .iter()
            .map(|one| json!({"title": one.title, "reason": one.reason, "spec": one.spec}));
        let ours = json!({
            "measure": shape::measure_name(&read.dataset, &spec),
            "shaped": brief(&shape::shape(read, &spec, &[])),
            "suggest": suggest.collect::<Vec<_>>(),
        });
        same(ours, &web[at], &format!("combos[{at}] {combo}"));
    }
}

#[test]
fn filters_and_starting_views_are_the_webs() {
    let all = readings();
    let web = &WEB["shape"];
    let mut filtered = Vec::new();
    for chart in seed_charts() {
        let read = read(&all, &chart.dataset_id);
        for filters in INPUTS["filters"].as_array().unwrap() {
            let filters: Vec<Filter> = serde_json::from_value(filters.clone()).unwrap();
            let own = shape::filters_for(&read.dataset, &filters);
            filtered.push(json!({"own": own, "shaped": brief(&shape::shape(read, &chart.spec, &own))}));
        }
    }
    same(json!(filtered), &web["filtered"], "filtered");
    let kind = |kind: FilterType| match kind {
        FilterType::Text => "text",
        FilterType::Set => "set",
        FilterType::Number => "number",
        FilterType::Date => "date",
    };
    let fields = all.iter().map(|one| {
        let columns = one.dataset.columns.iter().zip(&one.offers);
        let field = |(column, offer): (&Column, &Offer)| {
            json!({"id": column.id, "label": column.name, "type": kind(offer.kind), "options": offer.names})
        };
        columns.map(field).collect::<Vec<_>>()
    });
    same(json!(fields.collect::<Vec<_>>()), &web["fields"], "fields");
    let starting = all.iter().flat_map(|one| {
        [Aggregate::Sum, Aggregate::Avg].map(|aggregate| {
            let prefs = Preferences {
                aggregate,
                ..Default::default()
            };
            shape::starting_spec(&one.dataset, &prefs)
        })
    });
    same(json!(starting.collect::<Vec<_>>()), &web["starting"], "starting");
}

fn unpacked(packed: &str) -> Value {
    match unpack(packed) {
        Err(error) => json!({ "error": error }),
        Ok(chart) => {
            let row = |row: &Vec<String>| row.iter().map(|cell| Cell::text(cell.clone())).collect();
            json!({
                "name": chart.name,
                "spec": chart.spec,
                "dataset": {
                    "name": chart.data.name,
                    "description": chart.data.description,
                    "columns": chart.data.columns,
                    "rows": lines(chart.data.rows.iter().map(row).collect()),
                },
            })
        }
    }
}

#[test]
fn links_are_read_and_made_as_the_web_does() {
    let web = &WEB["sharing"];
    let datasets = seed_datasets();
    for (at, chart) in seed_charts().iter().enumerate() {
        let theirs = &web["packed"][at];
        let data = datasets.iter().find(|one| one.id == chart.dataset_id).unwrap();
        let packed = pack(&SharedChart::new(&chart.name, &chart.spec, data)).unwrap();
        same(unpacked(&packed), &theirs["back"], &chart.id);
        if let Some(packed) = theirs["packed"].as_str() {
            same(unpacked(packed), &theirs["back"], &chart.id);
        }
        let back = unpack(&packed).unwrap().dataset(&data.id, data.updated_at);
        assert_eq!((back.columns, back.rows), (data.columns.clone(), data.rows.clone()));
    }
    same(each("shares", |one| unpacked(text(one))), &web["unpacked"], "unpacked");
}
