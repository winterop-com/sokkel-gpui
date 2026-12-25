//! A board: its saved charts in a grid, filtered together and presented full screen. Edit holds
//! every move, width, chart dragged on and chart taken off in a draft until Done keeps it, and
//! Cancel throws it away.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, Button, ButtonVariant, ControlSize, Empty, Filter, FilterBar, FilterField, IconButton, InlineEdit, Menu,
    MenuItem, PageHeader, PaletteCommand, PaletteGroup, TextExt as _, TextRole, Toast, ToastKind, WindowedPane,
    WindowedPlace, col, icons, now, row, scroll_area, tokens,
};
use sokkel_gpui_charts::data::Cell as Value;
use sokkel_gpui_charts::{
    DashboardArrange, DashboardEdit, DashboardEditActions, DashboardItem, DashboardPanel, DashboardWidget, PanelSpan,
};
use tidevann_shared::Demo as _;
use tidevann_shared::order::locale_compare;

use crate::app::{Hand, Visualizer};
use crate::chart_view::{ChartView, Drawing, ON_BOARD, PRESENTED};
use crate::dialogs::{Over, fresh_item};
use crate::files::save_table;
use crate::model::{Board, BoardItem, ColumnType, SavedChart, Span, counted};
use crate::pages::Page;
use crate::shape::{Offer, Readings, filters_for, names_in};

/// What a board's page holds.
pub struct Desk {
    edit: DashboardEdit<BoardItem>,
    /// The filters it offers, until its datasets change.
    fields: RefCell<Option<Offered>>,
}

type Fields = Rc<Vec<FilterField<()>>>;

struct Offered {
    from: Vec<Rc<Readings>>,
    fields: Fields,
}

impl Desk {
    /// Every column of the datasets once by its name, with the values that name holds across all of
    /// them. A filter reaches each chart whose dataset has the column.
    fn fields(&self, from: Vec<Rc<Readings>>) -> Fields {
        let mut kept = self.fields.borrow_mut();
        let same = |was: &&Offered| {
            was.from.len() == from.len() && was.from.iter().zip(&from).all(|(was, is)| Rc::ptr_eq(was, is))
        };
        if let Some(was) = kept.as_ref().filter(same) {
            return was.fields.clone();
        }
        let fields = Rc::new(offered(&from));
        *kept = Some(Offered {
            from,
            fields: fields.clone(),
        });
        fields
    }
}

/// A column by its name, and where the datasets hold it.
struct Named<'a> {
    name: &'a str,
    kind: ColumnType,
    held: Vec<(&'a Readings, usize)>,
}

fn offered(from: &[Rc<Readings>]) -> Vec<FilterField<()>> {
    static NOTHING: Value = Value::Null;
    let mut named: Vec<Named> = Vec::new();
    for read in from {
        for (at, column) in read.dataset.columns.iter().enumerate() {
            let key = column.name.to_lowercase();
            match named.iter_mut().find(|one| one.name.to_lowercase() == key) {
                Some(one) => one.held.push((read, at)),
                None => named.push(Named {
                    name: &column.name,
                    kind: column.kind,
                    held: vec![(read, at)],
                }),
            }
        }
    }
    let field = |one: Named| {
        let names = one.held.iter().flat_map(|(read, at)| names_in(&read.rows, *at));
        Offer::new(one.kind, names).field(one.name, one.name, |()| &NOTHING)
    };
    named.into_iter().map(field).collect()
}

fn width_of(span: Span) -> PanelSpan {
    match span {
        Span::Third => PanelSpan::Third,
        Span::Half => PanelSpan::Half,
        Span::TwoThirds => PanelSpan::TwoThirds,
        Span::Full => PanelSpan::Full,
    }
}

fn span_of(width: PanelSpan) -> Span {
    match width {
        PanelSpan::Sixth | PanelSpan::Quarter | PanelSpan::Third => Span::Third,
        PanelSpan::Half => Span::Half,
        PanelSpan::TwoThirds => Span::TwoThirds,
        PanelSpan::Full => Span::Full,
    }
}

/// The items as they were moved, resized and taken off.
fn arranged(items: &[BoardItem], layout: &[DashboardItem]) -> Vec<BoardItem> {
    let moved = layout.iter().filter_map(|placed| {
        let item = items.iter().find(|item| *item.id == *placed.id)?;
        Some(BoardItem {
            span: span_of(placed.span),
            ..item.clone()
        })
    });
    moved.collect()
}

impl Visualizer {
    /// An empty board opens in Edit, with the saved charts ready to drag onto it.
    pub fn open_board(&self) -> Desk {
        let mut edit = DashboardEdit::default();
        let empty = self.board().is_some_and(|board| board.items.is_empty());
        if empty && !self.charts.rows().is_empty() {
            edit.edit(&[]);
        }
        Desk {
            edit,
            fields: RefCell::default(),
        }
    }

    fn board_desk(&mut self) -> Option<&mut Desk> {
        match &mut self.page {
            Page::Board(desk) => Some(desk),
            _ => None,
        }
    }

    /// The board's items: those kept, or as they are being arranged.
    fn items(&self) -> &[BoardItem] {
        let kept = self.board().map_or(&[][..], |board| &board.items);
        match &self.page {
            Page::Board(desk) => desk.edit.layout(kept),
            _ => kept,
        }
    }

    fn write_board(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Board)) -> bool {
        let Some(id) = self.board().map(|board| board.id.clone()) else {
            return false;
        };
        let saved = self.boards.update(&id, change);
        self.frame.follow(saved, cx).is_some()
    }

    fn save_items(&mut self, items: Vec<BoardItem>, cx: &mut Context<Self>) -> bool {
        let at = now(cx);
        self.write_board(cx, |board| (board.items, board.updated_at) = (items, at))
    }

    fn start_edit(&mut self) {
        let items = self.items().to_vec();
        if let Some(desk) = self.board_desk().filter(|desk| !desk.edit.editing()) {
            desk.edit.edit(&items);
        }
    }

    fn finish_edit(&mut self, cx: &mut Context<Self>) {
        let kept = self.board().map(|board| board.items.clone()).unwrap_or_default();
        if let Some(items) = self.board_desk().and_then(|desk| desk.edit.done(&kept)) {
            self.save_items(items, cx);
        }
    }

    fn place_dragged(&mut self, chart: &str, index: usize) {
        let mut items = self.items().to_vec();
        let item = BoardItem {
            id: fresh_item(&items),
            chart_id: chart.to_owned(),
            span: Span::Half,
        };
        items.insert(index.min(items.len()), item);
        if let Some(desk) = self.board_desk() {
            desk.edit.change(&items);
        }
    }

    /// Takes a chart off the board: out of the draft while it is arranged, else at once, with a way
    /// back.
    fn take_off(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.items().to_vec();
        let mut left = before.clone();
        left.retain(|item| item.id != id);
        if let Some(desk) = self.board_desk().filter(|desk| desk.edit.editing()) {
            desk.edit.change(&left);
            return;
        }
        let item = before.iter().find(|item| item.id == id);
        let chart = item.and_then(|item| self.charts.get(&item.chart_id));
        let name = chart.map_or("The chart".to_owned(), |chart| chart.name.clone());
        let Some((board, title)) = self.board().map(|board| (board.id.clone(), board.name.clone())) else {
            return;
        };
        if self.save_items(left, cx) {
            let undo = Hand::new(cx).press(move |app, _, cx| {
                let (before, at) = (before.clone(), now(cx));
                let back = app
                    .boards
                    .update(&board, |board| (board.items, board.updated_at) = (before, at));
                app.frame.follow(back, cx);
            });
            Toast::new(format!("{name} taken off {title}"))
                .kind(ToastKind::Success)
                .action("Undo", undo)
                .show(window, cx);
        }
    }

    fn duplicate_board(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.board().cloned() else { return };
        let items = self.items().to_vec();
        let name = format!("{} copy", board.name);
        self.make_board(name, board.description, items, board.filters, window, cx);
    }

    fn set_filters(&mut self, filters: Vec<Filter>, cx: &mut Context<Self>) {
        self.write_board(cx, |board| board.filters = filters);
    }
}

/// The page's own commands.
pub fn commands(app: &Visualizer, desk: &Desk, hand: &Hand) -> Option<PaletteGroup> {
    let board = app.board()?;
    let path = format!("boards/{}", board.id);
    let (says, to) = if app.presenting() {
        ("Stop presenting", path)
    } else {
        ("Present board", format!("{path}/present"))
    };
    let mut commands = vec![PaletteCommand::new("board-present", says, hand.go(to)).icon(icons::PRESENTATION)];
    if desk.edit.editing() {
        let done = hand.act(|app, _, cx| app.finish_edit(cx));
        let cancel = hand.act(|app, _, _| {
            if let Some(desk) = app.board_desk() {
                desk.edit.cancel();
            }
        });
        commands.push(PaletteCommand::new("board-arrange", "Keep the edits to the board", done).icon(icons::PENCIL));
        commands.push(PaletteCommand::new("board-cancel", "Throw the edits to the board away", cancel).icon(icons::X));
    } else {
        let edit = hand.act(|app, _, _| app.start_edit());
        let id = board.id.clone();
        let add = hand.act(move |app, _, _| app.ask_chart(&id));
        commands.push(PaletteCommand::new("board-arrange", "Edit the board", edit).icon(icons::PENCIL));
        commands.push(PaletteCommand::new("board-add", "Add a chart to the board", add).icon(icons::PLUS));
    }
    if !board.filters.is_empty() {
        let clear = hand.act(|app, _, cx| app.set_filters(Vec::new(), cx));
        commands.push(PaletteCommand::new("board-clear", "Clear the board\u{2019}s filters", clear).icon(icons::X));
    }
    Some(PaletteGroup::new(board.name.clone(), commands).rank(1))
}

/// A chart in its place on the board, as it is drawn there.
struct Placed {
    item: BoardItem,
    chart: Option<SavedChart>,
    /// What it draws, and the line under its title; none where its dataset is gone.
    drawn: Option<(Rc<Drawing>, String)>,
}

impl Placed {
    fn title(&self) -> SharedString {
        let chart = self.chart.as_ref();
        chart.map_or("A deleted chart".into(), |chart| chart.name.clone().into())
    }

    fn menu(&self, arranging: bool, hand: &Hand) -> Vec<MenuItem> {
        // the chart's editor is a page of its own, which would leave the draft behind
        let edit = self.chart.as_ref().filter(|_| !arranging).map(|chart| {
            let go = hand.go(format!("charts/{}", chart.id));
            MenuItem::action("Edit chart", move |_, window, cx| go(window, cx))
                .icon(icons::PENCIL_LINE)
                .into()
        });
        let saved = self.drawn.as_ref().map(|(drawing, _)| {
            let (drawing, title) = (drawing.clone(), self.title());
            MenuItem::action("Download CSV", move |_, window, cx| {
                save_table(&title, &drawing.shaped.table, window, cx);
            })
            .icon(icons::FILE_SPREADSHEET)
            .into()
        });
        let id = self.item.id.clone();
        edit.into_iter()
            .chain(saved)
            .chain([
                MenuItem::action("Edit the board", hand.press(|app, _, _| app.start_edit()))
                    .icon(icons::PENCIL)
                    .disabled(arranging)
                    .into(),
                MenuItem::Separator,
                MenuItem::action(
                    "Remove from board",
                    hand.press(move |app, window, cx| app.take_off(&id, window, cx)),
                )
                .icon(icons::TRASH_2)
                .destructive()
                .into(),
            ])
            .collect()
    }

    fn draw(&self, arranging: bool, large: bool, hand: &Hand, window: &Window, cx: &App) -> AnyElement {
        let id = SharedString::from(self.item.id.clone());
        let menu = self.menu(arranging, hand);
        if let Some((drawing, subtitle)) = &self.drawn {
            return ChartView::new(id, self.title(), subtitle.clone(), drawing.clone())
                .height(if large { PRESENTED } else { ON_BOARD })
                .menu(menu)
                .into_any_element();
        }
        let t = tokens(window, cx);
        let why = match self.chart {
            Some(_) => "The dataset this chart reads was deleted.",
            None => "This chart was deleted. Remove it from the board.",
        };
        DashboardPanel::new(id, self.title())
            .menu(menu)
            .child(
                div()
                    .text_role(&t, TextRole::Sm)
                    .text_color(t.color("muted-foreground"))
                    .child(why),
            )
            .into_any_element()
    }
}

fn placed(app: &Visualizer, board: &Board, items: &[BoardItem]) -> Vec<Placed> {
    let place = |item: &BoardItem| {
        let chart = app.charts.get(&item.chart_id);
        let drawn = chart.and_then(|chart| Some((chart, app.datasets.get(&chart.dataset_id)?)));
        let drawn = drawn.map(|(chart, dataset)| {
            let own = filters_for(dataset, &board.filters);
            let filtered = if own.is_empty() { "" } else { " \u{b7} filtered" };
            let missed = match board.filters.len() - own.len() {
                0 => String::new(),
                1 => " \u{b7} 1 filter does not apply".to_owned(),
                many => format!(" \u{b7} {many} filters do not apply"),
            };
            let drawing = app.drawing(&format!("item-{}", item.id), dataset, &chart.spec, &own);
            (drawing, format!("{}{filtered}{missed}", dataset.name))
        });
        Placed {
            item: item.clone(),
            chart: chart.cloned(),
            drawn,
        }
    };
    items.iter().map(place).collect()
}

/// Everything the board is drawn from, in the page or in its window.
struct Shown {
    placed: Rc<Vec<Placed>>,
    fields: Fields,
    filters: Vec<Filter>,
    offers: Vec<DashboardWidget>,
    arranging: bool,
    hand: Hand,
}

impl Shown {
    fn filter_bar(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let says = match self.filters.len() {
            0 => "Filters here reach every chart whose dataset has the column.".to_owned(),
            count => format!("{}, kept with the board", counted(count, "filter")),
        };
        let bar = FilterBar::new("filters", self.fields.clone())
            .filters(self.filters.iter().cloned())
            .on_change(self.hand.hear(|app, filters: &[Filter], _, cx| {
                app.set_filters(filters.to_vec(), cx);
            }));
        row().flex_wrap().gap(px(8.0)).child(bar).child(
            div()
                .text_role(&t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .child(says),
        )
    }

    fn draw(&self, large: bool, window: &Window, cx: &App) -> gpui::Div {
        let bar = (!self.placed.is_empty()).then(|| self.filter_bar(window, cx));
        let arranging = self.arranging && !large;
        let layout: Vec<DashboardItem> = self
            .placed
            .iter()
            .map(|one| DashboardItem::new(one.item.id.clone(), width_of(one.item.span)))
            .collect();
        let find = |placed: &[Placed], item: &DashboardItem| placed.iter().position(|one| *one.item.id == *item.id);
        let (named, drawn) = (self.placed.clone(), self.placed.clone());
        let label =
            move |item: &DashboardItem| find(&named, item).map_or_else(SharedString::default, |at| named[at].title());
        let (own, editing) = (self.hand.clone(), self.arranging);
        let draw = move |item: &DashboardItem, window: &mut Window, cx: &mut App| match find(&drawn, item) {
            Some(at) => drawn[at].draw(editing, large, &own, window, cx),
            None => gpui::Empty.into_any_element(),
        };
        let adds = self.hand.clone();
        let add = move |added: &DashboardWidget, index: usize, window: &mut Window, cx: &mut App| {
            let id = added.id.clone();
            adds.act(move |app, _, _| app.place_dragged(&id, index))(window, cx);
        };
        let grid = DashboardArrange::new("board", &layout, label, draw)
            .arranging(arranging)
            .spans([PanelSpan::Third, PanelSpan::Half, PanelSpan::TwoThirds, PanelSpan::Full])
            .palette(self.offers.iter().cloned(), add)
            .palette_label("Saved charts")
            .end_words("Drop a chart here to add it at the end")
            .on_change(self.hand.hear(|app, layout: &[DashboardItem], _, _| {
                let items = arranged(app.items(), layout);
                if let Some(desk) = app.board_desk() {
                    desk.edit.change(&items);
                }
            }));
        col().w_full().gap(px(12.0)).children(bar).child(grid)
    }
}

fn more(board: &Board, hand: &Hand) -> Menu {
    let (edited, gone) = (board.id.clone(), board.id.clone());
    let edit = hand.press(move |app, window, cx| app.ask_board(Some(&edited), None, window, cx));
    let delete = hand.press(move |app, _, _| app.over = Some(Over::DeleteBoard(gone.clone())));
    let items = [
        MenuItem::action("Edit details", edit).icon(icons::PENCIL_LINE).into(),
        MenuItem::action("Duplicate", hand.press(Visualizer::duplicate_board))
            .icon(icons::COPY_PLUS)
            .into(),
        MenuItem::Separator,
        MenuItem::action("Delete", delete)
            .icon(icons::TRASH_2)
            .destructive()
            .into(),
    ];
    Menu::new("more", items)
        .align(Align::End)
        .min_width(px(208.0))
        .trigger(|menu, _, cx| {
            IconButton::new("more", icons::ELLIPSIS, "More")
                .variant(ButtonVariant::Outline)
                .size(ControlSize::Sm)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

fn header(board: &Board, desk: &Desk, count: usize, hand: &Hand) -> PageHeader {
    let title = InlineEdit::text(
        SharedString::from(format!("name-{}", board.id)),
        "Name",
        board.name.clone(),
    )
    .title()
    .check(|name: &SharedString| name.trim().is_empty().then_some("A board needs a name."))
    .on_save(hand.hear(|app, name: &SharedString, _, cx| {
        let at = now(cx);
        app.write_board(cx, |board| {
            (board.name, board.updated_at) = (name.trim().to_owned(), at);
        });
    }));
    let present = hand.go(format!("boards/{}/present", board.id));
    let present = Button::new("present", "Present")
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::PRESENTATION)
        .reason((count == 0).then(|| SharedString::from("Add a chart first.")))
        .on_click(move |_, window, cx| present(window, cx));
    let id = board.id.clone();
    let add = Button::new("add", "Add chart")
        .size(ControlSize::Sm)
        .icon(icons::PLUS)
        .on_click(hand.press(move |app, _, _| app.ask_chart(&id)));
    let actions = DashboardEditActions::new("edit", &desk.edit, &board.items)
        .primary(add)
        .action(more(board, hand))
        .action(present)
        .on_change(hand.hear(|app, edit: &DashboardEdit<BoardItem>, _, _| {
            if let Some(desk) = app.board_desk() {
                desk.edit = edit.clone();
            }
        }))
        .on_save(hand.hear(|app, items: &[BoardItem], _, cx| {
            app.save_items(items.to_vec(), cx);
        }));
    let header = PageHeader::new("header", board.name.clone())
        .title_element(title)
        .count(counted(count, "chart"))
        .action(actions);
    if desk.edit.editing() {
        header.description("Drag a chart onto the board, move a panel by its grip, set its width or take it off.")
    } else if board.description.is_empty() {
        header
    } else {
        header.description(board.description.clone())
    }
}

/// The saved charts not on the board yet, offered to drag onto it.
fn offers(app: &Visualizer, items: &[BoardItem]) -> Vec<DashboardWidget> {
    let mut charts: Vec<&SavedChart> = app
        .charts
        .rows()
        .iter()
        .filter(|chart| !items.iter().any(|item| item.chart_id == chart.id))
        .collect();
    charts.sort_by(|a, b| locale_compare(&a.name, &b.name, false));
    let offer = |chart: &SavedChart| {
        DashboardWidget::new(chart.id.clone(), chart.name.clone())
            .icon(chart.spec.view.icon())
            .span(PanelSpan::Half)
    };
    charts.into_iter().map(offer).collect()
}

pub fn draw(app: &Visualizer, board: &Board, desk: &Desk, hand: &Hand) -> [AnyElement; 2] {
    let items = desk.edit.layout(&board.items);
    let arranging = desk.edit.editing();
    let header = header(board, desk, items.len(), hand).into_any_element();
    if items.is_empty() && !arranging {
        let id = board.id.clone();
        let edit = Button::new("start", "Edit")
            .size(ControlSize::Sm)
            .icon(icons::PENCIL)
            .on_click(hand.press(move |app, _, _| {
                if app.charts.rows().is_empty() {
                    app.ask_chart(&id);
                } else {
                    app.start_edit();
                }
            }));
        let empty = Empty::new("empty", "No charts yet")
            .icon(icons::LAYOUT_DASHBOARD)
            .description(
                "Drag saved charts onto the board to arrange them here, filter them together and present them.",
            )
            .action(edit);
        return [header, empty.into_any_element()];
    }
    let placed = placed(app, board, items);
    // each dataset once, in the order the board reads them
    let mut used: Vec<Rc<Readings>> = Vec::new();
    for one in &placed {
        let dataset = one.chart.as_ref().and_then(|chart| app.datasets.get(&chart.dataset_id));
        if let Some(dataset) = dataset.filter(|dataset| !used.iter().any(|read| read.dataset.id == dataset.id)) {
            used.push(app.readings(dataset));
        }
    }
    let shown = Shown {
        placed: Rc::new(placed),
        fields: desk.fields(used),
        filters: board.filters.clone(),
        offers: if arranging { offers(app, items) } else { Vec::new() },
        arranging,
        hand: hand.clone(),
    };
    let path = format!("boards/{}", board.id);
    let pane = WindowedPane::new("presented", board.name.clone(), move |place, window, cx| match place {
        WindowedPlace::Pane => shown.draw(false, window, cx).into_any_element(),
        WindowedPlace::Window => {
            let board = shown.draw(true, window, cx).p(px(16.0));
            scroll_area("presented", window, cx, |area| area.child(board))
                .size_full()
                .into_any_element()
        }
    })
    .own_button()
    .fullscreen()
    .close_label("Stop presenting")
    .away_words("Presented full screen.")
    .open(app.presenting())
    .on_open_change(hand.hear(move |app, open: &bool, _, _| {
        app.go(&if *open { format!("{path}/present") } else { path.clone() });
    }));
    [header, pane.into_any_element()]
}
