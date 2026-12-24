//! Choosing as a file manager does, for the tree and the asset grid (a table's boxes add to the
//! choice, with the rows under each, by a way of their own): a plain press
//! chooses the item alone, Cmd (Ctrl elsewhere) adds or takes one away, Shift chooses the run
//! from the anchor.

use std::collections::HashSet;

use gpui::{App, Modifiers, SharedString};

/// How an item was pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RangePress {
    pub range: bool,
    pub toggle: bool,
}

impl RangePress {
    pub fn held(keys: Modifiers, cx: &App) -> Self {
        Self {
            range: keys.shift,
            toggle: keys.secondary(cx),
        }
    }
}

/// The ids from `from` to `to` in the order given, both ends counted; none when either is not in it.
fn between<'a>(order: &'a [SharedString], from: &str, to: &str) -> &'a [SharedString] {
    let at = |id: &str| order.iter().position(|each| each == id);
    match (at(from), at(to)) {
        (Some(a), Some(b)) => &order[a.min(b)..=a.max(b)],
        _ => &[],
    }
}

/// The choice after `id` is pressed among the items in `order`, and the anchor the next Shift
/// press counts its run from. Shift takes the place of the choice, or with Cmd adds to it; without
/// an anchor the last item chosen is one.
pub fn range_select(
    order: &[SharedString],
    selected: &[SharedString],
    anchor: Option<&SharedString>,
    id: &SharedString,
    press: RangePress,
) -> (Vec<SharedString>, SharedString) {
    let anchor = anchor.or(selected.last()).filter(|_| press.range);
    if let Some(anchor) = anchor {
        let run = between(order, anchor, id);
        if !run.is_empty() {
            if !press.toggle {
                return (run.to_vec(), anchor.clone());
            }
            let had: HashSet<&SharedString> = selected.iter().collect();
            let more = run.iter().filter(|each| !had.contains(each));
            return (selected.iter().chain(more).cloned().collect(), anchor.clone());
        }
    }
    let next = if !press.toggle {
        vec![id.clone()]
    } else if selected.contains(id) {
        selected.iter().filter(|each| *each != id).cloned().collect()
    } else {
        selected.iter().chain([id]).cloned().collect()
    };
    (next, id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&'static str]) -> Vec<SharedString> {
        list.iter().map(|id| SharedString::from(*id)).collect()
    }

    fn select(
        chosen: &[&'static str],
        anchor: Option<&'static str>,
        id: &'static str,
        range: bool,
        toggle: bool,
    ) -> (Vec<SharedString>, SharedString) {
        let order = ids(&["a", "b", "c", "d", "e"]);
        let anchor = anchor.map(SharedString::from);
        range_select(
            &order,
            &ids(chosen),
            anchor.as_ref(),
            &id.into(),
            RangePress { range, toggle },
        )
    }

    #[test]
    fn a_plain_press_chooses_alone_and_cmd_adds_or_takes_away() {
        assert_eq!(select(&["a"], None, "c", false, false), (ids(&["c"]), "c".into()));
        assert_eq!(
            select(&["c"], Some("c"), "e", false, true),
            (ids(&["c", "e"]), "e".into())
        );
        assert_eq!(select(&["c", "e"], Some("e"), "c", false, true).0, ids(&["e"]));
    }

    #[test]
    fn shift_chooses_the_run_from_the_anchor_which_stays() {
        assert_eq!(
            select(&["b"], Some("b"), "d", true, false),
            (ids(&["b", "c", "d"]), "b".into())
        );
        assert_eq!(
            select(&["b", "c", "d"], Some("b"), "a", true, false),
            (ids(&["a", "b"]), "b".into())
        );
        assert_eq!(select(&["e"], Some("a"), "b", true, true).0, ids(&["e", "a", "b"]));
        assert_eq!(select(&[], None, "d", true, false).0, ids(&["d"]));
    }
}
