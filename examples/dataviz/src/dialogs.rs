//! What stands over a page: a chart shared as a link and one opened from a link, a board's name and
//! description, a saved chart picked for a board, and the questions before something goes. The
//! import has a file of its own.

use std::collections::HashSet;

use gpui::{AnyElement, App, Context, Entity, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    ChoiceList, ChoiceOption, ConfirmDialog, ControlField, CopyButton, Dialog, DialogClose, DialogConfirm, DialogWidth,
    Fielded, InputEvent, InputState, TextField, TextareaState, col, icons, now, row,
};
use tidevann_shared::Demo as _;
use tidevann_shared::order::locale_compare;

use crate::app::{Hand, Visualizer, say};
use crate::import::{self, Import};
use crate::model::{Board, BoardItem, Dataset, SavedChart, Span, ViewSpec, fresh_id};
use crate::pick::segments;
use crate::share::{SharedChart, link_to, pack, refused};

/// The one thing that stands over the page.
pub enum Over {
    Import(Box<Import>),
    Board(Box<BoardForm>),
    AddChart(AddChart),
    Share(Share),
    Link(LinkForm),
    DeleteDataset(String),
    DeleteColumn { dataset: String, column: String },
    DeleteChart(String),
    DeleteBoard(String),
}

/// A new board, or one's name and description.
pub struct BoardForm {
    name: Entity<InputState>,
    description: Entity<TextareaState>,
    editing: Option<String>,
    /// The chart a new board starts with.
    adding: Option<SavedChart>,
}

pub struct AddChart {
    board: String,
    picked: Option<SharedString>,
    span: Span,
}

/// A chart being shared: what is said of it, and its link once it is packed.
pub struct Share {
    description: String,
    shown: Entity<InputState>,
    link: Option<SharedString>,
    error: Option<SharedString>,
    _packing: Task<()>,
}

pub struct LinkForm {
    input: Entity<InputState>,
    /// The whole of a long link, whose start stands in the field, and that start.
    long: Option<(String, SharedString)>,
}

/// How much of a link a field shows: one that carries a large dataset is millions of letters, which
/// no line of text is meant to hold.
const SHOWN: usize = 1_000;

fn start_of(link: &str) -> SharedString {
    match link.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}\u{2026}", &link[..end]).into(),
        None => link.to_owned().into(),
    }
}

impl LinkForm {
    fn link(&self, cx: &App) -> String {
        let shown = self.input.read(cx).value();
        match &self.long {
            Some((link, start)) if *start == shown => link.clone(),
            _ => shown.to_string(),
        }
    }
}

impl Visualizer {
    pub fn close_over(&mut self) {
        self.over = None;
    }

    pub fn share(
        &mut self,
        name: &str,
        spec: &ViewSpec,
        dataset: &Dataset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chart = SharedChart::new(name, spec, dataset);
        let packed = cx.background_spawn(async move { pack(&chart).map(|packed| link_to(&packed)) });
        let shown = cx.new(|cx| InputState::new(window, cx).default_value("Packing the chart"));
        let packing = cx.spawn_in(window, async move |app, cx| {
            let packed = packed.await;
            app.update_in(cx, |app, window, cx| {
                let Some(Over::Share(share)) = &mut app.over else {
                    return;
                };
                match packed {
                    Ok(link) => {
                        let start = start_of(&link);
                        share.shown.update(cx, |shown, cx| shown.set_value(start, window, cx));
                        share.link = Some(link.into());
                    }
                    Err(why) => share.error = Some(why.into()),
                }
                cx.notify();
            })
            .ok();
        });
        self.over = Some(Over::Share(Share {
            description: format!(
                "A link to {name}. It carries the {} rows of {} and how the chart draws them, so whoever opens it \
                 sees the same chart, saved or not.",
                dataset.rows.len(),
                dataset.name
            ),
            shown,
            link: None,
            error: None,
            _packing: packing,
        }));
    }

    pub fn ask_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.subscribe_in(&input, window, |app, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => app.shorten_link(window, cx),
            InputEvent::PressEnter { .. } => app.follow_link(cx),
            _ => {}
        })
        .detach();
        self.over = Some(Over::Link(LinkForm { input, long: None }));
    }

    fn shorten_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(Over::Link(form)) = &mut self.over else { return };
        let link = form.link(cx);
        let start = start_of(&link);
        if start.len() < link.len() {
            form.long = Some((link, start.clone()));
            form.input.update(cx, |input, cx| input.set_value(start, window, cx));
        } else {
            form.long = None;
        }
    }

    fn follow_link(&mut self, cx: &mut Context<Self>) {
        let Some(Over::Link(form)) = &self.over else { return };
        let link = form.link(cx);
        if refused(&link).is_none() {
            self.over = None;
            self.open_link(&link);
        }
        cx.notify();
    }

    /// Asks what a new board is called, or changes one's name and description.
    pub fn ask_board(
        &mut self,
        editing: Option<&str>,
        adding: Option<SavedChart>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = editing.and_then(|id| self.boards.get(id));
        let (id, name, description) = now.map_or_else(Default::default, |board| {
            (Some(board.id.clone()), board.name.clone(), board.description.clone())
        });
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
        name.update(cx, |name, cx| name.focus(window, cx));
        cx.subscribe_in(&name, window, |app, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => app.keep_board(window, cx),
            _ => {}
        })
        .detach();
        self.over = Some(Over::Board(Box::new(BoardForm {
            name,
            description: cx.new(|cx| TextareaState::new(window, cx).default_value(description)),
            editing: id,
            adding,
        })));
    }

    fn keep_board(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Over::Board(form)) = &self.over else { return };
        let name = form.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let description = form.description.read(cx).value().trim().to_owned();
        let at = now(cx);
        if let Some(id) = form.editing.clone() {
            let saved = self.boards.update(&id, |board| {
                (board.name, board.description, board.updated_at) = (name, description, at);
            });
            if self.frame.follow(saved, cx).is_some() {
                self.over = None;
                say("Board saved", window, cx);
            }
            return;
        }
        let items = form.adding.iter().map(|chart| BoardItem {
            id: "item-1".to_owned(),
            chart_id: chart.id.clone(),
            span: Span::Half,
        });
        let items = items.collect();
        self.over = None;
        self.make_board(name, description, items, Vec::new(), window, cx);
    }

    /// Makes a board, says so and opens it.
    pub fn make_board(
        &mut self,
        name: String,
        description: String,
        items: Vec<BoardItem>,
        filters: Vec<sokkel_gpui::Filter>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let updated_at = now(cx);
        let made = self.boards.create(|id| Board {
            id,
            name,
            description,
            items,
            filters,
            updated_at,
        });
        if let Some(made) = self.frame.follow(made, cx) {
            say(format!("{} made", made.name), window, cx);
            self.go(&format!("boards/{}", made.id));
        }
    }

    pub fn ask_chart(&mut self, board: &str) {
        self.over = Some(Over::AddChart(AddChart {
            board: board.to_owned(),
            picked: None,
            span: Span::Half,
        }));
    }

    /// The saved charts for a board, those not on it yet first, and which is chosen.
    fn offered(&self, form: &AddChart) -> Option<(&Board, Vec<(&SavedChart, bool)>, SharedString)> {
        let board = self.boards.get(&form.board)?;
        let placed: HashSet<&str> = board.items.iter().map(|item| item.chart_id.as_str()).collect();
        let charts = self.charts.rows().iter();
        let mut charts: Vec<_> = charts
            .map(|chart| (chart, placed.contains(chart.id.as_str())))
            .collect();
        charts.sort_by(|(a, a_placed), (b, b_placed)| {
            let named = || locale_compare(&a.name, &b.name, false);
            a_placed.cmp(b_placed).then_with(named)
        });
        // the first not on the board yet stands first
        let first = charts.first().map(|(chart, _)| SharedString::from(chart.id.clone()));
        let chosen = form.picked.clone().or(first).unwrap_or_default();
        Some((board, charts, chosen))
    }

    fn add_chart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Over::AddChart(form)) = &self.over else { return };
        let Some((board, _, chosen)) = self.offered(form) else {
            return;
        };
        let (id, span) = (board.id.clone(), form.span);
        if self.place_chart(&id, &chosen, span, cx) {
            let name = self.charts.get(&chosen).map_or("The chart", |chart| &chart.name);
            let board = self.boards.get(&id).map_or("", |board| &board.name);
            say(format!("{name} added to {board}"), window, cx);
            self.over = None;
        }
    }

    /// Puts a chart at the end of a board.
    pub fn place_chart(&mut self, board: &str, chart: &str, span: Span, cx: &mut Context<Self>) -> bool {
        let updated_at = now(cx);
        let placed = self.boards.update(board, |board| {
            board.items.push(BoardItem {
                id: fresh_item(&board.items),
                chart_id: chart.to_owned(),
                span,
            });
            board.updated_at = updated_at;
        });
        self.frame.follow(placed, cx).is_some()
    }

    fn charts_of(&self, dataset: &str) -> Vec<&SavedChart> {
        let charts = self.charts.rows().iter();
        charts.filter(|chart| chart.dataset_id == dataset).collect()
    }

    fn delete_dataset(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.over = None;
        let Some(name) = self.datasets.get(id).map(|one| one.name.clone()) else {
            return;
        };
        let gone: Vec<String> = self.charts_of(id).iter().map(|chart| chart.id.clone()).collect();
        for chart in gone {
            let removed = self.charts.remove(&chart);
            self.frame.follow(removed, cx);
        }
        let removed = self.datasets.remove(id);
        self.frame.follow(removed, cx);
        say(format!("{name} deleted"), window, cx);
        self.open("datasets");
    }

    fn delete_chart(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.over = None;
        let Some(name) = self.charts.get(id).map(|one| one.name.clone()) else {
            return;
        };
        let boards: Vec<String> = self.boards_with(id).map(|board| board.id.clone()).collect();
        for board in boards {
            let taken = self
                .boards
                .update(&board, |board| board.items.retain(|item| item.chart_id != id));
            self.frame.follow(taken, cx);
        }
        let removed = self.charts.remove(id);
        self.frame.follow(removed, cx);
        say(format!("{name} deleted"), window, cx);
    }

    fn delete_board(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.over = None;
        let Some(name) = self.boards.get(id).map(|one| one.name.clone()) else {
            return;
        };
        let removed = self.boards.remove(id);
        self.frame.follow(removed, cx);
        say(format!("{name} deleted"), window, cx);
        self.open("boards");
    }

    pub fn boards_with(&self, chart: &str) -> impl Iterator<Item = &Board> {
        let boards = self.boards.rows().iter();
        boards.filter(move |board| board.items.iter().any(|item| item.chart_id == chart))
    }
}

/// An id for the next chart on a board.
pub fn fresh_item(items: &[BoardItem]) -> String {
    let taken = |id: &str| items.iter().any(|item| item.id == id);
    fresh_id("item", items.len() + 1, taken)
}

fn closes(hand: &Hand) -> impl Fn(&DialogClose, &mut Window, &mut App) + 'static {
    hand.hear(|app, _: &DialogClose, _, _| app.close_over())
}

fn draw_share(share: &Share, hand: &Hand) -> Dialog {
    let field = TextField::new(&share.shown, "Link").hide_label().mono().read_only(true);
    let copy = share.link.clone().map(|link| {
        CopyButton::new("copy", link)
            .words("Copy link", "Copied")
            .labeled(icons::COPY)
    });
    let field = row()
        .w_full()
        .gap(px(8.0))
        .child(div().flex_1().min_w_0().child(field))
        .children(copy);
    let dialog = Dialog::new("share", "Share")
        .description(share.description.clone())
        .cancel_label("Close")
        .on_close(closes(hand))
        .child(ControlField::new("link", "Link", field).error(share.error.clone()));
    match &share.link {
        Some(link) => dialog.note(format!("The link is {:.1} kB long.", link.len() as f64 / 1024.0)),
        None => dialog,
    }
}

fn draw_link(form: &LinkForm, hand: &Hand, cx: &App) -> Dialog {
    let why = refused(&form.link(cx)).map(SharedString::from);
    let open = hand.press(|app, _, cx| app.follow_link(cx));
    Dialog::new("open-link", "Open a shared link")
        .description(
            "A link made with Share. It carries the chart and its data, and nothing is saved until you keep it.",
        )
        .confirm(DialogConfirm::new("Open", open).reason(why))
        .on_close(closes(hand))
        .child(TextField::new(&form.input, "Link").mono())
}

fn draw_board(form: &BoardForm, hand: &Hand, cx: &App) -> Dialog {
    let (title, act) = match form.editing {
        Some(_) => ("Board details", "Save"),
        None => ("New board", "Make"),
    };
    let says = match &form.adding {
        Some(chart) => format!("A board that starts with {}.", chart.name),
        None => "Saved charts arranged on one page, with filters across all of them.".to_owned(),
    };
    let missing = form.name.read(cx).value().trim().is_empty();
    let why = missing.then(|| SharedString::from("A board needs a name."));
    Dialog::new("board", title)
        .description(says)
        .confirm(DialogConfirm::new(act, hand.press(Visualizer::keep_board)).reason(why))
        .on_close(closes(hand))
        .child(
            col()
                .gap(px(12.0))
                .child(TextField::new(&form.name, "Name").required(true))
                .child(TextField::area(&form.description, "Description").rows(2)),
        )
}

fn draw_add(app: &Visualizer, form: &AddChart, hand: &Hand) -> Option<Dialog> {
    let (board, charts, chosen) = app.offered(form)?;
    let span = segments("Width", form.span, hand, |app, span: Span, _, _| {
        if let Some(Over::AddChart(form)) = &mut app.over {
            form.span = span;
        }
    });
    let why = charts
        .is_empty()
        .then(|| SharedString::from("Save a chart first: there is none to add."));
    let options = charts.iter().map(|(chart, placed)| {
        let dataset = app.datasets.get(&chart.dataset_id);
        let dataset = dataset.map_or("A dataset since deleted", |one| &one.name);
        let placed = if *placed { " \u{b7} on this board already" } else { "" };
        ChoiceOption::new(chart.id.clone(), chart.name.clone()).description(format!("{dataset}{placed}"))
    });
    let list = (!charts.is_empty()).then(|| {
        ChoiceList::new("charts", "Saved charts", options)
            .value(chosen)
            .on_change(hand.hear(|app, id: &SharedString, _, _| {
                if let Some(Over::AddChart(form)) = &mut app.over {
                    form.picked = Some(id.clone());
                }
            }))
    });
    Some(
        Dialog::new("add-chart", "Add a chart")
            .width(DialogWidth::Lg)
            .description(format!("A saved chart to place on {}.", board.name))
            .confirm(DialogConfirm::new("Add", hand.press(Visualizer::add_chart)).reason(why))
            .on_close(closes(hand))
            .child(
                col()
                    .gap(px(16.0))
                    .child(
                        ControlField::new("span", "Width", span.fill())
                            .description("Of the board\u{2019}s width on a wide screen; charts stack on a phone."),
                    )
                    .children(list),
            ),
    )
}

/// Asks before something goes for good.
fn deleting(
    title: String,
    detail: String,
    hand: &Hand,
    delete: impl Fn(&mut Visualizer, &mut Window, &mut Context<Visualizer>) + 'static,
) -> ConfirmDialog {
    let delete = DialogConfirm::new("Delete", hand.press(delete)).destructive();
    ConfirmDialog::new("delete", title, delete)
        .detail(detail)
        .on_close(closes(hand))
}

fn delete_dataset(app: &Visualizer, dataset: &Dataset, hand: &Hand) -> ConfirmDialog {
    let charts = app.charts_of(&dataset.id);
    let names = joined(charts.iter().map(|chart| chart.name.as_str()));
    let detail = match charts.len() {
        0 => "Its rows go for good. No saved chart is drawn from it.".to_owned(),
        1 => format!("Its rows go for good, and so does the chart drawn from it: {names}."),
        many => format!("Its rows go for good, and so do the {many} charts drawn from it: {names}."),
    };
    let id = dataset.id.clone();
    let delete = move |app: &mut Visualizer, window: &mut Window, cx: &mut Context<Visualizer>| {
        app.delete_dataset(&id, window, cx);
    };
    deleting(format!("Delete {}?", dataset.name), detail, hand, delete)
}

fn delete_chart(app: &Visualizer, chart: &SavedChart, hand: &Hand) -> ConfirmDialog {
    let boards = joined(app.boards_with(&chart.id).map(|board| board.name.as_str()));
    let detail = if boards.is_empty() {
        "Its dataset stays.".to_owned()
    } else {
        format!("It leaves {boards} too. Its dataset stays.")
    };
    let id = chart.id.clone();
    let delete = move |app: &mut Visualizer, window: &mut Window, cx: &mut Context<Visualizer>| {
        app.delete_chart(&id, window, cx);
    };
    deleting(format!("Delete {}?", chart.name), detail, hand, delete)
}

fn delete_column(app: &Visualizer, dataset: &str, column: &str, hand: &Hand) -> Option<ConfirmDialog> {
    let name = &app.datasets.get(dataset)?.column(Some(column))?.name;
    let readers = app
        .charts_of(dataset)
        .into_iter()
        .filter(|chart| chart.spec.reads(column));
    let readers = joined(readers.map(|chart| chart.name.as_str()));
    let detail = if readers.is_empty() {
        "Its values go from every row. No saved chart reads it.".to_owned()
    } else {
        format!("Its values go from every row, and {readers} will need another column.")
    };
    let (dataset, column) = (dataset.to_owned(), column.to_owned());
    let delete = move |app: &mut Visualizer, window: &mut Window, cx: &mut Context<Visualizer>| {
        app.over = None;
        app.delete_column(&dataset, &column, window, cx);
    };
    Some(deleting(format!("Delete the column {name}?"), detail, hand, delete))
}

fn joined<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.collect::<Vec<_>>().join(", ")
}

pub fn draw(app: &Visualizer, hand: &Hand, cx: &App) -> Option<AnyElement> {
    Some(match app.over.as_ref()? {
        Over::Import(form) => import::draw(form, hand, cx).into_any_element(),
        Over::Board(form) => draw_board(form, hand, cx).into_any_element(),
        Over::AddChart(form) => draw_add(app, form, hand)?.into_any_element(),
        Over::Share(share) => draw_share(share, hand).into_any_element(),
        Over::Link(form) => draw_link(form, hand, cx).into_any_element(),
        Over::DeleteDataset(id) => delete_dataset(app, app.datasets.get(id)?, hand).into_any_element(),
        Over::DeleteColumn { dataset, column } => delete_column(app, dataset, column, hand)?.into_any_element(),
        Over::DeleteChart(id) => delete_chart(app, app.charts.get(id)?, hand).into_any_element(),
        Over::DeleteBoard(id) => {
            let board = app.boards.get(id)?;
            let id = board.id.clone();
            let delete = move |app: &mut Visualizer, window: &mut Window, cx: &mut Context<Visualizer>| {
                app.delete_board(&id, window, cx);
            };
            let detail = "The board goes; the charts on it stay saved.".to_owned();
            deleting(format!("Delete {}?", board.name), detail, hand, delete).into_any_element()
        }
    })
}
