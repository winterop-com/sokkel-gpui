//! Every saved chart, as cards with the chart drawn small or as a table; one opens in the builder.

use gpui::{AnyElement, App, Context, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, Button, Cell, Column, ControlSize, ItemCard, Menu, MenuItem, PageHeader, RowAction, Sort, StackPlace, Table,
    TableView, icons, now, row, tokens,
};
use sokkel_gpui_charts::Chart;

use crate::app::{Hand, Visualizer, say};
use crate::dialogs::Over;
use crate::model::{Choice as _, SavedChart, counted};
use crate::pages::Listing;
use crate::pages::datasets::ago;

/// A chart with the names of its dataset, if that is still there, and of the boards it is on.
struct Listed {
    chart: SavedChart,
    dataset: Option<String>,
    boards: String,
}

fn columns() -> [Column<Listed>; 5] {
    [
        Column::drawn("name", "Name", |one: &Listed, window, cx| {
            let muted = tokens(window, cx).color("muted-foreground");
            let icon = one.chart.spec.view.icon().size(px(16.0)).ink(muted);
            let name = div().truncate().child(one.chart.name.clone());
            Cell::element(
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(div().flex_none().child(icon))
                    .child(name),
            )
        })
        .share(px(224.0), 2.0)
        .sort(|one| one.chart.name.to_lowercase()),
        Column::new("view", "View", |one: &Listed| Cell::text(one.chart.spec.view.label()))
            .width(px(112.0))
            .sort(|one| one.chart.spec.view.id())
            .stack(StackPlace::Secondary),
        Column::new("dataset", "Dataset", |one: &Listed| {
            Cell::text(one.dataset.clone().unwrap_or_else(|| "Deleted".to_owned()))
        })
        .share(px(160.0), 1.0)
        .sort(|one| one.dataset.clone().unwrap_or_default())
        .stack(StackPlace::Secondary),
        Column::new("boards", "Boards", |one: &Listed| match one.boards.as_str() {
            "" => Cell::text("-"),
            boards => Cell::text(boards.to_owned()),
        })
        .share(px(128.0), 1.0),
        Column::new("updated", "Saved", |one: &Listed| {
            ago(&one.chart.id, one.chart.updated_at)
        })
        .width(px(128.0))
        .sort(|one| one.chart.updated_at as f64)
        .stack(StackPlace::Secondary),
    ]
}

impl Visualizer {
    fn duplicate_chart(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chart) = self.charts.get(id).cloned() else {
            return;
        };
        let at = now(cx);
        let made = self.charts.create(|id| SavedChart {
            id,
            name: format!("{} copy", chart.name),
            updated_at: at,
            ..chart
        });
        if let Some(made) = self.frame.follow(made, cx) {
            say(format!("{} made", made.name), window, cx);
        }
    }

    fn share_saved(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chart) = self.charts.get(id).cloned() else {
            return;
        };
        if let Some(dataset) = self.datasets.get(&chart.dataset_id).cloned() {
            self.share(&chart.name, &chart.spec, &dataset, window, cx);
        }
    }

    /// The chart drawn small, for its card.
    fn thumb(&self, chart: &SavedChart) -> Option<Chart> {
        let dataset = self.datasets.get(&chart.dataset_id)?;
        chart.spec.view.chart()?;
        let drawing = self.drawing(&format!("card-{}", chart.id), dataset, &chart.spec, &[]);
        drawing.small("thumb", chart.name.clone())
    }
}

/// A look at a chart over its card: drawn small, or its view's mark where no chart draws it.
pub fn media(thumb: Option<Chart>, icon: sokkel_gpui::Icon, window: &Window, cx: &App) -> AnyElement {
    let muted = tokens(window, cx).color("muted-foreground");
    let place = div().size_full().flex().px(px(8.0)).pt(px(8.0));
    match thumb {
        Some(chart) => place.flex_col().child(chart).into_any_element(),
        None => place
            .items_center()
            .justify_center()
            .child(icon.size(px(40.0)).ink(muted))
            .into_any_element(),
    }
}

fn new_menu(app: &Visualizer, hand: &Hand) -> Menu {
    let datasets = app.datasets.rows().iter().map(|one| {
        let go = hand.go(format!("build/{}", one.id));
        MenuItem::action(one.name.clone(), move |_, window, cx| go(window, cx))
            .icon(icons::DATABASE)
            .into()
    });
    let items: Vec<MenuItem> = std::iter::once(MenuItem::label("From the dataset"))
        .chain(datasets)
        .collect();
    let none = app.datasets.rows().is_empty();
    Menu::new("new", items)
        .align(Align::End)
        .min_width(px(240.0))
        .trigger(move |menu, _, cx| {
            Button::new("new", "New")
                .size(ControlSize::Sm)
                .icon(icons::PLUS)
                .icon_end(icons::CHEVRON_DOWN)
                .menu(menu.is_open(cx))
                .disabled(none)
                .on_click(menu.toggles())
        })
}

pub fn draw(app: &Visualizer, listing: &Listing, hand: &Hand, cx: &App) -> [AnyElement; 2] {
    let header = PageHeader::new("header", "Charts")
        .count(counted(app.charts.rows().len(), "chart"))
        .description(
            "Charts saved from the datasets. Open one to change it, share it as a link, or place it on a board.",
        )
        .action(new_menu(app, hand));
    let wanted = listing.wanted(cx);
    let listed = app.charts.rows().iter().map(|chart| {
        let boards: Vec<&str> = app.boards_with(&chart.id).map(|board| board.name.as_str()).collect();
        Listed {
            dataset: app.datasets.get(&chart.dataset_id).map(|one| one.name.clone()),
            boards: boards.join(", "),
            chart: chart.clone(),
        }
    });
    let found = |one: &Listed| {
        let dataset = one.dataset.as_deref().unwrap_or_default();
        let words = format!("{} {dataset} {}", one.chart.name, one.chart.spec.view.id());
        wanted.is_empty() || words.to_lowercase().contains(&wanted)
    };
    let shown: Vec<Listed> = listed.filter(found).collect();
    let (opens, acts, cards) = (hand.clone(), hand.clone(), hand.clone());
    let key = |one: &Listed| one.chart.id.clone().into();
    let table = Table::new("charts", "Charts", shown, key, columns())
        .named(|one| one.chart.name.clone())
        .fill()
        .search(listing.field())
        .default_sort(Sort::down("updated"))
        .default_view(TableView::Grid)
        .card(px(256.0), px(248.0), move |one: &Listed, window, cx| {
            let icon = one.chart.spec.view.icon();
            let thumb = cards.read(cx, |app| app.thumb(&one.chart)).flatten();
            let go = cards.go(format!("charts/{}", one.chart.id));
            let dataset = one.dataset.clone();
            ItemCard::new(gpui::SharedString::from(one.chart.id.clone()), one.chart.name.clone())
                .title_lines(1)
                .description(dataset.unwrap_or_else(|| "Its dataset was deleted".to_owned()))
                .icon(icon)
                .media(media(thumb, icon, window, cx))
                .fill()
                .on_select(move |_, window, cx| go(window, cx))
        })
        .bare_cards()
        .on_open(move |one, window, cx| opens.go(format!("charts/{}", one.chart.id))(window, cx))
        .actions(move |one| actions(one, &acts))
        .row_words(|count| counted(count, "chart"))
        .min_width(px(704.0))
        .empty("No saved charts. Open a dataset and make one.");
    [header.into_any_element(), table.into_any_element()]
}

fn actions(one: &Listed, hand: &Hand) -> Vec<RowAction> {
    let of = |act: fn(&mut Visualizer, &str, &mut Window, &mut Context<Visualizer>)| {
        let id = one.chart.id.clone();
        hand.act(move |app, window, cx| act(app, &id, window, cx))
    };
    let missing = one.dataset.is_none().then(|| "Its dataset was deleted".into());
    let delete = of(|app, id, _, _| app.over = Some(Over::DeleteChart(id.to_owned())));
    vec![
        RowAction::new("Edit", hand.go(format!("charts/{}", one.chart.id))).icon(icons::PENCIL_LINE),
        RowAction::new("Share", of(Visualizer::share_saved)).icon(icons::SHARE_2),
        RowAction::new("Duplicate", of(Visualizer::duplicate_chart)).icon(icons::COPY),
        RowAction::new(
            "Open its dataset",
            hand.go(format!("datasets/{}", one.chart.dataset_id)),
        )
        .icon(icons::DATABASE)
        .reason(missing),
        RowAction::new("Delete", delete)
            .icon(icons::TRASH_2)
            .destructive()
            .apart(),
    ]
}
