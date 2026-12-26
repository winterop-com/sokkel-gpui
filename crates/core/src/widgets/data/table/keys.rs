//! The keyboard in a table. The table is one stop for Tab, and has the active row and the head row above it.

use std::rc::Rc;

use gpui::{App, KeyDownEvent, Pixels, Window, px};

use super::order::Line;
use super::{Layout, Mode, TablePage, View};

impl<R: 'static> View<R> {
    /// Makes the row at `at` active, or the nearest there is, and scrolls to it.
    pub(super) fn go(&self, at: usize, cx: &mut App) {
        let Some(entry) = self.flat.get(at.min(self.flat.len().saturating_sub(1))) else {
            return;
        };
        let key = self.keys[entry.row].clone();
        self.update(cx, |state| {
            state.head = None;
            state.active = Some(key.clone());
            state.reveal = Some(key);
        });
    }

    /// The shown columns that sort, by place.
    fn heads_that_sort(&self) -> Vec<usize> {
        (0..self.shown.len())
            .filter(|place| self.column(*place).sort.is_some())
            .collect()
    }

    fn enter_heads(&self, cx: &mut App) {
        let heads = self.heads_that_sort();
        let sorted = |place: &&usize| {
            self.sort
                .as_ref()
                .is_some_and(|sort| sort.column == self.column(**place).id)
        };
        if let Some(place) = heads.iter().find(sorted).or(heads.first()) {
            let id = self.column(*place).id.clone();
            self.update(cx, |state| state.head = Some(id));
        }
    }

    fn head_key(&self, key: &str, window: &mut Window, cx: &mut App) -> bool {
        let Some(head) = self.head(cx) else {
            return false;
        };
        let heads = self.heads_that_sort();
        let at = heads.iter().position(|place| self.column(*place).id == head);
        let at = at.unwrap_or(0);
        let to = match key {
            "left" => at.saturating_sub(1),
            "right" => (at + 1).min(heads.len() - 1),
            "enter" | "space" => {
                self.turn_sort(&head, window, cx);
                return true;
            }
            "down" => {
                self.go(0, cx);
                return true;
            }
            "up" => return true,
            _ => return false,
        };
        let id = self.column(heads[to]).id.clone();
        self.update(cx, |state| state.head = Some(id));
        true
    }

    /// The row a view's height on from the active one, or back.
    fn a_page_on(&self, layout: &Layout, back: bool, cx: &App) -> usize {
        let view = self.scroll.bounds().size.height;
        let (heights, _) = self.heights(layout, cx);
        if let Mode::Grid(per) = layout.mode {
            let lines = (view / heights.height(0)).floor().max(1.0) as usize * per;
            return if back {
                self.active.saturating_sub(lines)
            } else {
                self.active + lines
            };
        }
        // each row with where it starts and ends
        let rows: Vec<(Pixels, Pixels)> = self
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| matches!(line, Line::Row(_)))
            .map(|(nth, _)| (heights.start(nth), heights.start(nth + 1)))
            .collect();
        let (top, bottom) = rows[self.active];
        if back {
            let to = rows.partition_point(|(start, _)| *start < bottom - view);
            to.min(self.active.saturating_sub(1))
        } else {
            let to = rows.partition_point(|(_, end)| *end <= top + view);
            to.saturating_sub(1).max(self.active + 1)
        }
    }

    pub(super) fn key(self: &Rc<Self>, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        if !self.focus.is_focused(window) || self.flat.is_empty() {
            return;
        }
        let held = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if held.platform || held.control {
            return;
        }
        if self.head_key(key, window, cx) || (self.edits && self.edit_key(event, window, cx)) {
            return cx.stop_propagation();
        }
        let here = self.active;
        if held.alt {
            match key {
                "up" if here > 0 => self.move_row(here, here - 1, window, cx),
                "down" if here + 1 < self.flat.len() => self.move_row(here, here + 1, window, cx),
                _ => return,
            }
            return cx.stop_propagation();
        }
        let layout = self.layout(self.scroll.bounds().size.width, cx);
        let per = match layout.mode {
            Mode::Grid(per) => per,
            _ => 1,
        };
        let entry = self.flat[here];
        match key {
            "up" if here < per => {
                if layout.mode == Mode::Columns && layout.head > px(0.0) {
                    self.enter_heads(cx);
                }
            }
            "up" => self.go(here - per, cx),
            "down" if here + per < self.flat.len() => self.go(here + per, cx),
            "down" => {}
            "pageup" | "pagedown" => self.go(self.a_page_on(&layout, key == "pageup", cx), cx),
            "home" => self.go(0, cx),
            "end" => self.go(self.flat.len() - 1, cx),
            "left" if per > 1 => self.go(here.saturating_sub(1), cx),
            "right" if per > 1 => self.go(here + 1, cx),
            "right" if entry.branch && !entry.open => self.set_open(&entry, true, window, cx),
            "right" => {
                if self
                    .flat
                    .get(here + 1)
                    .is_some_and(|next| next.parent == Some(entry.row))
                {
                    self.go(here + 1, cx);
                }
            }
            "left" if entry.branch && entry.open => self.set_open(&entry, false, window, cx),
            "left" => {
                let over = entry
                    .parent
                    .and_then(|row| self.flat.iter().position(|each| each.row == row));
                if let Some(over) = over {
                    self.go(over, cx);
                }
            }
            // Shift+F10, or the menu key, which gpui names on Windows and on Linux
            "menu" | "f10" if key == "menu" || held.shift => {
                let actions = self.table.actions.as_ref().map(|actions| actions(self.data(&entry)));
                if actions.is_none_or(|actions| actions.is_empty()) {
                    return;
                }
                self.go(here, cx);
                let key = self.keys[entry.row].clone();
                self.update(cx, |state| state.menu = Some(key));
            }
            "space" if self.table.selectable => self.toggle(&entry, held.shift, window, cx),
            "space" | "enter" => self.pick(&entry, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Scrolls to the row the app asked for, opening what is over it and turning to its page, once
    /// each time it is another. One that is not here yet is waited for.
    pub(super) fn follow_reveal(self: &Rc<Self>, window: &mut Window, cx: &mut App) {
        let wanted = self.table.reveal.clone();
        if self.state.read(cx).revealed == wanted {
            return;
        }
        let Some(key) = wanted else {
            return self.state.update(cx, |state, _| state.revealed = None);
        };
        let Some(row) = self.keys.iter().position(|each| *each == key) else {
            return;
        };
        let mut above = vec![row];
        let over = |row: usize| self.kept.parents.as_ref().and_then(|parents| parents[row]);
        while let Some(next) = over(above[above.len() - 1]).filter(|next| !above.contains(next)) {
            above.push(next);
        }
        let place = self.top.iter().position(|each| *each == above[above.len() - 1]);
        let page = self.page.filter(|_| self.table.paged_of.is_none()).zip(place);
        let page = page.map(|(page, place)| TablePage {
            page: place / page.size,
            ..page
        });
        let group = self.table.group.as_ref().map(|group| group(&self.table.rows[row]));
        self.update(cx, |state| {
            state.reveal = Some(key.clone());
            state.active = Some(key.clone());
            state.revealed = Some(key);
        });
        let mut open = self.open.clone();
        // the row itself is the first of them
        let from = usize::from(!self.table.reveal_opens);
        open.extend(above[from..].iter().map(|row| self.keys[*row].clone()));
        let view = self.clone();
        // an app hears of it once this frame is drawn
        window.defer(cx, move |window, cx| {
            if view.table.reveal_focuses {
                window.focus(&view.focus, cx);
            }
            if open != view.open {
                view.set_opened(open, window, cx);
            }
            if let Some(page) = page.filter(|page| Some(*page) != view.page) {
                view.set_page(page, window, cx);
            }
            if let Some(group) = group.filter(|group| view.is_folded(group, cx)) {
                view.turn_fold(&group, window, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{
        Bounds, Context, Modifiers, Pixels, Render, SharedString, TestAppContext, VisualTestContext, Window,
        WindowOptions, div, prelude::*, px, size,
    };
    use serde_json::Value;

    use crate::{Column, Probe, RowAction, Table};

    struct Page(Rc<Vec<&'static str>>);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let name = Column::new("name", "Name", |run: &&'static str| *run);
            let table = Table::new("runs", "Runs", self.0.clone(), |run| (*run).into(), [name])
                .actions(|_| vec![RowAction::new("Retry the run", |_, _| {})]);
            div().size_full().child(table)
        }
    }

    /// The name of the part that a screen reader has the focus on: of the row that the grid names,
    /// or else of the part with the keys.
    fn in_focus(cx: &mut VisualTestContext) -> String {
        cx.run_until_parked();
        let tree = cx.update(|window, _| window.debug_a11y_tree_json());
        let tree: Value = serde_json::from_str(&tree.expect("the window has a tree")).expect("the tree is JSON");
        let named = tree["active_descendant_focus"].as_str();
        let id = named.or(tree["gpui_focus"].as_str()).unwrap_or_default();
        tree["nodes"][id]["aria"]["label"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    /// The parts that the window draws now, by their names.
    fn parts(cx: &mut VisualTestContext) -> Vec<(SharedString, Bounds<Pixels>)> {
        cx.run_until_parked();
        cx.update(|window, cx| {
            cx.set_global(Probe::default());
            window.draw(cx).clear(cx);
            cx.global::<Probe>().0.clone()
        })
    }

    /// A table of three runs with the keys on its first row, in a window that a screen `reader`
    /// reads or not.
    fn table(cx: &mut TestAppContext, reader: bool) -> VisualTestContext {
        cx.update(|cx| {
            if !cx.has_global::<crate::Theme>() {
                crate::init(cx);
            }
        });
        let opening = cx.update(|cx| {
            let runs = Rc::new(vec!["nightly-export", "weekly-report", "hourly-sync"]);
            cx.open_window(WindowOptions::default(), |window, cx| {
                let page = cx.new(|_| Page(runs));
                crate::root(page, window, cx)
            })
        });
        cx.run_until_parked();
        let window = gpui::block_on(opening).expect("a window opens");
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        if reader {
            cx.simulate_accessibility_activation();
        }
        cx.simulate_resize(size(px(800.0), px(600.0)));
        let rows = parts(&mut cx);
        let row = rows.iter().find(|(name, _)| name.contains("weekly-report"));
        // a press on a row gives the keys to the table
        cx.simulate_click(row.expect("the table draws its rows").1.center(), Modifiers::none());
        cx.simulate_keystrokes("home");
        cx
    }

    #[gpui::test]
    fn a_screen_reader_reads_the_active_row_each_time_that_it_moves(cx: &mut TestAppContext) {
        let mut cx = table(cx, true);
        assert_eq!(in_focus(&mut cx), "nightly-export");
        cx.simulate_keystrokes("down");
        assert_eq!(in_focus(&mut cx), "weekly-report");
        cx.simulate_keystrokes("end");
        assert_eq!(in_focus(&mut cx), "hourly-sync");
    }

    #[gpui::test]
    fn the_menu_key_opens_the_menu_of_the_active_row(cx: &mut TestAppContext) {
        let mut cx = table(cx, false);
        let open = |cx: &mut VisualTestContext| parts(cx).iter().any(|(name, _)| name == "Retry the run");
        assert!(!open(&mut cx));
        cx.simulate_keystrokes("shift-f10");
        assert!(open(&mut cx), "Shift+F10");
        cx.simulate_keystrokes("escape");
        assert!(!open(&mut cx));
        cx.simulate_keystrokes("menu");
        assert!(open(&mut cx), "the menu key");
    }
}
