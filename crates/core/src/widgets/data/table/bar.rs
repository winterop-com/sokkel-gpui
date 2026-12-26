//! The bars of a table. Above the rows are the search, the tools, the number of rows, their sort and their view, and
//! the choice of columns. Below the rows is the pager.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, Role, SharedString, Text, Window, div, prelude::*, px};

use super::{Mode, Sort, TablePage, TableView, View, ordered};
use crate::{
    Align, Button, CheckboxField, ControlSize, IconButton, Menu, MenuItem, PaintExt, Place, Popover, SearchField,
    Segment, Segmented, Select, Side, TextExt, TextRole, Tokens, Weight, icons, phrase, popup_surface, row,
    scroll_area, spoken, word,
};

impl<R: 'static> View<R> {
    fn counted(&self, cx: &App) -> Option<SharedString> {
        let table = &self.table;
        let count = table.total.unwrap_or(self.count);
        (!self.lines.is_empty()).then(|| match &table.row_words {
            Some(words) => words(count),
            None if table.more.is_some() && table.total.is_none() => {
                phrase(cx, "dataTable.loaded", &[("count", count.into())])
            }
            None => phrase(cx, "dataTable.rows", &[("count", count.into())]),
        })
    }

    pub(super) fn draw_bar(
        self: &Rc<Self>,
        (search, tools): (Option<AnyElement>, Option<AnyElement>),
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let table = &self.table;
        let state = self.state.read(cx);
        let (grid, stacked) = (self.is_grid(cx), state.stacked);
        // as tall while rows are chosen as with its search
        let least = if self.search.is_some() || search.is_some() {
            t.target(t.density("control")) + px(17.0)
        } else {
            t.density("panel-head")
        };
        let bar = || {
            row()
                .flex_none()
                .flex_wrap()
                .min_h(least)
                .px(t.density("panel-pad"))
                .py(px(8.0))
                .gap(px(8.0))
                .border_b_1()
                .border_color(t.color("border"))
        };
        if table.selectable && !self.selected.is_empty() {
            let chosen = bar()
                .id("selection")
                .role(Role::Group)
                .aria_label(word(cx, "dataTable.selection"))
                .children(self.draw_selection(window, cx));
            return Some(chosen.into_any_element());
        }
        let own = self.search.as_ref().map(|search| {
            let field = SearchField::new(search);
            match table.search_words.clone() {
                Some(words) => field.placeholder(words),
                None => field,
            }
            .into_any_element()
        });
        // gives way so that the count and the sort stay beside it
        let search = own
            .or(search)
            .map(|field| div().flex_grow(1.0).flex_basis(px(160.0)).max_w(px(256.0)).child(field));
        let cards = grid || stacked;
        let sorts = table.columns.iter().any(|column| column.sort.is_some()) && (cards || !table.heads);
        let hides = !cards && !table.list && table.columns.iter().skip(1).any(|column| column.hideable);
        let switch = table.card.is_some() && !stacked;
        let holds = search.is_some() || tools.is_some();
        let wanted = match table.bar {
            Some(bar) => bar,
            None if table.list => holds,
            None => holds || !self.empty(),
        };
        if !wanted {
            return None;
        }
        // with a search, the tools take the line under it
        let (beside, under) = if search.is_some() { (None, tools) } else { (tools, None) };
        let count = self.counted(cx).filter(|_| !self.failed);
        Some(
            bar()
                .children(search)
                .children(beside)
                .child(div().flex_1())
                .children(count.map(|count| {
                    div()
                        .code_role(t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .child(Text::new("count".into(), count))
                }))
                .when(sorts, |el| el.child(self.draw_sort(cx)))
                .when(switch, |el| el.child(self.draw_switch(grid, cx)))
                .when(hides, |el| el.child(self.draw_columns(cx)))
                .children(under.map(|tools| row().w_full().child(tools)))
                .into_any_element(),
        )
    }

    fn draw_selection(self: &Rc<Self>, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let table = &self.table;
        let state = self.state.read(cx);
        let chosen = table.selected.as_ref().unwrap_or(&state.selected).clone();
        // with pages of the app's own, only it can select the rows that are not here
        let ours = table.paged_of.is_none();
        let every = table.paged_of.unwrap_or(self.top.len());
        let all = self
            .flat
            .iter()
            .all(|entry| self.selected.contains(&self.keys[entry.row]));
        let whole_choice = self.page.is_some()
            && if ours {
                chosen.len() >= every && all
            } else {
                table.pages_selected
            };
        let offers = self.page.is_some() && all && !whole_choice && chosen.len() < every;
        let (view, whole) = (self.clone(), self.clone());
        let said = if whole_choice {
            phrase(cx, "dataTable.allSelected", &[("count", every.into())])
        } else {
            phrase(cx, "dataTable.selected", &[("count", chosen.len().into())])
        };
        let t = crate::tokens(window, cx);
        let count = spoken("chosen", said.clone()).around(said);
        let mut inside = vec![div().weight(&t, Weight::Medium).child(count).into_any_element()];
        if offers && (ours || table.select_pages.is_some()) {
            inside.push(
                Button::new("every", phrase(cx, "dataTable.selectEvery", &[("count", every.into())]))
                    .link()
                    .size(ControlSize::Sm)
                    .on_click(move |_, window, cx| match &whole.table.select_pages {
                        Some(select) if !ours => select(window, cx),
                        _ => {
                            let keys = whole.top.iter().map(|row| whole.keys[*row].clone()).collect();
                            whole.select(keys, window, cx);
                        }
                    })
                    .into_any_element(),
            );
        }
        inside.push(
            Button::new("clear", word(cx, "dataTable.clear"))
                .ghost()
                .size(ControlSize::Sm)
                .on_click(move |_, window, cx| view.select(Vec::new(), window, cx))
                .into_any_element(),
        );
        inside.push(div().flex_1().into_any_element());
        inside.extend(table.bulk.clone().map(|bulk| bulk(&chosen, window, cx)));
        inside
    }

    fn draw_sort(self: &Rc<Self>, cx: &App) -> impl IntoElement + use<R> {
        let sort = self.sort.clone();
        let named = |id: &SharedString| self.table.columns.iter().find(|column| column.id == *id);
        let (icon, name) = match &sort {
            Some(sort) => (
                if sort.ascending {
                    icons::ARROW_UP
                } else {
                    icons::ARROW_DOWN
                },
                named(&sort.column).map_or(sort.column.clone(), |column| column.header.clone()),
            ),
            None => (icons::ARROW_UP_DOWN, word(cx, "dataTable.sort")),
        };
        let radio = |label: SharedString, chosen: bool, next: Option<Sort>| {
            let view = self.clone();
            MenuItem::radio(label, chosen, move |_, window, cx| {
                view.set_sort(next.clone(), window, cx)
            })
        };
        let up = sort.as_ref().is_none_or(|sort| sort.ascending);
        let mut items = vec![
            MenuItem::label(word(cx, "dataTable.sort")),
            radio(word(cx, "dataTable.unsorted"), sort.is_none(), None),
        ];
        for column in self.table.columns.iter().filter(|column| column.sort.is_some()) {
            let next = Sort {
                column: column.id.clone(),
                ascending: up,
            };
            let chosen = sort.as_ref().is_some_and(|sort| sort.column == column.id);
            items.push(radio(column.name(), chosen, Some(next)));
        }
        if let Some(sort) = &sort {
            items.push(MenuItem::Separator);
            for (words, ascending) in [("dataTable.ascending", true), ("dataTable.descending", false)] {
                let next = Sort {
                    column: sort.column.clone(),
                    ascending,
                };
                items.push(radio(word(cx, words), sort.ascending == ascending, Some(next)));
            }
        }
        Menu::new("sort", items).align(Align::End).trigger(move |menu, _, cx| {
            Button::new("sort-by", name)
                .ghost()
                .size(ControlSize::Sm)
                .icon(icon)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
    }

    fn draw_switch(self: &Rc<Self>, grid: bool, cx: &App) -> Segmented {
        let view = self.clone();
        let (table, cards) = (word(cx, "dataTable.tableView"), word(cx, "dataTable.gridView"));
        let ways = [
            Segment::icon_alone("table", icons::TABLE, table.clone()),
            Segment::icon_alone("grid", icons::LAYOUT_GRID, cards.clone()),
        ];
        Segmented::new("view", format!("{table}, {cards}"), ways)
            .value(SharedString::from(if grid { "grid" } else { "table" }))
            .on_change(move |way, window, cx| {
                let way = if way.as_ref() == "grid" {
                    TableView::Grid
                } else {
                    TableView::Table
                };
                view.set_view(way, window, cx);
            })
    }

    fn draw_columns(self: &Rc<Self>, cx: &App) -> impl IntoElement + use<R> {
        let words = word(cx, "dataTable.columns");
        let (view, heading) = (self.clone(), words.clone());
        Popover::new("columns")
            .place(Place::new(Side::Bottom, Align::End))
            .trigger(move |list, _, cx| {
                IconButton::new("columns-button", icons::COLUMNS_3, words)
                    .size(ControlSize::Sm)
                    .menu(list.is_open(cx))
                    .on_click(list.toggles())
            })
            .content(move |_, room, window, cx| {
                let t = crate::tokens(window, cx);
                // the first column stays first, and shown
                let order = ordered(&view.table.columns, &view.state.read(cx).order);
                let rest = order.get(1..).unwrap_or_default();
                let rows: Vec<Div> = (0..rest.len()).map(|nth| view.draw_column_row(nth, rest, cx)).collect();
                popup_surface(&t)
                    .w(px(256.0))
                    .max_h(room.height(&Place::new(Side::Bottom, Align::End)))
                    .child(
                        div()
                            .px(px(12.0))
                            .pt(px(8.0))
                            .pb(px(4.0))
                            .text_role(&t, TextRole::Badge)
                            .text_color(t.color("muted-foreground"))
                            .child(heading),
                    )
                    .child(
                        scroll_area("list", window, cx, |area| area.px(px(8.0)).pb(px(8.0)).children(rows)).min_h_0(),
                    )
            })
    }

    fn draw_column_row(self: &Rc<Self>, nth: usize, rest: &[usize], cx: &App) -> Div {
        let at = rest[nth];
        let column = &self.table.columns[at];
        let (id, name) = (column.id.clone(), column.name());
        let shown = self.shown.contains(&at);
        let ids: Vec<SharedString> = rest.iter().map(|at| self.table.columns[*at].id.clone()).collect();
        let view = self.clone();
        let change = id.clone();
        let step = |id: &'static str, icon, words, to: Option<usize>| {
            let (view, mut order) = (self.clone(), ids.clone());
            order.swap(nth, to.unwrap_or(nth));
            let label = phrase(cx, words, &[("column", name.clone().into())]);
            IconButton::new((id, nth), icon, label)
                .size(ControlSize::Xs)
                .disabled(to.is_none())
                .on_click(move |_, _, cx| view.update(cx, |state| state.order = order.clone()))
        };
        row()
            .gap(px(2.0))
            .child(
                div().flex_1().min_w_0().child(
                    CheckboxField::new(id, name.clone())
                        .checked(shown)
                        .disabled(!column.hideable)
                        .on_change(move |on, _, cx| {
                            view.update(cx, |state| {
                                if *on {
                                    state.hidden.remove(&change);
                                } else {
                                    state.hidden.insert(change.clone());
                                }
                            });
                        }),
                ),
            )
            .when(self.table.reorderable, |el| {
                let up = nth.checked_sub(1);
                let down = Some(nth + 1).filter(|to| *to < rest.len());
                el.child(step("up", icons::CHEVRON_UP, "dataTable.moveUp", up))
                    .child(step("down", icons::CHEVRON_DOWN, "dataTable.moveDown", down))
            })
    }

    /// The pager, and the line an app writes under the rows.
    pub(super) fn draw_foot(self: &Rc<Self>, t: &Tokens, cx: &mut App) -> Option<Div> {
        let table = &self.table;
        if self.page.is_none() && table.foot.is_none() {
            return None;
        }
        let foot = row()
            .flex_none()
            .flex_wrap()
            .min_h(t.density("panel-head"))
            .px(t.density("panel-pad"))
            .py(px(6.0))
            .gap(px(8.0))
            .border_t_1()
            .border_color(t.color(if self.page.is_none() { "border-strong" } else { "border" }))
            .text_role(t, TextRole::Help)
            .text_color(t.color("muted-foreground"))
            .children(
                table
                    .foot
                    .clone()
                    .map(|foot| div().code_role(t, TextRole::Help).child(foot)),
            );
        let Some(TablePage { page, size }) = self.page else {
            return Some(foot);
        };
        let total = self.count;
        let pages = total.div_ceil(size).max(1);
        let from = if total == 0 { 0 } else { page * size + 1 };
        let range = [
            ("from", from.into()),
            ("to", total.min((page + 1) * size).into()),
            ("total", total.into()),
        ];
        let step = |id: &'static str, icon, words, to: usize| {
            let view = self.clone();
            IconButton::new(id, icon, word(cx, words))
                .size(ControlSize::Sm)
                .disabled(to == page)
                .on_click(move |_, window, cx| view.set_page(TablePage::new(to, size), window, cx))
        };
        let per_page = word(cx, "dataTable.perPage");
        let chosen = SharedString::from(size.to_string());
        let options: Vec<SharedString> = table
            .paging
            .iter()
            .flatten()
            .map(|size| size.to_string().into())
            .collect();
        let resize = self.clone();
        Some(
            foot.child(div().tabular().child(phrase(cx, "dataTable.range", &range)))
                .child(div().flex_1())
                .when(options.len() > 1, |el| {
                    el.child(div().child(per_page.clone())).child(
                        Select::new("per-page", per_page, options)
                            .size(ControlSize::Sm)
                            .width(px(72.0))
                            .value(chosen)
                            .on_change(move |size, window, cx| {
                                if let Ok(size) = size.parse() {
                                    resize.set_page(TablePage::new(0, size), window, cx);
                                }
                            }),
                    )
                })
                .child(div().tabular().child(phrase(
                    cx,
                    "dataTable.page",
                    &[("page", (page + 1).into()), ("pages", pages.into())],
                )))
                .child(
                    row()
                        .gap(px(2.0))
                        .child(step("first", icons::CHEVRONS_LEFT, "dataTable.firstPage", 0))
                        .child(step(
                            "previous",
                            icons::CHEVRON_LEFT,
                            "dataTable.previousPage",
                            page.saturating_sub(1),
                        ))
                        .child(step(
                            "next",
                            icons::CHEVRON_RIGHT,
                            "dataTable.nextPage",
                            (page + 1).min(pages - 1),
                        ))
                        .child(step("last", icons::CHEVRONS_RIGHT, "dataTable.lastPage", pages - 1)),
                ),
        )
    }

    /// What the table says without rows.
    pub(super) fn draw_empty(&self, t: &Tokens, cx: &App) -> AnyElement {
        let words = self.table.empty.clone().unwrap_or_else(|| word(cx, "dataTable.empty"));
        div()
            .px(t.density("panel-pad"))
            .py(px(12.0))
            .text_center()
            .paint(t.paint("table.base.rest.empty"))
            .child(words)
            .into_any_element()
    }

    /// Remembers for the bar whether the rows are stacked.
    pub(super) fn tell_mode(&self, mode: Mode, window: &mut Window, cx: &mut App) {
        let stacked = matches!(mode, Mode::Cards | Mode::Listed);
        if self.state.read(cx).stacked != stacked {
            let state = self.state.clone();
            window.defer(cx, move |_, cx| {
                state.update(cx, |state, cx| {
                    state.stacked = stacked;
                    cx.notify();
                });
            });
        }
    }
}

/// A group's or a card's quiet words.
pub(super) fn quiet(words: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_role(t, TextRole::Help)
        .text_color(t.color("muted-foreground"))
        .child(words.into())
}
