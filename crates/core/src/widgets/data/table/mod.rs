//! Table (sokkel-design `parts/table`): the one table, for flat rows, groups or a tree. It draws only the visible rows.
//! In a narrow container, the rows stack as cards.

mod actions;
mod bar;
mod cards;
mod column;
mod edit;
mod keys;
mod order;
mod rows;

pub use actions::RowAction;
pub use column::{
    Cell, CellEditor, CellFill, CellSave, Column, ColumnAlign, SavedCell, SortValue, StackLabel, StackPlace,
};
pub use edit::CellFocus;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use gpui::{
    AnyElement, App, AvailableSpace, ElementId, Entity, FocusHandle, Hsla, Pixels, Role, ScrollHandle, SharedString,
    Window, prelude::*, px,
};

use super::RowHeights;
use crate::parts::keep_focus;
use crate::{
    Day, InputState, Moved, PageState, PaintExt, TextExt, TextRole, Tokens, col, focus, scroll_state, spoken,
    text_width, tokens,
};
use column::{ColumnWidth, Inside, Track};
use order::{Entry, Kept, Line, Rows};

/// A column and the direction of its sort.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Sort {
    pub column: SharedString,
    pub ascending: bool,
}

impl Sort {
    /// Sorts with the smallest value first.
    pub fn up(column: impl Into<SharedString>) -> Self {
        Self {
            column: column.into(),
            ascending: true,
        }
    }

    /// Sorts with the largest value first.
    pub fn down(column: impl Into<SharedString>) -> Self {
        Self {
            column: column.into(),
            ascending: false,
        }
    }
}

/// The current page of a table, counted from 0, and the number of rows on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TablePage {
    pub page: usize,
    pub size: usize,
}

impl TablePage {
    pub fn new(page: usize, size: usize) -> Self {
        Self { page, size }
    }

    /// The nearest page there is in `count` rows.
    fn within(self, count: usize) -> Self {
        let size = self.size.max(1);
        let last = count.div_ceil(size).saturating_sub(1);
        Self {
            page: self.page.min(last),
            size,
        }
    }

    fn start(self) -> usize {
        self.page * self.size
    }
}

/// The user's own setup of a table, which a saved view keeps.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TableLayout {
    pub sort: Option<Sort>,
    pub hidden: Vec<SharedString>,
    /// The ids of the columns in the user's order. If it is empty, the table uses its own order.
    pub order: Vec<SharedString>,
    /// The columns whose width the user changed.
    pub widths: Vec<(SharedString, Pixels)>,
}

/// A tint on a full row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowTone {
    Critical,
    Warning,
    /// Makes the cells faint.
    Muted,
}

/// The view of a table that can show its rows as cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableView {
    #[default]
    Table,
    Grid,
}

/// When a row's menu button shows; a right-click opens the menu whichever it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuButton {
    Always,
    Hover,
    Never,
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type Hears<E> = Rc<dyn Fn(&E, &mut Window, &mut App)>;
type Draw<R> = Rc<dyn Fn(&R, &mut Window, &mut App) -> AnyElement>;
type Bulk = Rc<dyn Fn(&[SharedString], &mut Window, &mut App) -> AnyElement>;
type Select = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;

/// The head of a group: the key of the group's rows, the name of the group, and a dot of its color.
#[derive(Clone, Debug, PartialEq)]
pub struct TableGroup {
    key: SharedString,
    label: SharedString,
    dot: Option<Hsla>,
}

impl TableGroup {
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            dot: None,
        }
    }

    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot = Some(color);
        self
    }
}

/// Cards in the bar's grid view: at least this wide, this tall, and what draws one.
struct GridCard<R> {
    least: Pixels,
    height: Pixels,
    draw: Draw<R>,
    bare: bool,
}

/// A list of rows of the type `R`. The table is as high as its rows, and scrolls if its container is less high.
#[derive(IntoElement)]
pub struct Table<R: 'static> {
    id: ElementId,
    label: SharedString,
    columns: Vec<Column<R>>,
    rows: Rc<Vec<R>>,
    key: Rc<dyn Fn(&R) -> SharedString>,
    list: bool,
    selectable: bool,
    selected: Option<Vec<SharedString>>,
    select: Option<Select>,
    bulk: Option<Bulk>,
    on_open: Option<Hears<R>>,
    opened: Option<SharedString>,
    chevron: bool,
    sort: Option<Option<Sort>>,
    default_sort: Option<Sort>,
    on_sort: Option<Hears<Option<Sort>>>,
    layout: Option<TableLayout>,
    layout_change: Option<Rc<dyn Fn(&TableLayout, &mut Window, &mut App)>>,
    sorted_by_app: bool,
    group: Option<Rc<dyn Fn(&R) -> SharedString>>,
    groups: Vec<TableGroup>,
    group_label: Option<Rc<dyn Fn(&SharedString) -> SharedString>>,
    folded: Option<Vec<SharedString>>,
    default_folded: Vec<SharedString>,
    fold: Option<Select>,
    parent: Option<Rc<dyn Fn(&R) -> Option<SharedString>>>,
    lazy: Option<Rc<dyn Fn(&R) -> bool>>,
    refused: Option<Rc<dyn Fn(&R) -> bool>>,
    on_expand: Option<Hears<R>>,
    expand_label: Option<Rc<dyn Fn(&R, bool) -> SharedString>>,
    detail: Option<Draw<R>>,
    has_detail: Option<Rc<dyn Fn(&R) -> bool>>,
    open: Option<Vec<SharedString>>,
    default_open: Vec<SharedString>,
    on_open_change: Option<Select>,
    actions: Option<Rc<dyn Fn(&R) -> Vec<RowAction>>>,
    menu_button: MenuButton,
    inline_always: bool,
    tone: Option<Rc<dyn Fn(&R) -> Option<RowTone>>>,
    search_by: Option<Rc<dyn Fn(&R) -> String>>,
    search_words: Option<SharedString>,
    search: Option<AnyElement>,
    toolbar: Option<AnyElement>,
    /// The sizes of a page a reader picks from; none, and all rows show.
    paging: Option<Vec<usize>>,
    page: Option<TablePage>,
    default_page: Option<TablePage>,
    on_page: Option<Hears<TablePage>>,
    /// The rows given are one page of so many.
    paged_of: Option<usize>,
    select_pages: Option<Act>,
    pages_selected: bool,
    total: Option<usize>,
    more: Option<Hears<usize>>,
    more_button: bool,
    loading: bool,
    failure: Option<PageState>,
    empty: Option<SharedString>,
    nothing: Option<AnyElement>,
    card: Option<GridCard<R>>,
    view: Option<TableView>,
    default_view: TableView,
    on_view: Option<Hears<TableView>>,
    /// Its own default where the app says nothing.
    stack_below: Option<Option<Pixels>>,
    min_width: Option<Pixels>,
    compact: bool,
    auto_rows: bool,
    resizable: bool,
    reorderable: bool,
    on_move: Option<Hears<Moved>>,
    drag_kind: Option<SharedString>,
    bar: Option<bool>,
    heads: bool,
    framed: bool,
    fill: bool,
    row_words: Option<Rc<dyn Fn(usize) -> SharedString>>,
    hover: bool,
    foot: Option<SharedString>,
    cell_focus: CellFocus,
    today: Option<Day>,
    reveal: Option<SharedString>,
    reveal_opens: bool,
    reveal_focuses: bool,
    scroll: Option<ScrollHandle>,
    name: Option<Rc<dyn Fn(&R) -> SharedString>>,
}

impl<R: 'static> Table<R> {
    /// `key` gives each row a unique name. The table uses it to remember which rows are selected and open.
    ///
    /// Give the same `Rc` while the rows are the same. The table then does not read, sort or search them again, for any
    /// number of draws of the page.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        rows: impl Into<Rc<Vec<R>>>,
        key: impl Fn(&R) -> SharedString + 'static,
        columns: impl IntoIterator<Item = Column<R>>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            columns: columns.into_iter().collect(),
            rows: rows.into(),
            key: Rc::new(key),
            list: false,
            selectable: false,
            selected: None,
            select: None,
            bulk: None,
            on_open: None,
            opened: None,
            chevron: false,
            sort: None,
            default_sort: None,
            on_sort: None,
            layout: None,
            layout_change: None,
            sorted_by_app: false,
            group: None,
            groups: Vec::new(),
            group_label: None,
            folded: None,
            default_folded: Vec::new(),
            fold: None,
            parent: None,
            lazy: None,
            refused: None,
            on_expand: None,
            expand_label: None,
            detail: None,
            has_detail: None,
            open: None,
            default_open: Vec::new(),
            on_open_change: None,
            actions: None,
            menu_button: MenuButton::Always,
            inline_always: false,
            tone: None,
            search_by: None,
            search_words: None,
            search: None,
            toolbar: None,
            paging: None,
            page: None,
            default_page: None,
            on_page: None,
            paged_of: None,
            select_pages: None,
            pages_selected: false,
            total: None,
            more: None,
            more_button: false,
            loading: false,
            failure: None,
            empty: None,
            nothing: None,
            card: None,
            view: None,
            default_view: TableView::default(),
            on_view: None,
            stack_below: None,
            min_width: Some(px(768.0)),
            compact: false,
            auto_rows: false,
            resizable: true,
            reorderable: true,
            on_move: None,
            drag_kind: None,
            bar: None,
            heads: true,
            framed: true,
            fill: false,
            row_words: None,
            hover: true,
            foot: None,
            cell_focus: CellFocus::default(),
            today: None,
            reveal: None,
            reveal_opens: false,
            reveal_focuses: false,
            scroll: None,
            name: None,
        }
    }

    /// The name of a row in messages and for a screen reader, such as when the row moves. The default is its key.
    pub fn named<S: Into<SharedString>>(mut self, name: impl Fn(&R) -> S + 'static) -> Self {
        self.name = Some(Rc::new(move |row| name(row).into()));
        self
    }

    /// A short list. It has no bar unless it has a search or tools, and a gap separates its columns. Its rows stack
    /// when the columns do not fit.
    pub fn list(mut self) -> Self {
        self.list = true;
        self.min_width = None;
        self
    }

    /// Adds a checkbox to each row and to the head. The bar shows the number of selected rows.
    pub fn selectable(mut self) -> Self {
        self.selectable = true;
        self
    }

    /// The selected rows, when the app controls them. Without it, the table controls them itself.
    pub fn selected<I: Into<SharedString>>(mut self, keys: impl IntoIterator<Item = I>) -> Self {
        self.selected = Some(keys.into_iter().map(Into::into).collect());
        self.selectable()
    }

    pub fn on_select(mut self, select: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// The actions in the bar for the selected rows.
    pub fn bulk<E: IntoElement>(
        mut self,
        bulk: impl Fn(&[SharedString], &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.bulk = Some(Rc::new(move |keys, window, cx| {
            bulk(keys, window, cx).into_any_element()
        }));
        self
    }

    /// Called with the row that the user opens with a press or Enter.
    pub fn on_open(mut self, open: impl Fn(&R, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(open));
        self
    }

    /// The row whose detail shows beside the table.
    pub fn opened(mut self, key: impl Into<Option<SharedString>>) -> Self {
        self.opened = key.into();
        self
    }

    /// A chevron at the end of each row. A press opens the row's own page.
    pub fn chevron(mut self) -> Self {
        self.chevron = true;
        self
    }

    /// The sort of the table, when the app controls it.
    pub fn sort(mut self, sort: impl Into<Option<Sort>>) -> Self {
        self.sort = Some(sort.into());
        self
    }

    /// The sort at the start.
    pub fn default_sort(mut self, sort: impl Into<Option<Sort>>) -> Self {
        self.default_sort = sort.into();
        self
    }

    pub fn on_sort(mut self, change: impl Fn(&Option<Sort>, &mut Window, &mut App) + 'static) -> Self {
        self.on_sort = Some(Rc::new(change));
        self
    }

    /// The sort and the columns, when the app controls them, such as from a saved view. Without it, the table controls
    /// them itself.
    pub fn layout(mut self, layout: TableLayout) -> Self {
        self.layout = Some(layout);
        self
    }

    /// Called with the layout each time the user changes it.
    pub fn on_layout(mut self, change: impl Fn(&TableLayout, &mut Window, &mut App) + 'static) -> Self {
        self.layout_change = Some(Rc::new(change));
        self
    }

    /// The app gives the rows in their order. The heads only show which order it is.
    pub fn sorted_by_app(mut self) -> Self {
        self.sorted_by_app = true;
        self
    }

    /// Puts the rows into groups, with a head for each name.
    pub fn group_by<S: Into<SharedString>>(mut self, group: impl Fn(&R) -> S + 'static) -> Self {
        self.group = Some(Rc::new(move |row| group(row).into()));
        self
    }

    /// The heads of the groups and their order. A group that is not in the list comes after the others, with its key as
    /// its name.
    pub fn groups(mut self, groups: impl IntoIterator<Item = TableGroup>) -> Self {
        self.groups = groups.into_iter().collect();
        self
    }

    /// The name in the head of a group that is not in [`Table::groups`], from its key. Those groups are in the order of
    /// the rows.
    pub fn group_label<S: Into<SharedString>>(mut self, label: impl Fn(&SharedString) -> S + 'static) -> Self {
        self.group_label = Some(Rc::new(move |key| label(key).into()));
        self
    }

    /// The folded groups, by key, when the app controls them.
    pub fn folded_groups<I: Into<SharedString>>(mut self, keys: impl IntoIterator<Item = I>) -> Self {
        self.folded = Some(keys.into_iter().map(Into::into).collect());
        self
    }

    /// The groups that are folded at the start.
    pub fn default_folded_groups<I: Into<SharedString>>(mut self, keys: impl IntoIterator<Item = I>) -> Self {
        self.default_folded = keys.into_iter().map(Into::into).collect();
        self
    }

    /// Called with the folded groups when a group folds or opens.
    pub fn on_fold(mut self, fold: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.fold = Some(Rc::new(fold));
        self
    }

    /// Makes the rows a tree. The function gives the key of the row above each row.
    pub fn parent(mut self, parent: impl Fn(&R) -> Option<SharedString> + 'static) -> Self {
        self.parent = Some(Rc::new(parent));
        self
    }

    /// Whether a row has children that are not among the rows. When the user opens such a row, [`Table::on_expand`] is
    /// called to get them.
    pub fn lazy(mut self, lazy: impl Fn(&R) -> bool + 'static) -> Self {
        self.lazy = Some(Rc::new(lazy));
        self
    }

    pub fn on_expand(mut self, expand: impl Fn(&R, &mut Window, &mut App) + 'static) -> Self {
        self.on_expand = Some(Rc::new(expand));
        self
    }

    /// Whether the children of a [`Table::lazy`] row did not arrive. A line below the row shows this, and its Try again
    /// button calls [`Table::on_expand`] again.
    pub fn refused(mut self, refused: impl Fn(&R) -> bool + 'static) -> Self {
        self.refused = Some(Rc::new(refused));
        self
    }

    /// The name of the control that opens or closes a row: "Show the tokens of ada". The function gets true while the
    /// row is open.
    pub fn expand_label<S: Into<SharedString>>(mut self, label: impl Fn(&R, bool) -> S + 'static) -> Self {
        self.expand_label = Some(Rc::new(move |row, open| label(row, open).into()));
        self
    }

    /// The content that opens below a row.
    pub fn detail<E: IntoElement>(mut self, detail: impl Fn(&R, &mut Window, &mut App) -> E + 'static) -> Self {
        self.detail = Some(Rc::new(move |row, window, cx| {
            detail(row, window, cx).into_any_element()
        }));
        self
    }

    /// The rows that have a detail. The default is all of them.
    pub fn has_detail(mut self, has: impl Fn(&R) -> bool + 'static) -> Self {
        self.has_detail = Some(Rc::new(has));
        self
    }

    /// The rows that are open, with their children or their detail, when the app controls them.
    pub fn open<I: Into<SharedString>>(mut self, keys: impl IntoIterator<Item = I>) -> Self {
        self.open = Some(keys.into_iter().map(Into::into).collect());
        self
    }

    /// Called with the open rows when a row opens or closes.
    pub fn on_open_change(mut self, change: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.on_open_change = Some(Rc::new(change));
        self
    }

    /// The rows that are open at the start.
    pub fn default_open<I: Into<SharedString>>(mut self, keys: impl IntoIterator<Item = I>) -> Self {
        self.default_open = keys.into_iter().map(Into::into).collect();
        self
    }

    /// The menu of a row, from the button at its end or a right-click, and the actions on the row itself.
    pub fn actions(mut self, actions: impl Fn(&R) -> Vec<RowAction> + 'static) -> Self {
        self.actions = Some(Rc::new(actions));
        self
    }

    /// Shows the menu button only on the row under the pointer or with the keyboard focus.
    pub fn actions_on_hover(mut self) -> Self {
        self.menu_button = MenuButton::Hover;
        self
    }

    /// Removes the menu button. The user gets the actions with a right-click, Shift+F10, or from the row itself.
    pub fn no_action_button(mut self) -> Self {
        self.menu_button = MenuButton::Never;
        self
    }

    /// Shows the inline actions on every row.
    pub fn inline_always(mut self) -> Self {
        self.inline_always = true;
        self
    }

    pub fn tone(mut self, tone: impl Fn(&R) -> Option<RowTone> + 'static) -> Self {
        self.tone = Some(Rc::new(tone));
        self
    }

    /// Adds the table's own search field, first in the bar. It shows the rows whose text contains every typed word.
    pub fn search_by(mut self, text: impl Fn(&R) -> String + 'static) -> Self {
        self.search_by = Some(Rc::new(text));
        self
    }

    /// The name of the table's own search field, in place of "Search".
    pub fn search_words(mut self, words: impl Into<SharedString>) -> Self {
        self.search_words = Some(words.into());
        self
    }

    /// The words for the number of rows in the bar, in place of "3 rows".
    pub fn row_words(mut self, words: impl Fn(usize) -> String + 'static) -> Self {
        self.row_words = Some(Rc::new(move |count| words(count).into()));
        self
    }

    /// The app's own search field, first in the bar.
    pub fn search(mut self, field: impl IntoElement) -> Self {
        self.search = Some(field.into_any_element());
        self
    }

    /// Tools in the bar, such as filters.
    pub fn toolbar(mut self, tools: impl IntoElement) -> Self {
        self.toolbar = Some(tools.into_any_element());
        self
    }

    /// Shows one page at a time, with a pager at the bottom. The user chooses one of these sizes, and the first one is
    /// the size at the start.
    pub fn paging(mut self, sizes: impl IntoIterator<Item = usize>) -> Self {
        self.paging = Some(sizes.into_iter().collect());
        self
    }

    /// The current page, when the app controls it.
    pub fn page(mut self, page: TablePage) -> Self {
        self.page = Some(page);
        self
    }

    /// The page at the start.
    pub fn default_page(mut self, page: TablePage) -> Self {
        self.default_page = Some(page);
        self
    }

    pub fn on_page(mut self, turn: impl Fn(&TablePage, &mut Window, &mut App) + 'static) -> Self {
        self.on_page = Some(Rc::new(turn));
        self
    }

    /// The app gives only the rows of [`Table::page`], from a `total` number of rows.
    pub fn paged_by_app(mut self, total: usize) -> Self {
        self.paged_of = Some(total);
        self
    }

    /// For [`Table::paged_by_app`]. When all the rows of the page are selected, the bar shows a button that selects
    /// every row on every page. The app must select them.
    pub fn on_select_pages(mut self, select: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.select_pages = Some(Rc::new(select));
        self
    }

    /// Whether every row on every page is selected in the app.
    pub fn pages_selected(mut self, selected: bool) -> Self {
        self.pages_selected = selected;
        self
    }

    /// The number of all rows, if the app does not give them all.
    pub fn total(mut self, total: usize) -> Self {
        self.total = Some(total);
        self
    }

    /// There are more rows. Called when the user comes near the last ones, with the number of rows that are here.
    pub fn on_more(mut self, more: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.more = Some(Rc::new(more));
        self
    }

    /// Gets more rows with a button after the last row.
    pub fn more_button(mut self) -> Self {
        self.more_button = true;
        self
    }

    /// The app loads the rows now.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// The app could not read the rows. The content of [`PageState::failed`] shows in their place.
    pub fn failed(mut self, failure: impl Into<Option<PageState>>) -> Self {
        self.failure = failure.into();
        self
    }

    /// The text when there are no rows.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }

    /// An element in place of the rows when there are none, such as an [`crate::Empty`].
    pub fn empty_element(mut self, nothing: impl IntoElement) -> Self {
        self.nothing = Some(nothing.into_any_element());
        self
    }

    /// Lets the user also see the rows as a grid of cards. Each card is at least `least` wide, and `height` high.
    pub fn card<E: IntoElement>(
        mut self,
        least: impl Into<Pixels>,
        height: impl Into<Pixels>,
        draw: impl Fn(&R, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.card = Some(GridCard {
            least: least.into(),
            height: height.into(),
            draw: Rc::new(move |row, window, cx| draw(row, window, cx).into_any_element()),
            bare: false,
        });
        self
    }

    /// The cards in the grid draw their own frame, as an [`ItemCard`](crate::ItemCard) does when it fills its
    /// container.
    pub fn bare_cards(mut self) -> Self {
        if let Some(card) = &mut self.card {
            card.bare = true;
        }
        self
    }

    /// Whether the rows or their cards show, when the app controls this.
    pub fn view(mut self, view: TableView) -> Self {
        self.view = Some(view);
        self
    }

    /// The view at the start: the rows or the cards.
    pub fn default_view(mut self, view: TableView) -> Self {
        self.default_view = view;
        self
    }

    pub fn on_view(mut self, change: impl Fn(&TableView, &mut Window, &mut App) + 'static) -> Self {
        self.on_view = Some(Rc::new(change));
        self
    }

    /// Stacks the rows in a container that is narrower than this width and than the columns. With `None`, the rows
    /// never stack. The default is 576. For a [`Table::list`], it is 480, and a list also stacks when its columns do
    /// not fit.
    pub fn stack_below(mut self, width: impl Into<Option<Pixels>>) -> Self {
        self.stack_below = Some(width.into());
        self
    }

    /// The minimum width of all the columns together. Below it, the table scrolls sideways. The default for a table
    /// is 768.
    pub fn min_width(mut self, width: impl Into<Option<Pixels>>) -> Self {
        self.min_width = width.into();
        self
    }

    /// When stacked, a row is its title above one muted line with the other facts.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Each row is as high as its highest cell.
    pub fn auto_rows(mut self) -> Self {
        self.auto_rows = true;
        self
    }

    /// The user cannot change the widths or the order of the columns.
    pub fn fixed_columns(mut self) -> Self {
        self.resizable = false;
        self.reorderable = false;
        self
    }

    /// Lets the user put the rows in order, with a grip or with Alt and the arrows. This has no effect for rows in a
    /// tree or in groups, or for rows that are sorted or searched.
    pub fn on_move(mut self, moved: impl Fn(&Moved, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(moved));
        self
    }

    /// The kind of the rows for a drag, which other components use to accept them. The rows then have their grips, also
    /// if the user cannot put them in order here.
    pub fn drag_kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.drag_kind = Some(kind.into());
        self
    }

    /// Whether the bar shows while no row is selected.
    pub fn bar(mut self, bar: bool) -> Self {
        self.bar = Some(bar);
        self
    }

    pub fn no_heads(mut self) -> Self {
        self.heads = false;
        self
    }

    /// Removes the table's own frame, for a place inside something that has a frame. An example is a [`crate::Section`]
    /// that is `flush`, with the count beside its title.
    pub fn unframed(mut self) -> Self {
        self.framed = false;
        self
    }

    /// Fills the height that is left in its container, for any number of rows. The container must be a flex column.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Removes the tint on the row under the pointer.
    pub fn no_hover(mut self) -> Self {
        self.hover = false;
        self
    }

    /// A line below the rows.
    pub fn foot(mut self, words: impl Into<SharedString>) -> Self {
        self.foot = Some(words.into());
        self
    }

    /// The mark of the active cell, where the user edits cells.
    pub fn cell_focus(mut self, focus: CellFocus) -> Self {
        self.cell_focus = focus;
        self
    }

    /// The day with the mark for today in the calendar of a cell. The default is the day of the clock.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    /// Scrolls to this row and opens the rows above it in the tree. This occurs one time for each change of the key.
    pub fn reveal(mut self, key: impl Into<Option<SharedString>>) -> Self {
        self.reveal = key.into();
        self
    }

    /// Also opens the revealed row, with its children or its detail.
    pub fn reveal_opens(mut self) -> Self {
        self.reveal_opens = true;
        self
    }

    /// Moves the focus to the table when it reveals a row, such as a row that the user chose in a search.
    pub fn reveal_focuses(mut self) -> Self {
        self.reveal_focuses = true;
        self
    }

    /// The scroll position of the rows, when the app keeps it. A table that is drawn again with the same handle has the
    /// same position as before.
    pub fn scroll(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }
}

struct TableState {
    sort: Option<Sort>,
    hidden: HashSet<SharedString>,
    /// The columns' ids in the order a reader put them.
    order: Vec<SharedString>,
    widths: HashMap<SharedString, Pixels>,
    /// The layout the app gave last, and the one it was told last.
    given: Option<TableLayout>,
    told: Option<TableLayout>,
    open: HashSet<SharedString>,
    folded: HashSet<SharedString>,
    /// The row the keyboard is on.
    active: Option<SharedString>,
    /// Where it stood, for the row that takes over when it goes.
    stood: usize,
    /// The head it is on, in the head row.
    head: Option<SharedString>,
    anchor: Option<SharedString>,
    selected: Vec<SharedString>,
    page: Option<TablePage>,
    grid: bool,
    /// Whether the rows were last drawn stacked, for the bar over them.
    stacked: bool,
    heights: HashMap<LineKey, Pixels>,
    /// What the rows came to when last drawn.
    kept: Option<Rc<Kept>>,
    /// The widest controls seen at a row's end.
    end: Pixels,
    over: Option<SharedString>,
    menu: Option<SharedString>,
    reveal: Option<SharedString>,
    /// The row scrolled to in the frame before, whose neighbors may not be as tall as was guessed.
    sought: Option<SharedString>,
    revealed: Option<SharedString>,
    /// The column the keyboard is on where cells are edited.
    cell: Option<SharedString>,
    editing: Option<edit::Editing>,
    /// What was typed in cells that refused it, by row and column, and why.
    refused: HashMap<(SharedString, SharedString), edit::Refused>,
    /// The row a dragged one would go before.
    drop: Option<usize>,
    dragged: Option<SharedString>,
    /// How many rows there were when more were last asked for.
    asked: Option<usize>,
    said: SharedString,
    /// How often a row was moved, so the same words are heard again.
    moves: usize,
}

/// The view last drawn, for what is heard outside of drawing.
struct Live<R: 'static>(Weak<View<R>>);

/// A line by what it is of, which its height is kept by.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum LineKey {
    Group(SharedString),
    Row(SharedString),
    Card(SharedString),
    Detail(SharedString),
    Refused(SharedString),
}

/// A table as it stands in one frame, for what draws it and what hears its keys.
struct View<R: 'static> {
    table: Rc<Table<R>>,
    state: Entity<TableState>,
    kept: Rc<Kept>,
    keys: Rc<[SharedString]>,
    live: Entity<Live<R>>,
    sort: Option<Sort>,
    /// The page shown, of a table that has them.
    page: Option<TablePage>,
    /// The rows open to their children or their detail.
    open: HashSet<SharedString>,
    /// The columns shown, by their place in the table's.
    shown: Vec<usize>,
    tracks: Vec<Track>,
    /// How wide each shown head's name is on one line, its sort arrow included.
    heads: Vec<Pixels>,
    lines: Vec<Line>,
    /// The rows among the lines.
    flat: Vec<Entry>,
    /// How many top rows there are over all pages.
    count: usize,
    /// The top rows over all pages.
    top: Vec<usize>,
    selected: HashSet<SharedString>,
    search: Option<Entity<InputState>>,
    /// Whether the rows can be put in order now, and whether they are dragged by a grip: to be put
    /// in order, or out to another part.
    reorders: bool,
    grips: bool,
    focus: FocusHandle,
    focused: bool,
    keyboard: bool,
    /// The row the keyboard is on, by its place.
    active: usize,
    edits: bool,
    /// Whether its rows open to others or to a detail.
    opens: bool,
    failed: bool,
    scroll: ScrollHandle,
    end: Pixels,
    pad: Pixels,
    row: Pixels,
    head: Pixels,
    /// The lines' heights, worked out once a frame.
    placed: RefCell<Option<(Mode, RowHeights)>>,
}

/// How the rows are laid out in the width there is.
#[derive(Clone, Debug, PartialEq)]
struct Layout {
    mode: Mode,
    /// The width the table has, and the width its rows take.
    room: Pixels,
    total: Pixels,
    widths: Vec<Pixels>,
    head: Pixels,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Columns,
    /// A card to a line.
    Cards,
    /// Stacked rows of a list, one under the other.
    Listed,
    /// The app's cards, so many to a line.
    Grid(usize),
}

const SELECT: Pixels = px(40.0);
const GAP: Pixels = px(12.0);
const CARD_GAP: Pixels = px(16.0);
const ARROW: Pixels = px(18.0);
/// A row's own grip, and the room after it.
const GRIP: Pixels = px(24.0);
/// How many rows are read for the width of a column as wide as its content.
const MEASURED: usize = 60;

impl TableState {
    fn new<R>(table: &Table<R>) -> Self {
        let hidden = table.columns.iter().filter(|column| column.hidden);
        Self {
            sort: table.default_sort.clone(),
            hidden: hidden.map(|column| column.id.clone()).collect(),
            order: Vec::new(),
            widths: HashMap::new(),
            given: None,
            told: None,
            open: table.default_open.iter().cloned().collect(),
            folded: table.default_folded.iter().cloned().collect(),
            active: None,
            stood: 0,
            head: None,
            anchor: None,
            selected: Vec::new(),
            page: table.default_page,
            grid: table.default_view == TableView::Grid,
            stacked: false,
            heights: HashMap::new(),
            kept: None,
            end: px(0.0),
            over: None,
            menu: None,
            reveal: None,
            sought: None,
            revealed: None,
            cell: None,
            editing: None,
            refused: HashMap::new(),
            drop: None,
            dragged: None,
            asked: None,
            said: SharedString::default(),
            moves: 0,
        }
    }

    fn layout<R>(&self, columns: &[Column<R>]) -> TableLayout {
        let ids = || columns.iter().map(|column| column.id.clone());
        TableLayout {
            sort: self.sort.clone(),
            hidden: ids().filter(|id| self.hidden.contains(id)).collect(),
            order: self.order.clone(),
            widths: ids()
                .filter_map(|id| self.widths.get(&id).map(|width| (id, *width)))
                .collect(),
        }
    }

    /// Takes a layout the app gives anew, and answers one the reader changed, to tell the app.
    fn follow_layout<R>(&mut self, table: &Table<R>) -> Option<TableLayout> {
        if let Some(given) = &table.layout
            && self.given.as_ref() != Some(given)
        {
            self.given = Some(given.clone());
            // what it was just told comes back: the reader may be further on already
            if self.told.as_ref() != Some(given) {
                self.sort = given.sort.clone();
                self.hidden = given.hidden.iter().cloned().collect();
                self.order = given.order.clone();
                self.widths = given.widths.iter().cloned().collect();
                self.told = Some(self.layout(&table.columns));
            }
        }
        let now = self.layout(&table.columns);
        let first = self.told.is_none();
        let new = self.told.as_ref() != Some(&now);
        self.told = Some(now.clone());
        (new && !first).then_some(now)
    }
}

impl TableState {
    /// Takes what the rows came to, and lets go of what was kept of rows that are gone.
    fn keep(&mut self, kept: &Rc<Kept>) {
        let same = self.kept.as_ref().is_some_and(|was| Rc::ptr_eq(&was.keys, &kept.keys));
        if !same {
            self.asked = None;
            let here: HashSet<&SharedString> = kept.keys.iter().collect();
            self.heights.retain(|line, _| match line {
                LineKey::Group(_) => true,
                LineKey::Row(key) | LineKey::Card(key) | LineKey::Detail(key) | LineKey::Refused(key) => {
                    here.contains(key)
                }
            });
            self.refused.retain(|(row, _), _| here.contains(row));
        }
        self.kept = Some(kept.clone());
    }
}

impl<R: 'static> View<R> {
    fn new(
        table: Rc<Table<R>>,
        state: Entity<TableState>,
        search: Option<Entity<InputState>>,
        live: Entity<Live<R>>,
        own: &crate::Focus,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let sort = table.sort.clone().unwrap_or_else(|| state.read(cx).sort.clone());
        let query = search.as_ref().map(|search| search.read(cx).value().to_lowercase());
        let query = query.filter(|query| !query.trim().is_empty());
        let kept = Kept::renewed(state.read(cx).kept.as_ref(), &table, sort.as_ref(), query);
        let was = state.read(cx).kept.clone();
        let searched = was.is_some_and(|was| was.query != kept.query);
        state.update(cx, |state, _| state.keep(&kept));
        let keys = kept.keys.clone();
        let now = state.read(cx);

        let mut shown = ordered(&table.columns, &now.order);
        shown.retain(|at| !now.hidden.contains(&table.columns[*at].id));

        let groups: Option<Vec<SharedString>> = table
            .group
            .as_ref()
            .map(|group| table.rows.iter().map(|r| group(r)).collect());
        let detailed =
            |row: usize| table.detail.is_some() && table.has_detail.as_ref().is_none_or(|has| has(&table.rows[row]));
        let order: Vec<SharedString> = table.groups.iter().map(|group| group.key.clone()).collect();
        let folded = table.folded.as_ref().map(|keys| keys.iter().cloned().collect());
        let open: HashSet<SharedString> = match &table.open {
            Some(keys) => keys.iter().cloned().collect(),
            None => now.open.clone(),
        };
        let rows = Rows {
            keys: &keys,
            tree: &kept.tree,
            groups: groups.as_deref(),
            order: &order,
            found: kept.found.as_deref(),
            lazy: &|row| table.lazy.as_ref().is_some_and(|lazy| lazy(&table.rows[row])),
            refused: &|row| table.refused.as_ref().is_some_and(|refused| refused(&table.rows[row])),
            detailed: &detailed,
            open: &open,
            folded: folded.as_ref().unwrap_or(&now.folded),
        };
        let top = rows.top();
        let count = table.paged_of.unwrap_or(top.len());
        let page = table.paging.as_ref().map(|sizes| {
            let first = TablePage::new(0, sizes.first().copied().unwrap_or(25));
            let page = table.page.or(now.page).unwrap_or(first);
            // what a search finds is read from its start
            let page = if searched { TablePage { page: 0, ..page } } else { page };
            page.within(count)
        });
        let lines = match page.filter(|_| table.paged_of.is_none()) {
            Some(page) => rows.lines(&top[page.start()..(page.start() + page.size).min(count)]),
            None => rows.lines(&top),
        };
        let flat: Vec<Entry> = lines
            .iter()
            .filter_map(|line| match line {
                Line::Row(entry) => Some(*entry),
                _ => None,
            })
            .collect();

        let known = now.active.as_ref();
        let found = known.and_then(|key| flat.iter().position(|entry| keys[entry.row] == *key));
        let active = found.unwrap_or(now.stood).min(flat.len().saturating_sub(1));
        let searching = kept.found.is_some();
        // rows move only while they stand as given, in one list
        let one = table.group.is_none() && table.parent.is_none();
        let reorders = table.on_move.is_some() && sort.is_none() && one && !searching;
        let grips = reorders || (table.drag_kind.is_some() && one);
        let resized = now.widths.clone();
        let selected = table
            .selected
            .as_ref()
            .unwrap_or(&now.selected)
            .iter()
            .cloned()
            .collect();
        let head_role = |text: &SharedString, window: &Window| text_width(text, TextRole::ColumnHead, t, window);
        let pad = if table.list { px(0.0) } else { px(24.0) };
        let mut tracks = Vec::new();
        let mut heads = Vec::new();
        for (place, at) in shown.iter().enumerate() {
            let column = &table.columns[*at];
            let arrow = if column.sort.is_some() { ARROW } else { px(0.0) };
            let grip = if place == 0 && grips { GRIP } else { px(0.0) };
            heads.push(head_role(&column.header, window) + arrow + grip + pad);
            let wide = resized.get(&column.id).copied();
            tracks.push(match (wide, column.width) {
                (Some(width), _) => Track::Fixed(width),
                (None, ColumnWidth::Fixed(width)) => Track::Fixed(width + grip),
                (None, ColumnWidth::Share { least, share }) => Track::Share(least + grip, share),
                (None, ColumnWidth::Content { least, most }) => {
                    let words = column.header.split_whitespace().map(|word| word.to_owned().into());
                    let word = words.map(|word| head_role(&word, window)).fold(px(0.0), Pixels::max);
                    let mut widest = px(0.0);
                    for entry in flat.iter().take(MEASURED) {
                        let cell = (column.cell)(&table.rows[entry.row], window, cx);
                        widest = widest.max(rows::cell_width(cell, t, window, cx));
                    }
                    let opens = place == 0 && (table.parent.is_some() || table.detail.is_some());
                    let before = grip + if opens { px(24.0) } else { px(0.0) };
                    let head = heads[heads.len() - 1];
                    let wide = (widest + before + pad).max(head).max(least).min(most);
                    Track::Fixed(wide.max(word + arrow + grip + pad))
                }
            });
        }
        let end = actions::end_width(&table, &flat, state.read(cx).end, t, window);
        state.update(cx, |state, _| {
            state.stood = active;
            if searched && page.is_some() {
                state.page = page;
            }
        });
        if let Some((turn, page)) = table.on_page.clone().zip(page).filter(|_| searched) {
            window.defer(cx, move |window, cx| turn(&page, window, cx));
        }
        Self {
            sort,
            shown,
            tracks,
            heads,
            lines,
            flat,
            count,
            top,
            selected,
            search,
            reorders,
            grips,
            focus: own.handle.clone(),
            focused: own.handle.contains_focused(window, cx),
            keyboard: own.visible,
            active,
            page,
            open,
            live,
            edits: table.columns.iter().any(|column| column.edit.is_some()),
            failed: false,
            opens: table.parent.is_some() || table.detail.is_some() || table.lazy.is_some(),
            scroll: match &table.scroll {
                Some(scroll) => scroll.clone(),
                None => scroll_state(table.id.clone(), window, cx),
            },
            end,
            pad: t.density("panel-pad"),
            row: t.density("row"),
            head: if table.list {
                t.density("panel-head")
            } else {
                t.density("row")
            },
            keys,
            kept,
            placed: RefCell::default(),
            state,
            table,
        }
    }

    fn data(&self, entry: &Entry) -> &R {
        &self.table.rows[entry.row]
    }

    fn column(&self, place: usize) -> &Column<R> {
        &self.table.columns[self.shown[place]]
    }

    fn empty(&self) -> bool {
        self.lines.is_empty() && !self.table.loading && !self.failed
    }

    fn layout(&self, room: Pixels, cx: &App) -> Layout {
        let table = &self.table;
        let select = if table.selectable { SELECT } else { px(0.0) };
        let gaps = if table.list {
            let cells = self.shown.len() + usize::from(table.selectable) + usize::from(self.end > px(0.0));
            GAP * cells.saturating_sub(1) as f32 + self.pad * 2.0
        } else {
            px(0.0)
        };
        let least = self.tracks.iter().map(|track| track.least()).sum::<Pixels>() + select + self.end + gaps;
        let columns = least.max(table.min_width.unwrap_or_default());
        let below = table
            .stack_below
            .unwrap_or(Some(px(if table.list { 480.0 } else { 576.0 })));
        let stacked = below.is_some_and(|below| {
            room < if table.min_width.is_none() {
                below.max(columns)
            } else {
                below.min(columns)
            }
        });
        let mode = match &table.card {
            Some(card) if self.is_grid(cx) && !stacked => {
                let per = ((room - CARD_GAP) / (card.least + CARD_GAP)).floor().max(1.0);
                Mode::Grid(per as usize)
            }
            _ if stacked && table.list => Mode::Listed,
            _ if stacked => Mode::Cards,
            _ => Mode::Columns,
        };
        let total = room.max(columns);
        let widths = column::widths(&self.tracks, total - select - self.end - gaps);
        let wraps = (0..self.shown.len()).any(|place| {
            // the arrow takes its room once it shows; a name of one word is cut, never broken
            let column = self.column(place);
            let sorted = self.sort.as_ref().is_some_and(|sort| sort.column == column.id);
            let hidden = if column.sort.is_some() && !sorted {
                ARROW
            } else {
                px(0.0)
            };
            column.head.is_none() && self.heads[place] - hidden > widths[place] && column.header.contains(' ')
        });
        let bands = self.shown.iter().any(|at| table.columns[*at].band.is_some());
        let mut head = px(0.0);
        if table.heads && mode == Mode::Columns && !self.shown.is_empty() {
            let drawn = self.shown.iter().filter_map(|at| table.columns[*at].head.as_ref());
            let drawn = drawn.map(|head| head.height).max().unwrap_or_default();
            head += drawn.max(self.head + if wraps { px(24.0) } else { px(0.0) });
            head += if bands { self.head } else { px(0.0) };
        }
        Layout {
            mode,
            room,
            total: if mode == Mode::Columns { total } else { room },
            widths,
            head,
        }
    }

    /// The heights the lines are placed by, and whether they are only what is known so far.
    fn heights(&self, layout: &Layout, cx: &App) -> (RowHeights, bool) {
        let state = self.state.read(cx);
        let cards = layout.mode != Mode::Columns;
        let known = |line: &Line, guess: Pixels| {
            let height = state.heights.get(&self.line_key(line, cards)).copied();
            height.unwrap_or(guess)
        };
        match layout.mode {
            Mode::Grid(per) => {
                let tall = self.table.card.as_ref().map_or(px(0.0), |card| card.height) + CARD_GAP;
                (RowHeights::Even(self.flat.len().div_ceil(per), tall), false)
            }
            Mode::Columns if !self.table.auto_rows && self.table.detail.is_none() => {
                (RowHeights::Even(self.lines.len(), self.row), false)
            }
            mode => {
                if let Some((_, heights)) = self.placed.borrow().as_ref().filter(|(of, _)| *of == mode) {
                    return (heights.clone(), true);
                }
                let card = cards::guess(self, mode);
                let line = |line: &Line| match line {
                    Line::Row(_) if mode == Mode::Columns && !self.table.auto_rows => self.row,
                    Line::Row(_) if mode == Mode::Columns => known(line, self.row),
                    Line::Row(_) => known(line, card),
                    Line::Group { .. } => known(line, self.row),
                    Line::Detail(_) => known(line, px(96.0)),
                    Line::Refused(_) => known(line, self.row),
                };
                let heights = RowHeights::each(self.lines.iter().map(line));
                self.placed.replace(Some((mode, heights.clone())));
                (heights, true)
            }
        }
    }

    /// What the height of a line is kept by, among the columns or among the `cards`.
    fn line_key(&self, line: &Line, cards: bool) -> LineKey {
        match line {
            Line::Row(entry) if cards => LineKey::Card(self.keys[entry.row].clone()),
            Line::Row(entry) => LineKey::Row(self.keys[entry.row].clone()),
            Line::Group { name, .. } => LineKey::Group(name.clone()),
            Line::Detail(row) => LineKey::Detail(self.keys[*row].clone()),
            Line::Refused(entry) => LineKey::Refused(self.keys[entry.row].clone()),
        }
    }

    fn update(&self, cx: &mut App, change: impl FnOnce(&mut TableState)) {
        self.state.update(cx, |state, cx| {
            change(state);
            cx.notify();
        });
    }

    /// Whether the reader asked for the cards.
    fn is_grid(&self, cx: &App) -> bool {
        let held = self.table.view.map(|view| view == TableView::Grid);
        self.table.card.is_some() && held.unwrap_or(self.state.read(cx).grid)
    }

    fn set_view(&self, view: TableView, window: &mut Window, cx: &mut App) {
        self.scroll.set_offset(Default::default());
        self.update(cx, |state| state.grid = view == TableView::Grid);
        if let Some(change) = self.table.on_view.clone() {
            change(&view, window, cx);
        }
    }

    fn is_folded(&self, group: &SharedString, cx: &App) -> bool {
        match &self.table.folded {
            Some(keys) => keys.contains(group),
            None => self.state.read(cx).folded.contains(group),
        }
    }

    fn turn_fold(&self, group: &SharedString, window: &mut Window, cx: &mut App) {
        let held = &self.state.read(cx).folded;
        let mut folded: HashSet<SharedString> = match &self.table.folded {
            Some(keys) => keys.iter().cloned().collect(),
            None => held.clone(),
        };
        if !folded.remove(group) {
            folded.insert(group.clone());
        }
        self.set_folded(folded, window, cx);
    }

    fn set_folded(&self, folded: HashSet<SharedString>, window: &mut Window, cx: &mut App) {
        let mut keys: Vec<SharedString> = folded.iter().cloned().collect();
        keys.sort();
        self.update(cx, |state| state.folded = folded);
        if let Some(fold) = self.table.fold.clone() {
            fold(&keys, window, cx);
        }
    }

    fn set_sort(&self, sort: Option<Sort>, window: &mut Window, cx: &mut App) {
        self.update(cx, |state| {
            state.sort = sort.clone();
            state.stood = 0;
        });
        if let Some(change) = self.table.on_sort.clone() {
            change(&sort, window, cx);
        }
        if let Some(page) = self.page.filter(|page| page.page > 0) {
            self.set_page(TablePage { page: 0, ..page }, window, cx);
        }
    }

    fn set_page(&self, page: TablePage, window: &mut Window, cx: &mut App) {
        self.scroll.set_offset(Default::default());
        self.update(cx, |state| {
            state.page = Some(page);
            state.stood = 0;
        });
        if let Some(turn) = self.table.on_page.clone() {
            turn(&page, window, cx);
        }
    }

    fn set_opened(&self, open: HashSet<SharedString>, window: &mut Window, cx: &mut App) {
        let mut keys: Vec<SharedString> = open.iter().cloned().collect();
        keys.sort();
        self.update(cx, |state| state.open = open);
        if let Some(change) = self.table.on_open_change.clone() {
            change(&keys, window, cx);
        }
    }

    /// The head the keyboard is on: none over cards, which draw none, nor one that sorts no more.
    fn head(&self, cx: &App) -> Option<SharedString> {
        let state = self.state.read(cx);
        let head = state
            .head
            .as_ref()
            .filter(|_| self.table.heads && !state.stacked && !self.is_grid(cx))?;
        let sorts = (0..self.shown.len()).any(|place| {
            let column = self.column(place);
            column.id == *head && column.sort.is_some()
        });
        sorts.then(|| head.clone())
    }

    /// The next of a head's three orders: up, down, as given.
    fn turn_sort(&self, column: &SharedString, window: &mut Window, cx: &mut App) {
        let next = match &self.sort {
            Some(sort) if sort.column == *column && sort.ascending => Some(false),
            Some(sort) if sort.column == *column => None,
            _ => Some(true),
        };
        let sort = next.map(|ascending| Sort {
            column: column.clone(),
            ascending,
        });
        self.set_sort(sort, window, cx);
    }

    fn select(&self, keys: Vec<SharedString>, window: &mut Window, cx: &mut App) {
        if let Some(select) = self.table.select.clone() {
            select(&keys, window, cx);
        }
        self.update(cx, |state| state.selected = keys);
    }

    /// A row and all under it, by key.
    fn with_under(&self, entry: &Entry) -> Vec<SharedString> {
        let under = self.kept.tree.with_under(entry.row);
        under.into_iter().map(|row| self.keys[row].clone()).collect()
    }

    fn toggle(&self, entry: &Entry, range: bool, window: &mut Window, cx: &mut App) {
        let key = &self.keys[entry.row];
        let place = |key: &SharedString| self.flat.iter().position(|each| self.keys[each.row] == *key);
        let anchor = self.state.read(cx).anchor.clone();
        let from = anchor.filter(|_| range).and_then(|anchor| place(&anchor));
        let run = match (from, place(key)) {
            (Some(from), Some(to)) => self.flat[from.min(to)..=from.max(to)].to_vec(),
            _ => vec![*entry],
        };
        let of: Vec<SharedString> = run.iter().flat_map(|entry| self.with_under(entry)).collect();
        let add = from.is_some() || !self.selected.contains(key);
        self.change_selection(of, add, window, cx);
        self.update(cx, |state| state.anchor = Some(key.clone()));
    }

    /// Adds these to the choice or takes them away, the rest kept in their order.
    fn change_selection(&self, of: Vec<SharedString>, add: bool, window: &mut Window, cx: &mut App) {
        let state = self.state.read(cx);
        let mut next = self.table.selected.as_ref().unwrap_or(&state.selected).clone();
        let these: HashSet<&SharedString> = of.iter().collect();
        next.retain(|key| !these.contains(key));
        if add {
            next.extend(of);
        }
        self.select(next, window, cx);
    }

    fn set_open(&self, entry: &Entry, open: bool, window: &mut Window, cx: &mut App) {
        let key = self.keys[entry.row].clone();
        let mut now = self.open.clone();
        if open {
            now.insert(key);
        } else {
            now.remove(&key);
        }
        self.set_opened(now, window, cx);
        let row = self.data(entry);
        let lazy = self.table.lazy.as_ref().is_some_and(|lazy| lazy(row));
        if let Some(expand) = self.table.on_expand.clone().filter(|_| open && lazy) {
            expand(row, window, cx);
        }
    }

    /// Asks again for children that did not come.
    fn ask_again(&self, entry: &Entry, window: &mut Window, cx: &mut App) {
        if let Some(expand) = self.table.on_expand.clone() {
            expand(self.data(entry), window, cx);
        }
    }

    /// A row picked by a press or Enter.
    fn pick(&self, entry: &Entry, window: &mut Window, cx: &mut App) {
        match &self.table.on_open {
            Some(open) => open(self.data(entry), window, cx),
            None if self.table.detail.is_some() && entry.branch => self.set_open(entry, !entry.open, window, cx),
            None => {}
        }
    }

    fn pressable(&self) -> bool {
        self.table.on_open.is_some() || self.table.detail.is_some()
    }

    fn press(&self, entry: &Entry, held: gpui::Modifiers, window: &mut Window, cx: &mut App) {
        let key = self.keys[entry.row].clone();
        self.update(cx, |state| {
            state.head = None;
            state.active = Some(key);
        });
        if self.table.selectable && (held.shift || held.secondary(cx)) {
            self.toggle(entry, held.shift, window, cx);
        } else {
            self.pick(entry, window, cx);
        }
    }

    /// Whether the keyboard is on this row; on none while the pointer carries one.
    fn is_active(&self, entry: &Entry, cx: &App) -> bool {
        self.focused && !cx.has_active_drag() && entry.place == self.active && self.head(cx).is_none()
    }
}

/// The columns by their place in `columns`, in the order a reader gave them; the first stays first.
fn ordered<R>(columns: &[Column<R>], order: &[SharedString]) -> Vec<usize> {
    let mut all: Vec<usize> = (0..columns.len()).collect();
    let place = |at: &usize| order.iter().position(|id| *id == columns[*at].id);
    all.sort_by_key(|at| (*at > 0, place(at).unwrap_or(*at)));
    all
}

impl<R: 'static> RenderOnce for Table<R> {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        keep_focus(self.id.clone(), &own.handle, &own.handle, window, cx);
        let state = window.use_keyed_state((self.id.clone(), "table"), cx, |_, _| TableState::new(&self));
        let search = self.search_by.is_some().then(|| {
            window.use_keyed_state((self.id.clone(), "search"), cx, |window, cx| {
                InputState::new(window, cx)
            })
        });
        let live = window.use_keyed_state((self.id.clone(), "live"), cx, |_, _| Live(Weak::new()));
        let tools = (self.search.take(), self.toolbar.take());
        let narrows = tools.0.is_some() || tools.1.is_some() || self.search_by.is_some();
        // while it is read again the rows on their way take the failure's place
        let failure = self.failure.take().filter(|_| !self.loading);
        let failed = failure.is_some();
        let nothing = self.nothing.take();
        let changed = state.update(cx, |state, _| state.follow_layout(&self));
        if let Some((layout, tell)) = changed.zip(self.layout_change.clone()) {
            window.defer(cx, move |window, cx| tell(&layout, window, cx));
        }
        let table = Rc::new(self);
        let mut view = View::new(table.clone(), state.clone(), search, live.clone(), &own, &t, window, cx);
        if failed {
            view.failed = true;
            view.lines.clear();
            view.flat.clear();
        }
        let view = Rc::new(view);
        live.update(cx, |live, _| live.0 = Rc::downgrade(&view));
        view.follow_reveal(window, cx);
        view.ask_for_more(window, cx);

        let head = table.heads && (!view.empty() || (table.empty.is_none() && nothing.is_none()) || narrows);
        let body = if failed || view.empty() {
            let says = match failure {
                Some(failure) => failure.unframed().into_any_element(),
                None => nothing.unwrap_or_else(|| view.draw_empty(&t, cx)),
            };
            let heads = head.then(|| view.draw_heads_alone());
            col().w_full().min_h_0().children(heads).child(says).into_any_element()
        } else {
            view.draw_body(&t)
        };
        let bar = view.draw_bar(tools, &t, window, cx);
        let pager = view.draw_foot(&t, cx);
        let (said, moves) = (state.read(cx).said.clone(), state.read(cx).moves);
        let keys = view.clone();

        // the bar and the pager are the table's too: two tables in one place share no popup
        col()
            .id((table.id.clone(), "frame"))
            .min_h_0()
            .when(table.fill, |el| el.flex_1())
            .max_h_full()
            .min_w_0()
            .w_full()
            .overflow_hidden()
            .text_role(&t, TextRole::Body)
            .bg(t.color("card"))
            .text_color(t.color("foreground"))
            .when(table.framed, |el| {
                el.border_1()
                    .corner(&t, "surface")
                    .paint(t.paint("table.base.rest.frame"))
            })
            .children(bar)
            .child(
                col()
                    .id(table.id.clone())
                    // only a tree grid says that rows open
                    .role(
                        match table.parent.is_some() || table.detail.is_some() || table.group.is_some() {
                            true => Role::TreeGrid,
                            false => Role::Grid,
                        },
                    )
                    .aria_label(table.label.clone())
                    .aria_row_count(view.flat.len() + 1)
                    .child(spoken("said", said).again(moves))
                    .relative()
                    .min_h_0()
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .on_key_down(move |event, window, cx| keys.key(event, window, cx))
                    .child(body),
            )
            .children(pager)
    }
}

/// How wide an element is on its own.
fn natural_width(mut element: AnyElement, window: &mut Window, cx: &mut App) -> Pixels {
    let room = gpui::size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
    element.layout_as_root(room, window, cx).width
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(layout: TableLayout) -> Table<u8> {
        let columns = ["job", "took"].map(|id| Column::new(id, id, |row: &u8| Cell::text(row.to_string())));
        Table::new("jobs", "Jobs", vec![1], |row: &u8| row.to_string().into(), columns).layout(layout)
    }

    #[test]
    fn a_layout_is_kept_and_what_it_lacks_is_as_it_came() {
        let layout = TableLayout {
            sort: Some(Sort::down("took")),
            ..TableLayout::default()
        };
        let kept = serde_json::to_string(&layout).expect("a layout is written");
        assert_eq!(serde_json::from_str::<TableLayout>(&kept).ok(), Some(layout));
        assert_eq!(serde_json::from_str("{}").ok(), Some(TableLayout::default()));
    }

    #[test]
    fn a_layout_is_taken_once_and_the_readers_is_told() {
        let hidden = |id: &'static str| TableLayout {
            hidden: vec![id.into()],
            ..TableLayout::default()
        };
        let given = table(hidden("took"));
        let mut state = TableState::new(&given);
        assert_eq!(state.follow_layout(&given), None, "the app knows what it gave");
        assert!(state.hidden.contains("took"));

        state.hidden.clear();
        assert_eq!(state.follow_layout(&given), Some(TableLayout::default()));
        assert_eq!(state.follow_layout(&given), None, "told once");

        assert_eq!(state.follow_layout(&table(TableLayout::default())), None);
        assert_eq!(state.follow_layout(&table(hidden("job"))), None);
        assert!(state.hidden.contains("job"));
    }
}
