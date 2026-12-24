//! Which lines a table draws and in which order: sorted, searched, grouped, as a tree, a page at a
//! time.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::SharedString;

use super::{Sort, SortValue, Table};

/// One line under the heads.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Line {
    Group {
        name: SharedString,
        rows: Vec<usize>,
        folded: bool,
    },
    Row(Entry),
    /// The detail of the row over it.
    Detail(usize),
    /// Under a row whose children did not come.
    Refused(Entry),
}

/// A row as it stands among the lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Entry {
    pub row: usize,
    /// Its place among the rows drawn.
    pub place: usize,
    pub depth: usize,
    pub parent: Option<usize>,
    /// Opens to children or a detail.
    pub branch: bool,
    pub open: bool,
    /// Open, its children not here yet.
    pub waiting: bool,
}

/// The rows in their order: those at the top, and those under each.
#[derive(Debug, Default)]
pub(super) struct Tree {
    pub top: Vec<usize>,
    pub under: HashMap<usize, Vec<usize>>,
}

impl Tree {
    /// `count` rows in the order of their `values`, or as given, under their `parents`.
    fn new(count: usize, values: Option<(&[SortValue], bool)>, parents: Option<&[Option<usize>]>) -> Self {
        let mut top: Vec<usize> = (0..count).collect();
        if let Some((values, ascending)) = values {
            top.sort_by(|a, b| values[*a].order(&values[*b], ascending));
        }
        let mut under: HashMap<usize, Vec<usize>> = HashMap::new();
        if let Some(parents) = parents {
            for row in std::mem::take(&mut top) {
                match parents[row] {
                    Some(over) => under.entry(over).or_default().push(row),
                    None => top.push(row),
                }
            }
        }
        Self { top, under }
    }

    /// A row and all under it.
    pub fn with_under(&self, row: usize) -> Vec<usize> {
        let mut all = vec![row];
        let mut at = 0;
        while at < all.len() {
            all.extend(self.under.get(&all[at]).into_iter().flatten());
            at += 1;
        }
        all
    }
}

/// Which rows a search keeps: those that hold it, and what is over them.
fn with_over(mut kept: Vec<bool>, parents: Option<&[Option<usize>]>) -> Vec<bool> {
    let Some(parents) = parents else { return kept };
    for row in 0..kept.len() {
        let mut over = parents[row].filter(|_| kept[row]);
        while let Some(at) = over.filter(|at| !kept[*at]) {
            kept[at] = true;
            over = parents[at];
        }
    }
    kept
}

/// What is worked out of all the rows, kept until they, the sort or the search are others: a frame
/// of the same rows asks nothing of each of them.
pub(super) struct Kept {
    rows: Rc<dyn Any>,
    sort: Option<Sort>,
    pub query: Option<String>,
    values: Option<Rc<[SortValue]>>,
    pub keys: Rc<[SharedString]>,
    pub parents: Option<Rc<[Option<usize>]>>,
    pub tree: Rc<Tree>,
    pub found: Option<Rc<[bool]>>,
}

impl Kept {
    /// What `table`'s rows come to, taken from what was kept as far as it still holds.
    pub fn renewed<R: 'static>(
        was: Option<&Rc<Self>>,
        table: &Table<R>,
        sort: Option<&Sort>,
        query: Option<String>,
    ) -> Rc<Self> {
        let value = sort.filter(|_| !table.sorted_by_app).and_then(|sort| {
            let column = table.columns.iter().find(|column| column.id == sort.column)?;
            column.sort.as_ref()
        });
        // the very same list, read in the same way
        let same = was.filter(|was| {
            std::ptr::addr_eq(Rc::as_ptr(&was.rows), Rc::as_ptr(&table.rows))
                && was.parents.is_some() == table.parent.is_some()
        });
        let sorted = same.filter(|was| was.sort.as_ref() == sort && was.values.is_some() == value.is_some());
        let searched = same.filter(|was| was.query == query);
        if let (Some(was), Some(_)) = (sorted, searched) {
            return was.clone();
        }

        let keys: Rc<[SharedString]> = match same {
            Some(was) => was.keys.clone(),
            None => {
                let keys: Vec<SharedString> = table.rows.iter().map(|row| (table.key)(row)).collect();
                match was.filter(|was| *was.keys == *keys) {
                    Some(was) => was.keys.clone(),
                    None => keys.into(),
                }
            }
        };
        let parents = match same {
            Some(was) => was.parents.clone(),
            None => table.parent.as_ref().map(|parent| {
                let at: HashMap<&SharedString, usize> = keys.iter().enumerate().map(|(at, key)| (key, at)).collect();
                let over = |row| parent(row).and_then(|key| at.get(&key).copied());
                table.rows.iter().map(over).collect()
            }),
        };
        let values: Option<Rc<[SortValue]>> = match sorted {
            Some(was) => was.values.clone(),
            None => value.map(|value| table.rows.iter().map(|row| value(row).lower()).collect()),
        };
        let ascending = sort.is_none_or(|sort| sort.ascending);
        // a new list of rows that sort as the old ones did keeps their order
        let ordered = was.filter(|was| {
            was.keys.len() == keys.len()
                && was.values == values
                && was.parents == parents
                && was.sort.as_ref().is_none_or(|sort| sort.ascending) == ascending
        });
        let tree = match ordered {
            Some(was) => was.tree.clone(),
            None => {
                let values = values.as_deref().map(|values| (values, ascending));
                Rc::new(Tree::new(keys.len(), values, parents.as_deref()))
            }
        };
        let found = match searched {
            Some(was) => was.found.clone(),
            None => table.search_by.as_ref().zip(query.as_ref()).map(|(text, query)| {
                let words: Vec<&str> = query.split_whitespace().collect();
                let holds = |row| {
                    let text = text(row).to_lowercase();
                    words.iter().all(|word| text.contains(word))
                };
                with_over(table.rows.iter().map(holds).collect(), parents.as_deref()).into()
            }),
        };
        Rc::new(Self {
            rows: table.rows.clone(),
            sort: sort.cloned(),
            query,
            values,
            keys,
            parents,
            tree,
            found,
        })
    }
}

pub(super) struct Rows<'a> {
    pub keys: &'a [SharedString],
    pub tree: &'a Tree,
    pub groups: Option<&'a [SharedString]>,
    /// The groups that come first, in this order.
    pub order: &'a [SharedString],
    /// The rows a search keeps.
    pub found: Option<&'a [bool]>,
    /// Whether a row has children that are not here.
    pub lazy: &'a dyn Fn(usize) -> bool,
    /// Whether they were asked for and did not come.
    pub refused: &'a dyn Fn(usize) -> bool,
    pub detailed: &'a dyn Fn(usize) -> bool,
    pub open: &'a HashSet<SharedString>,
    pub folded: &'a HashSet<SharedString>,
}

impl Rows<'_> {
    /// Those of `rows` a search keeps.
    fn found(&self, rows: &[usize]) -> Vec<usize> {
        match self.found {
            None => rows.to_vec(),
            Some(found) => rows.iter().copied().filter(|row| found[*row]).collect(),
        }
    }

    /// The top rows a search keeps, whatever the page.
    pub fn top(&self) -> Vec<usize> {
        self.found(&self.tree.top)
    }

    /// The lines of these top rows.
    pub fn lines(&self, top: &[usize]) -> Vec<Line> {
        let mut lines = Vec::with_capacity(top.len());
        let mut place = 0;
        match self.groups {
            None => self.walk(top, 0, None, &mut place, &mut lines),
            Some(groups) => {
                // in the order given, then as the groups first come
                let mut names: Vec<&SharedString> = Vec::new();
                let mut held: HashMap<&SharedString, Vec<usize>> = HashMap::new();
                for row in top {
                    let name = &groups[*row];
                    let rows = held.entry(name).or_insert_with(|| {
                        names.push(name);
                        Vec::new()
                    });
                    rows.push(*row);
                }
                names.sort_by_key(|name| self.order.iter().position(|each| each == *name).unwrap_or(usize::MAX));
                for name in names {
                    let rows = held.remove(name).unwrap_or_default();
                    let folded = self.folded.contains(name);
                    lines.push(Line::Group {
                        name: name.clone(),
                        rows: rows.clone(),
                        folded,
                    });
                    if !folded {
                        self.walk(&rows, 0, None, &mut place, &mut lines);
                    }
                }
            }
        }
        lines
    }

    fn walk(&self, rows: &[usize], depth: usize, parent: Option<usize>, place: &mut usize, lines: &mut Vec<Line>) {
        for row in rows.iter().copied() {
            let under = self.tree.under.get(&row);
            let lazy = under.is_none() && (self.lazy)(row);
            let detailed = (self.detailed)(row);
            let branch = under.is_some() || lazy || detailed;
            let searched = self.found.is_some() && under.is_some();
            let open = branch && (searched || self.open.contains(&self.keys[row]));
            let refused = open && lazy && (self.refused)(row);
            let entry = Entry {
                row,
                place: *place,
                depth,
                parent,
                branch,
                open,
                waiting: open && lazy && !refused,
            };
            lines.push(Line::Row(entry));
            *place += 1;
            if refused {
                lines.push(Line::Refused(entry));
            }
            if open && detailed {
                lines.push(Line::Detail(row));
            }
            if let Some(under) = under.filter(|_| open) {
                self.walk(&self.found(under), depth + 1, Some(row), place, lines);
            }
        }
    }
}

/// Runs of neighbors under one band head: where each starts, and how many columns it spans.
pub(super) fn bands(columns: &[Option<SharedString>]) -> Vec<(Option<SharedString>, usize, usize)> {
    let mut runs: Vec<(Option<SharedString>, usize, usize)> = Vec::new();
    for (at, band) in columns.iter().enumerate() {
        match runs.last_mut() {
            Some((last, _, span)) if last.is_some() && last == band => *span += 1,
            _ => runs.push((band.clone(), at, 1)),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::super::Column;
    use super::*;

    type Keys = HashSet<SharedString>;

    fn four() -> Vec<SharedString> {
        ["a", "b", "c", "d"].map(Into::into).to_vec()
    }

    fn rows<'a>(keys: &'a [SharedString], tree: &'a Tree, open: &'a Keys, folded: &'a Keys) -> Rows<'a> {
        Rows {
            keys,
            tree,
            groups: None,
            order: &[],
            found: None,
            lazy: &|_| false,
            refused: &|_| false,
            detailed: &|_| false,
            open,
            folded,
        }
    }

    fn said(rows: &Rows) -> Vec<String> {
        let said = |line: Line| match line {
            Line::Group { name, rows, folded } => {
                format!("{name}:{}{}", rows.len(), if folded { " folded" } else { "" })
            }
            Line::Row(entry) => format!("{}{}", "-".repeat(entry.depth), rows.keys[entry.row]),
            Line::Detail(row) => format!("{} detail", rows.keys[row]),
            Line::Refused(entry) => format!("{} refused", rows.keys[entry.row]),
        };
        rows.lines(&rows.top()).into_iter().map(said).collect()
    }

    #[test]
    fn a_refused_branch_says_so_while_it_is_open() {
        let (keys, tree, open) = (four(), Tree::new(4, None, None), Keys::from(["b".into()]));
        let (closed, folded) = (Keys::new(), Keys::new());
        let refused = |open| Rows {
            lazy: &|_| true,
            refused: &|_| true,
            ..rows(&keys, &tree, open, &folded)
        };
        assert_eq!(said(&refused(&open)), ["a", "b", "b refused", "c", "d"]);
        assert_eq!(said(&refused(&closed)), ["a", "b", "c", "d"]);
    }

    #[test]
    fn rows_sort_both_ways() {
        let values: Vec<SortValue> = [3.0, 1.0, 2.0, 4.0].map(Into::into).to_vec();
        assert_eq!(Tree::new(4, Some((&values, true)), None).top, [1, 2, 0, 3]);
        assert_eq!(Tree::new(4, Some((&values, false)), None).top, [3, 0, 2, 1]);
    }

    #[test]
    fn a_tree_opens_its_branches_and_a_search_keeps_what_is_over_a_match() {
        let (keys, none, open) = (four(), Keys::new(), Keys::from(["b".into()]));
        let parents = [None, None, Some(1), Some(1)];
        let tree = Tree::new(4, None, Some(&parents));
        let found = with_over(vec![false, false, false, true], Some(&parents));
        let mut rows = rows(&keys, &tree, &open, &none);
        assert_eq!(said(&rows), ["a", "b", "-c", "-d"]);
        rows.found = Some(&found);
        assert_eq!(said(&rows), ["b", "-d"]);
        assert_eq!(tree.with_under(1), [1, 2, 3]);
    }

    #[test]
    fn rows_that_stand_over_each_other_are_left_out() {
        let parents = [None, Some(2), Some(1), Some(3)];
        let tree = Tree::new(4, None, Some(&parents));
        assert_eq!(tree.top, [0]);
        assert_eq!(
            with_over(vec![false, true, false, true], Some(&parents)),
            [false, true, true, true]
        );
    }

    #[test]
    fn groups_come_in_the_order_they_are_first_met() {
        let (keys, folded, open) = (four(), Keys::from(["y".into()]), Keys::from(["b".into()]));
        let groups: Vec<SharedString> = ["x", "y", "x", "y"].map(Into::into).to_vec();
        let tree = Tree::new(4, None, None);
        let mut rows = rows(&keys, &tree, &open, &folded);
        rows.detailed = &|row| row == 1;
        assert_eq!(said(&rows), ["a", "b", "b detail", "c", "d"]);
        rows.groups = Some(&groups);
        assert_eq!(said(&rows), ["x:2", "a", "c", "y:2 folded"]);
    }

    #[test]
    fn the_order_is_kept_until_the_rows_the_sort_or_the_search_are_others() {
        let asked = Rc::new(std::cell::Cell::new(0));
        let table = |rows: &Rc<Vec<&'static str>>| {
            let asked = asked.clone();
            let column = Column::new("name", "Name", |row: &&'static str| *row).sort(move |row| {
                asked.set(asked.get() + 1);
                *row
            });
            Table::new("t", "T", rows.clone(), |row| (*row).into(), [column]).search_by(|row| row.to_string())
        };
        let up = Sort {
            column: "name".into(),
            ascending: true,
        };
        let rows = Rc::new(vec!["b 2", "a 10", "a 9"]);
        let first = Kept::renewed(None, &table(&rows), Some(&up), None);
        assert_eq!((first.tree.top.as_slice(), asked.get()), ([2, 1, 0].as_slice(), 3));
        assert!(Rc::ptr_eq(
            &Kept::renewed(Some(&first), &table(&rows), Some(&up), None),
            &first
        ));
        // the same rows in a new list are read, not sorted
        let again = Kept::renewed(Some(&first), &table(&Rc::new(rows.to_vec())), Some(&up), None);
        assert!(Rc::ptr_eq(&again.tree, &first.tree));
        // a search neither reads nor sorts
        asked.set(0);
        let found = Kept::renewed(Some(&first), &table(&rows), Some(&up), Some("a".into()));
        assert_eq!(found.found.as_deref(), Some([false, true, true].as_slice()));
        assert!(Rc::ptr_eq(&found.tree, &first.tree) && asked.get() == 0);
        let down = Sort { ascending: false, ..up };
        let turned = Kept::renewed(Some(&first), &table(&rows), Some(&down), None);
        assert_eq!(turned.tree.top, [0, 1, 2]);
    }

    #[test]
    fn neighbors_share_a_band() {
        let some = |band: &'static str| Some(SharedString::from(band));
        let runs = bands(&[None, some("In"), some("In"), some("Out"), None]);
        let spans: Vec<_> = runs.iter().map(|(_, start, span)| (*start, *span)).collect();
        assert_eq!(spans, [(0, 1), (1, 2), (3, 1), (4, 1)]);
    }
}
