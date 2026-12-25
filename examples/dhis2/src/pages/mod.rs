//! The pages, and what more than one of them draws.

pub mod data_elements;
pub mod functions;
pub mod indicator;
pub mod indicators;
pub mod org_units;
pub mod program_rules;
pub mod validation_rule;
pub mod validation_rules;

use std::borrow::Borrow;
use std::rc::Rc;

use gpui::{App, SharedString, Window};
use sokkel_gpui::{Button, ConfirmDialog, ControlSize, Day, DialogClose, DialogConfirm, TreeNode, TreeSelect, icons};
use tidevann_shared::Demo as _;

use crate::app::{Hand, Open, Workbench};
use crate::data::metadata::{OrgUnit, TODAY, children_of, org_unit, root};

/// What a page holds while it is open.
pub trait Held: Sized + 'static {
    fn of(open: &mut Open) -> Option<&mut Self>;
}

/// Hears a part's change for the page that is open.
pub fn edit<P: Held, V: ToOwned + ?Sized + 'static>(
    hand: &Hand,
    put: impl Fn(&mut P, &V) + 'static,
) -> impl Fn(&V, &mut Window, &mut App) + 'static
where
    V::Owned: Borrow<V> + 'static,
{
    hand.hear(move |app, value: &V, _, _| {
        if let Some(page) = P::of(&mut app.open) {
            put(page, value);
        }
    })
}

/// A page's row, asked about before it is deleted.
pub trait Deletes: Held {
    fn ask(&mut self, asking: bool);
}

pub fn delete_button<P: Deletes>(hand: &Hand) -> Button {
    Button::new("delete", "Delete")
        .icon(icons::TRASH_2)
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, _, _| {
            if let Some(page) = P::of(&mut app.open) {
                page.ask(true);
            }
        }))
}

/// The question before a row is deleted.
pub fn delete_question<P: Deletes>(
    name: &str,
    detail: &'static str,
    remove: fn(&mut Workbench, &mut Window, &mut gpui::Context<Workbench>),
    hand: &Hand,
) -> ConfirmDialog {
    let act = hand.press(move |app, window, cx| {
        if let Some(page) = P::of(&mut app.open) {
            page.ask(false);
        }
        remove(app, window, cx);
    });
    ConfirmDialog::new(
        "delete-question",
        format!("Delete {name}?"),
        DialogConfirm::new("Delete", act).destructive(),
    )
    .detail(detail)
    .on_close(edit(hand, |page: &mut P, _: &DialogClose| page.ask(false)))
}

/// The organization units as a tree, the country at its root.
pub fn unit_tree() -> Rc<Vec<TreeNode>> {
    fn node(unit: &OrgUnit) -> TreeNode {
        let node = TreeNode::new(unit.id.clone(), unit.name.clone());
        match children_of(&unit.id) {
            below if below.is_empty() => node,
            below => node.children(below.into_iter().map(node_of)),
        }
    }
    fn node_of(unit: &'static OrgUnit) -> TreeNode {
        node(unit)
    }
    Rc::new(org_unit(root()).map(node).into_iter().collect())
}

/// Chooses the unit an expression or a rule is run for.
pub fn unit_field<P: Held>(unit: &str, put: fn(&mut P, &str), hand: &Hand) -> TreeSelect {
    TreeSelect::new("unit", "Organization unit", unit_tree())
        .value([unit.to_owned()])
        .default_expanded([root()])
        .on_change(edit(hand, move |page: &mut P, ids: &[SharedString]| {
            put(page, ids.first().map_or(root(), |id| id));
        }))
}

/// The day the web's demo is held at, which its month picker offers up to.
pub fn today() -> Day {
    Day::parse(TODAY).expect("a day")
}

pub fn unit_name(id: &str) -> &str {
    org_unit(id).map_or(id, |unit| &unit.name)
}

/// Leaves a page whose row is gone.
pub fn leave(app: &mut Workbench, to: &str) {
    app.open = Open::None;
    app.go(to);
}
