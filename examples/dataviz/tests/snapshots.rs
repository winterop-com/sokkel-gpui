//! The app's pictures, at 2026-11-18 09:00 UTC.

use dataviz::Visualizer;
use tidevann_shared::shots::{Act, NOW, Shot, put, shot, take};

fn shots() -> Vec<Shot<Visualizer>> {
    let paste: Act<Visualizer> = |stage, _| {
        stage.activate();
        stage.click("Import");
        stage.click("Paste");
        let names = stage.names();
        let rows = names.iter().rev().find(|(name, _)| name == "Rows").expect("the field");
        stage.press_at(rows.1.center(), 1);
        stage.type_text("Quay,Depth,Checked\nNorth,12.5,2026-01-02\nSouth,9,2026-02-03");
        stage.settle();
    };
    let import: Act<Visualizer> = |stage, _| stage.click("Import");
    let columns: Act<Visualizer> = |stage, _| stage.click("Columns");
    let table: Act<Visualizer> = |stage, _| stage.click("Table");
    let scatter: Act<Visualizer> = |stage, _| stage.click("Scatter");
    let edit: Act<Visualizer> = |stage, _| stage.click("Edit");
    let add: Act<Visualizer> = |stage, _| stage.click("Add chart");
    let share: Act<Visualizer> = |stage, _| {
        stage.click("Share");
        stage.settle();
    };
    let filtered: Act<Visualizer> = |stage, app| {
        put(stage, app, |app| {
            let only = sokkel_gpui::Filter::new("Region", sokkel_gpui::FilterOperator::OneOf, ["Bomi", "Bong", "Lofa"]);
            app.boards.update("bd-weather", |board| board.filters = vec![only]).ok();
        });
    };
    let opened: Act<Visualizer> = |stage, _| stage.settle();
    vec![
        shot("datasets", "datasets"),
        shot("datasets_phone", "datasets").phone(),
        shot("import", "datasets").act(import),
        shot("import_pasted", "datasets").tall(1000.0).act(paste),
        shot("dataset", "datasets/ds-runs"),
        shot("dataset_columns", "datasets/ds-rainfall").dark().act(columns),
        shot("build", "build/ds-arrivals"),
        shot("chart", "charts/ch-runs-state").tall(1300.0),
        shot("chart_map", "charts/ch-rain-map").dark(),
        shot("chart_scatter", "build/ds-cities").act(scatter),
        shot("chart_phone", "charts/ch-arrivals-week").phone(),
        shot("share", "charts/ch-runs-share").act(share),
        shot("charts", "charts").tall(1000.0),
        shot("charts_table", "charts").dark().act(table),
        shot("boards", "boards"),
        shot("board", "boards/bd-weather").tall(1000.0),
        shot("board_filtered", "boards/bd-weather")
            .tall(1000.0)
            .dark()
            .act(filtered),
        shot("board_arranging", "boards/bd-runs").tall(1100.0).act(edit),
        shot("board_presented", "boards/bd-runs/present"),
        shot("add_chart", "boards/bd-weather").act(add),
        shot("broken_link", "shared/zAAAA").act(opened),
        shot("settings", "settings"),
    ]
}

fn main() {
    take(NOW, shots());
}
