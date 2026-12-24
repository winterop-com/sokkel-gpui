//! A dashboard: its title and description, the variables and the time, and its panels. Edit holds
//! every move, width, addition, copy and removal until Done keeps it; Cancel throws them away, and
//! Reset puts the panels the demo came with back in their places and widths.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, Button, ButtonVariant, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, Empty, IconButton,
    InlineEdit, Menu, MenuItem, PageHeader, icons, reveal,
};
use sokkel_gpui_charts::{
    DashboardArrange, DashboardEdit, DashboardEditActions, DashboardItem, DashboardWidget, VariablesBar,
};
use tidevann_shared::Demo as _;

use crate::app::{Hand, Metrics, say};
use crate::controls::{time_controls, variables};
use crate::dialogs::{Inspecting, Over};
use crate::model::{Dashboard, Panel, PanelKind, arranged, counted, widget_catalog};
use crate::panel_data::PanelData;
use crate::panels;

fn more(hand: &Hand) -> Menu {
    let items = [
        MenuItem::action(
            "Edit details",
            hand.press(|app, window, cx| app.ask_details(true, window, cx)),
        )
        .icon(icons::PENCIL_LINE)
        .into(),
        MenuItem::action("Duplicate dashboard", hand.press(Metrics::duplicate_board))
            .icon(icons::COPY_PLUS)
            .into(),
        MenuItem::Separator,
        MenuItem::action(
            "Delete dashboard",
            hand.press(|app, _, _| app.over = app.board().map(|board| Over::DeleteBoard(board.id.clone()))),
        )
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

/// A panel's menu. Its editor is a page of its own, which would leave the arranging behind.
fn panel_menu(panel: &Panel, board: &str, editing: bool, hand: &Hand) -> Vec<MenuItem> {
    let of = |act: fn(&mut Metrics, &str, &mut Window, &mut Context<Metrics>)| {
        let id = panel.id.clone();
        hand.press(move |app, window, cx| act(app, &id, window, cx))
    };
    let view = MenuItem::action("View", of(|app, id, _, _| app.viewing = Some(id.to_owned())));
    let inspect = MenuItem::action("Inspect data", of(|app, id, _, _| app.inspect(id)));
    let edit = hand.go(format!("d/{board}/edit/{}", panel.id));
    let edit = MenuItem::action("Edit", move |_, window, cx| edit(window, cx));
    let delete = MenuItem::action("Delete", of(Metrics::ask_delete_panel));
    [
        (panel.kind != PanelKind::Stat).then(|| view.icon(icons::MAXIMIZE_2).into()),
        Some(inspect.icon(icons::TABLE_2).into()),
        (!editing).then(|| edit.icon(icons::PENCIL_LINE).into()),
        Some(
            MenuItem::action("Duplicate", of(Metrics::duplicate_panel))
                .icon(icons::COPY)
                .into(),
        ),
        Some(MenuItem::Separator),
        Some(delete.icon(icons::TRASH_2).destructive().into()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn add_panel(board: &Dashboard, hand: &Hand) -> Button {
    let new = hand.go(format!("d/{}/new", board.id));
    Button::new("add", "Add panel")
        .size(ControlSize::Sm)
        .icon(icons::PLUS)
        .on_click(move |_, window, cx| new(window, cx))
}

pub fn draw(app: &Metrics, board: &Dashboard, hand: &Hand, cx: &App) -> [AnyElement; 3] {
    let edit = &app.edit;
    let title = InlineEdit::text(format!("title-{}", board.id), "Title", board.title.clone())
        .title()
        .check(|title: &SharedString| title.trim().is_empty().then_some("A dashboard needs a title."))
        .on_save(hand.hear(|app, title: &SharedString, _, _| {
            if let Some(board) = app.board_mut() {
                board.title = title.trim().to_owned();
            }
        }));
    let share = Button::new("share", "Share")
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::SHARE_2)
        .on_click(hand.press(Metrics::share));
    let mut actions = DashboardEditActions::new("edit", edit, &board.panels)
        .primary(add_panel(board, hand))
        .action(more(hand))
        .action(share)
        .on_change(hand.hear(|app, edit: &DashboardEdit<Panel>, _, _| app.edit = edit.clone()))
        .on_save(hand.hear(|app, panels: &[Panel], _, _| app.save_panels(panels.to_vec())));
    if let Some(seeded) = board.as_seeded() {
        actions = actions.default_layout(&seeded);
    }
    let mut header = PageHeader::new("header", board.title.clone())
        .title_element(title)
        .action(actions);
    if !board.description.is_empty() {
        header = header.description(board.description.clone());
    }
    let [range, refresh] = time_controls(app, hand);
    let bar = VariablesBar::new("variables", variables(app, hand))
        .end(range)
        .end(refresh);
    let head = [header.into_any_element(), bar.into_any_element()];

    let layout = edit.layout(&board.panels);
    let body = if layout.is_empty() && !edit.editing() {
        Empty::new("empty", "No panels yet")
            .icon(icons::LAYOUT_DASHBOARD)
            .description("Add a panel, pick what it reads and how it draws it, and it lands here.")
            .action(add_panel(board, hand))
            .into_any_element()
    } else {
        grid(app, board, layout, hand, cx).into_any_element()
    };
    let [header, bar] = head;
    [header, bar, body]
}

fn grid(app: &Metrics, board: &Dashboard, layout: &[Panel], hand: &Hand, _: &App) -> DashboardArrange {
    let editing = app.edit.editing();
    let shown: Rc<[(Panel, Rc<PanelData>)]> = layout.iter().map(|panel| (panel.clone(), app.read(panel))).collect();
    let find = |shown: &[(Panel, Rc<PanelData>)], item: &DashboardItem| {
        shown.iter().position(|(panel, _)| *panel.id == *item.id)
    };
    let named = shown.clone();
    let label = move |item: &DashboardItem| {
        let at = find(&named, item);
        at.map_or_else(SharedString::default, |at| named[at].0.title.clone().into())
    };
    let (viewing, focus, loading) = (app.viewing.clone(), app.focus.clone(), app.refreshing);
    let (hears, board) = (hand.clone(), board.id.clone());
    let draw = move |item: &DashboardItem, window: &mut Window, cx: &mut App| {
        let Some((panel, data)) = find(&shown, item).map(|at| &shown[at]) else {
            return gpui::Empty.into_any_element();
        };
        let view = panels::View {
            hand: &hears,
            loading,
            expanded: viewing.as_deref() == Some(&panel.id),
            menu: panel_menu(panel, &board, editing, &hears),
            preview: false,
        };
        let drawn = panels::draw(panel, data, view);
        match &focus {
            Some((id, nth)) if *id == panel.id => div()
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .child(drawn)
                .child(reveal(("focus", *nth), true, window, cx))
                .into_any_element(),
            _ => drawn,
        }
    };
    // what the dashboard has already is not offered again
    let offers = widget_catalog()
        .into_iter()
        .filter(|panel| !layout.iter().any(|one| one.title == panel.title))
        .map(|panel| {
            DashboardWidget::new(panel.id, panel.title)
                .icon(panel.kind.icon())
                .span(panel.span)
        });
    let adds = hand.clone();
    let add = move |added: &DashboardWidget, index: usize, window: &mut Window, cx: &mut App| {
        let id = added.id.clone();
        adds.act(move |app, _, _| app.add_from_palette(&id, index))(window, cx);
    };
    let items: Vec<DashboardItem> = layout.iter().map(Panel::item).collect();
    DashboardArrange::new("board", &items, label, draw)
        .arranging(editing)
        .dense(true)
        .palette(offers, add)
        .on_change(hand.hear(|app, layout: &[DashboardItem], _, _| {
            let Some(board) = app.board() else { return };
            let panels = arranged(app.edit.layout(&board.panels), layout);
            app.edit.change(&panels);
        }))
}

/// The question before a panel leaves its dashboard.
pub fn deleting_panel(panel: &Panel, hand: &Hand) -> ConfirmDialog {
    let id = panel.id.clone();
    let delete = hand.press(move |app, window, cx| {
        app.over = None;
        app.delete_panel(&id, window, cx);
    });
    ConfirmDialog::new(
        "delete-panel",
        format!("Delete {}?", panel.title),
        DialogConfirm::new("Delete", delete).destructive(),
    )
    .detail("The panel leaves this dashboard for good. What it read stays in the source.")
    .on_close(hand.hear(|app, _: &DialogClose, _, _| app.over = None))
}

/// The question before a dashboard goes with its panels.
pub fn deleting_board(board: &Dashboard, hand: &Hand) -> ConfirmDialog {
    let id = board.id.clone();
    let delete = hand.press(move |app, window, cx| {
        app.over = None;
        app.delete_board(&id, window, cx);
    });
    let panels = counted(board.panels.len(), "panel");
    let go = if board.panels.len() == 1 { "goes" } else { "go" };
    ConfirmDialog::new(
        "delete-board",
        format!("Delete {}?", board.title),
        DialogConfirm::new("Delete", delete).destructive(),
    )
    .detail(format!("Its {panels} {go} with it."))
    .on_close(hand.hear(|app, _: &DialogClose, _, _| app.over = None))
}

impl Metrics {
    /// The panels shown: those kept, or as they are being arranged.
    fn shown(&self) -> &[Panel] {
        self.board().map_or(&[], |board| self.edit.layout(&board.panels))
    }

    pub fn save_panels(&mut self, panels: Vec<Panel>) {
        if let Some(board) = self.board_mut() {
            board.panels = panels;
        }
    }

    /// Changes the panels: held while they are arranged, else kept at once and said.
    fn change(&mut self, panels: Vec<Panel>, said: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.editing() {
            self.edit.change(&panels);
        } else {
            self.save_panels(panels);
            say(said, window, cx);
        }
    }

    fn duplicate_panel(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut panels = self.shown().to_vec();
        let Some(at) = panels.iter().position(|panel| panel.id == id) else {
            return;
        };
        let title = panels[at].title.clone();
        let copy = Panel {
            id: self.next_panel_id(),
            title: format!("{title} copy"),
            ..panels[at].clone()
        };
        panels.insert(at + 1, copy);
        self.change(panels, format!("{title} duplicated"), window, cx);
    }

    /// While the panels are arranged Cancel brings one back, so it goes without asking.
    fn ask_delete_panel(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.editing() {
            self.delete_panel(id, window, cx);
        } else {
            self.over = Some(Over::DeletePanel(id.to_owned()));
        }
    }

    fn delete_panel(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (gone, left): (Vec<Panel>, Vec<Panel>) = self.shown().iter().cloned().partition(|panel| panel.id == id);
        if let Some(gone) = gone.first() {
            self.change(left, format!("{} deleted", gone.title), window, cx);
        }
    }

    pub fn inspect(&mut self, id: &str) {
        let panel = self.shown().iter().find(|panel| panel.id == id).cloned();
        self.over = panel.map(|panel| Over::Inspect(Inspecting::new(panel)));
    }

    fn add_from_palette(&mut self, id: &str, index: usize) {
        let Some(offered) = widget_catalog().into_iter().find(|panel| panel.id == id) else {
            return;
        };
        let mut panels = self.shown().to_vec();
        let panel = Panel {
            id: self.next_panel_id(),
            ..offered
        };
        panels.insert(index.min(panels.len()), panel);
        self.edit.change(&panels);
    }

    /// Makes a dashboard with copies of the panels given, listed last, and opens it.
    pub fn make_board(
        &mut self,
        title: String,
        description: String,
        panels: &[Panel],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.next_board_id();
        self.boards.push(Dashboard {
            id: id.clone(),
            title: title.clone(),
            description,
            panels: Vec::new(),
        });
        for panel in panels {
            let panel = Panel {
                id: self.next_panel_id(),
                ..panel.clone()
            };
            if let Some(made) = self.boards.last_mut() {
                made.panels.push(panel);
            }
        }
        say(format!("{title} made"), window, cx);
        self.go(&format!("d/{id}"));
    }

    fn duplicate_board(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.board() else { return };
        let (title, description) = (format!("{} copy", board.title), board.description.clone());
        let panels = self.shown().to_vec();
        self.make_board(title, description, &panels, window, cx);
    }

    /// Deletes a dashboard with its panels, and goes to the others when it was the one shown.
    fn delete_board(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.board().is_some_and(|board| board.id == id);
        let Some(at) = self.boards.iter().position(|board| board.id == id) else {
            return;
        };
        let gone = self.boards.remove(at);
        say(format!("{} deleted", gone.title), window, cx);
        if shown {
            self.go("dashboards");
        }
    }
}
