//! Every board, with how many charts it holds, in the person's order: dragged by their grips, and
//! the rail lists them so.

use gpui::{AnyElement, Context, prelude::*, px};
use sokkel_gpui::{Button, Cell, Column, ControlSize, Moved, PageHeader, RowAction, StackPlace, Table, icons};

use crate::app::{Hand, Visualizer};
use crate::dialogs::Over;
use crate::model::{Board, counted};
use crate::pages::datasets::ago;

fn columns() -> [Column<Board>; 4] {
    [
        Column::new("name", "Name", |board: &Board| Cell::text(board.name.clone()))
            .share(px(192.0), 1.0)
            .sort(|board| board.name.to_lowercase())
            .stack(StackPlace::Primary),
        Column::new("description", "Description", |board: &Board| {
            Cell::text(board.description.clone()).muted()
        })
        .share(px(224.0), 2.0),
        Column::new("charts", "Charts", |board: &Board| {
            Cell::text(board.items.len().to_string())
        })
        .width(px(96.0))
        .end()
        .sort(|board| board.items.len() as f64)
        .stack(StackPlace::Secondary),
        Column::new("updated", "Changed", |board: &Board| ago(&board.id, board.updated_at))
            .width(px(128.0))
            .sort(|board| board.updated_at as f64)
            .stack(StackPlace::Secondary),
    ]
}

impl Visualizer {
    fn move_board(&mut self, moved: &Moved, cx: &mut Context<Self>) {
        let mut order: Vec<String> = self.ordered_boards().iter().map(|board| board.id.clone()).collect();
        if moved.from < order.len() {
            let board = order.remove(moved.from);
            order.insert(moved.to.min(order.len()), board);
            self.set_prefs(|prefs| prefs.board_order = Some(order), cx);
        }
    }
}

pub fn draw(app: &Visualizer, hand: &Hand) -> [AnyElement; 2] {
    let new = Button::new("new", "New")
        .size(ControlSize::Sm)
        .icon(icons::PLUS)
        .on_click(hand.press(|app, window, cx| app.ask_board(None, None, window, cx)));
    let boards: Vec<Board> = app.ordered_boards().into_iter().cloned().collect();
    let header = PageHeader::new("header", "Boards")
        .count(counted(boards.len(), "board"))
        .description(
            "Saved charts arranged on a page, filtered together and presented full screen. Drag a board by its grip \
             to order them.",
        )
        .action(new);
    let (opens, acts) = (hand.clone(), hand.clone());
    let key = |board: &Board| board.id.clone().into();
    let table = Table::new("boards", "Boards", boards, key, columns())
        .named(|board| board.name.clone())
        .fill()
        .on_move(hand.hear(|app, moved: &Moved, _, cx| app.move_board(moved, cx)))
        .on_open(move |board, window, cx| opens.go(format!("boards/{}", board.id))(window, cx))
        .chevron()
        .actions(move |board| {
            let (edited, gone) = (board.id.clone(), board.id.clone());
            let edit = acts.act(move |app, window, cx| app.ask_board(Some(&edited), None, window, cx));
            let delete = acts.act(move |app, _, _| app.over = Some(Over::DeleteBoard(gone.clone())));
            vec![
                RowAction::new("Present", acts.go(format!("boards/{}/present", board.id)))
                    .icon(icons::PRESENTATION)
                    .inline(),
                RowAction::new("Edit details", edit).icon(icons::PENCIL_LINE),
                RowAction::new("Delete", delete)
                    .icon(icons::TRASH_2)
                    .destructive()
                    .apart(),
            ]
        })
        .row_words(|count| counted(count, "board"))
        .min_width(px(640.0))
        .empty("No boards yet. Make one and add saved charts to it.");
    [header.into_any_element(), table.into_any_element()]
}
