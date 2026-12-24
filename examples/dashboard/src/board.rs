//! A dashboard of widgets, live. Edit puts it in edit mode: widgets are moved, sized, set up and
//! taken off, and dragged in from the palette. Done keeps that, Cancel throws it away, and Reset puts
//! the dashboard as it started in the edits.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Align, Button, ButtonVariant, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, Empty, IconButton, Menu,
    MenuItem, PageHeader, icons, zone,
};
use sokkel_gpui_charts::{DashboardArrange, DashboardEdit, DashboardEditActions, DashboardItem, DashboardWidget};

use crate::app::{Dashboards, Hand};
use crate::model::{Dashboard, Widget, WidgetKind, arranged, counted, palette};
use crate::widgets::{self, Reads};

fn more(board: &Dashboard, hand: &Hand) -> Menu {
    let (rename, duplicate, delete) = (board.id.clone(), board.id.clone(), board.id.clone());
    let items = [
        MenuItem::action(
            "Rename",
            hand.press(move |app, window, cx| app.ask_name(Some(&rename), window, cx)),
        )
        .icon(icons::PENCIL_LINE)
        .into(),
        MenuItem::action(
            "Duplicate",
            hand.press(move |app, window, cx| app.duplicate(&duplicate, window, cx)),
        )
        .icon(icons::COPY)
        .into(),
        MenuItem::Separator,
        MenuItem::action(
            "Delete",
            hand.press(move |app, _, _| app.deleting = Some(delete.clone())),
        )
        .icon(icons::TRASH_2)
        .destructive()
        .into(),
    ];
    Menu::new("more", items)
        .align(Align::End)
        .min_width(px(176.0))
        .trigger(|menu, _, cx| {
            IconButton::new("more", icons::ELLIPSIS, "More")
                .variant(ButtonVariant::Outline)
                .size(ControlSize::Sm)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

pub fn draw(app: &Dashboards, board: &Dashboard, hand: &Hand, cx: &App) -> [AnyElement; 2] {
    let edit = &app.edit;
    let own = board.id.clone();
    let actions = DashboardEditActions::new("edit", edit, &board.widgets)
        .default_layout(&board.base)
        .action(more(board, hand))
        .on_change(hand.hear(|app, edit: &DashboardEdit<Widget>, _, _| app.turn_edit(edit)))
        .on_save(hand.hear(move |app, widgets: &[Widget], window, cx| app.save_widgets(&own, widgets, window, cx)));
    let state = if app.prefs.live { "live" } else { "paused" };
    let words = if edit.editing() {
        "Drag a widget by its grip to move it, set its width, configure or remove it, and drag one in from the palette \
         to add it."
            .to_owned()
    } else {
        format!("{}, {state}.", counted(board.widgets.len(), "widget"))
    };
    let header = PageHeader::new("header", board.name.clone())
        .description(words)
        .action(actions);

    let layout = edit.layout(&board.widgets);
    if layout.is_empty() && !edit.editing() {
        let start = Button::new("start", "Edit")
            .size(ControlSize::Sm)
            .icon(icons::PENCIL)
            .on_click(hand.press(|app, _, _| app.rearrange(<[Widget]>::to_vec)));
        let nothing = Empty::new("nothing", "Nothing on this dashboard")
            .icon(icons::LAYOUT_DASHBOARD)
            .description("Edit it and drag in the widgets to show.")
            .action(start);
        return [header.into_any_element(), nothing.into_any_element()];
    }

    let mut todos = app.todos.rows().to_vec();
    // the rows are the newest first; two made at one moment keep their order
    todos.reverse();
    todos.sort_by_key(|todo| todo.created);
    let reads = Rc::new(Reads {
        live: app.live.clone(),
        todos,
        twelve_hour: app.prefs.twelve_hour,
        zone: zone(cx),
        editing: edit.editing(),
        hand: hand.clone(),
    });
    let items: Vec<DashboardItem> = layout.iter().map(Widget::item).collect();
    let widgets: Rc<[Widget]> = layout.into();
    let named = widgets.clone();
    let find = |widgets: &[Widget], item: &DashboardItem| widgets.iter().position(|widget| *widget.id == *item.id);
    let label = move |item: &DashboardItem| {
        let at = find(&named, item);
        at.map_or_else(SharedString::default, |at| named[at].title().into())
    };
    let draw = move |item: &DashboardItem, window: &mut Window, cx: &mut App| match find(&widgets, item) {
        Some(at) => widgets::draw(&widgets[at], &reads, window, cx),
        None => gpui::Empty.into_any_element(),
    };
    let offers = palette().map(|entry| {
        DashboardWidget::new(entry.id, entry.label)
            .icon(entry.icon)
            .span(entry.span)
    });
    let adds = hand.clone();
    let add = move |added: &DashboardWidget, index: usize, window: &mut Window, cx: &mut App| {
        let added = added.clone();
        adds.act(move |app, window, cx| app.add_widget(&added, index, window, cx))(window, cx);
    };
    let arrange = DashboardArrange::new("board", &items, label, draw)
        .arranging(edit.editing())
        .palette(offers, add)
        .on_configure(hand.hear(|app, item: &DashboardItem, window, cx| app.configure(&item.id, window, cx)))
        .on_change(hand.hear(|app, layout: &[DashboardItem], _, _| {
            app.rearrange(|widgets| arranged(widgets, layout));
        }));
    [header.into_any_element(), arrange.into_any_element()]
}

/// The question before the edits are thrown away.
pub fn leaving(board: &Dashboard, hand: &Hand) -> ConfirmDialog {
    let away = DialogConfirm::new("Throw away", hand.press(|app, _, _| app.leave_edit())).destructive();
    ConfirmDialog::new("leaving", "Throw the edits away?", away)
        .detail(format!("{} goes back to how it was before Edit.", board.name))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.leaving = false))
}

impl Dashboards {
    /// Hears edit mode entered, left or reset. Leaving it with changes asks first, where the person
    /// wants that; Done has kept them by then.
    fn turn_edit(&mut self, edit: &DashboardEdit<Widget>) {
        let changed = self.board().is_some_and(|board| self.edit.changed(&board.widgets));
        if !edit.editing() && changed && self.prefs.confirm_cancel {
            self.leaving = true;
        } else {
            self.edit = edit.clone();
        }
    }

    pub fn leave_edit(&mut self) {
        self.edit.cancel();
        self.leaving = false;
    }

    /// Changes the widgets being arranged, and starts to where nobody is yet.
    pub fn rearrange(&mut self, change: impl FnOnce(&[Widget]) -> Vec<Widget>) {
        let Some(board) = self.board() else { return };
        let widgets = change(self.edit.layout(&board.widgets));
        self.edit.change(&widgets);
    }

    /// Adds a widget from the palette; a note opens its text at once.
    fn add_widget(&mut self, added: &DashboardWidget, index: usize, window: &mut Window, cx: &mut gpui::Context<Self>) {
        let Some(entry) = palette().into_iter().find(|entry| added.id == entry.id) else {
            return;
        };
        let widget = Widget {
            span: added.span,
            ..entry.widget(&mut self.taken_ids())
        };
        self.rearrange(|widgets| {
            let mut widgets = widgets.to_vec();
            widgets.insert(index.min(widgets.len()), widget.clone());
            widgets
        });
        if widget.kind == WidgetKind::Note {
            self.configure(&widget.id, window, cx);
        }
    }
}
