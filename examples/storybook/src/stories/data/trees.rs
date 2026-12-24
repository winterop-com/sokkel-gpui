use std::collections::HashSet;
use std::rc::Rc;

use gpui::{AnyView, App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    MenuItem, Tree, TreeLoad, TreeLoads, TreeMode, TreeMove, TreeNode, TreeRowToggle, TreeSearch, TreeToggled,
    TreeTrail, col, icons, move_tree_node, rename_tree_node, row,
};

use crate::{Story, page, shelf, still};

fn file(id: &'static str, label: &'static str, size: &'static str) -> TreeNode {
    TreeNode::new(id, label).icon(icons::FILE_TEXT).meta(size)
}

fn folder(id: &'static str, label: &'static str, inside: impl IntoIterator<Item = TreeNode>) -> TreeNode {
    TreeNode::new(id, label)
        .icon(icons::FOLDER)
        .open_icon(icons::FOLDER_OPEN)
        .children(inside)
}

fn files() -> Vec<TreeNode> {
    vec![
        folder(
            "harbor",
            "harbor",
            [
                folder(
                    "exports",
                    "exports",
                    [
                        file("nightly", "nightly-export.toml", "4 KB"),
                        file("weekly", "weekly-export.toml", "2 KB"),
                    ],
                ),
                file("sync", "sync-inventory.toml", "3 KB"),
                file("notes", "notes-on-the-quay-and-the-cranes.md", "12 KB"),
            ],
        ),
        folder("juniper", "juniper", [file("shed", "shed.toml", "1 KB")]),
        file("readme", "README.md", "6 KB"),
    ]
}

/// A project's files, which can be chosen, renamed, hidden and moved.
struct Files {
    nodes: Rc<Vec<TreeNode>>,
    chosen: Vec<SharedString>,
    hidden: HashSet<SharedString>,
}

impl Render for Files {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let tell = move |change: Box<dyn FnOnce(&mut Self)>, cx: &mut App| {
            let _ = view.update(cx, |files, cx| {
                change(files);
                cx.notify();
            });
        };
        let hidden = self.hidden.clone();
        let (select, rename, moved, hide) = (tell.clone(), tell.clone(), tell.clone(), tell);
        page().child(
            Tree::new("files", "Files", self.nodes.clone())
                .default_open(["harbor", "exports"])
                .selected(self.chosen.clone())
                .on_select(move |ids, _, cx| {
                    let ids = ids.to_vec();
                    select(Box::new(|files| files.chosen = ids), cx);
                })
                .on_rename(move |to, _, cx| {
                    if to.name.contains(' ') {
                        return Some("A file name has no spaces.".into());
                    }
                    let to = to.clone();
                    rename(
                        Box::new(move |files| {
                            files.nodes = Rc::new(rename_tree_node(&files.nodes, &to.id, &to.name));
                        }),
                        cx,
                    );
                    None
                })
                .on_move(move |step, _, cx| {
                    let TreeMove { id, to, .. } = step.clone();
                    moved(
                        Box::new(move |files| {
                            files.nodes = Rc::new(move_tree_node(&files.nodes, &id, to.parent.as_deref(), to.index));
                        }),
                        cx,
                    );
                })
                .toggle(
                    TreeRowToggle::new("hide", icons::EYE_OFF, "Hide", move |node| hidden.contains(&node.id))
                        .icon_off(icons::EYE)
                        .on_change(move |flipped, _, cx| {
                            let TreeToggled { id, on } = flipped.clone();
                            hide(
                                Box::new(move |files| {
                                    if on {
                                        files.hidden.insert(id);
                                    } else {
                                        files.hidden.remove(&id);
                                    }
                                }),
                                cx,
                            );
                        }),
                )
                .actions(|_, rename| {
                    vec![
                        MenuItem::action("Rename", move |_, window, cx| rename(window, cx))
                            .icon(icons::PENCIL)
                            .into(),
                        MenuItem::Separator,
                        MenuItem::action("Delete", |_, _, _| {})
                            .icon(icons::TRASH_2)
                            .destructive()
                            .into(),
                    ]
                }),
        )
    }
}

fn files_story(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Files {
        nodes: Rc::new(files()),
        chosen: vec!["sync".into()],
        hidden: ["weekly".into()].into(),
    })
    .into()
}

fn regions() -> Rc<Vec<TreeNode>> {
    let place = |id: &'static str, label: &'static str| TreeNode::new(id, label);
    Rc::new(vec![
        place("north", "North shore").meta("3").children([
            place("harbor", "Harbor").meta("12"),
            place("juniper", "Juniper").meta("8"),
            place("larkspur", "Larkspur").meta("4"),
        ]),
        place("south", "South shore").children([place("quay", "Harbor quay"), place("mill", "Mill")]),
        place("west", "West shore").has_children(),
        place("east", "East shore").has_children(),
        place("isles", "The isles").has_children(),
    ])
}

fn loads() -> TreeLoads {
    TreeLoads::from([
        ("west".into(), TreeLoad::Loading),
        ("east".into(), TreeLoad::Failed),
        ("isles".into(), TreeLoad::Done(Rc::default())),
    ])
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Tree", "Files", (360.0, 330.0), files_story)
            .act("hover", |s| s.hover("notes-on-the-quay-and-the-cranes.md"))
            .act("focus", |s| s.keys("tab down down"))
            .act("menu", |s| {
                s.click_right("sync-inventory.toml");
            })
            .act("renamed", |s| {
                s.keys("tab f2");
                s.type_text("sync inventory.toml");
                s.keys("enter");
            })
            .act("moved", |s| s.keys("tab alt-right"))
            .act("dragged", |s| {
                let (from, to) = (s.find("README.md").center(), s.find("sync-inventory.toml").center());
                s.drag_and_hold(from, to);
            })
            .act("dragged_into", |s| {
                let (from, to) = (s.find("README.md").center(), s.find("juniper").center());
                s.drag_and_hold(from, to);
            }),
        Story::new("Tree", "Choices", (1080.0, 400.0), |_, cx| {
            still(cx, |window, cx| {
                let shown = |tree: Tree| div().w(px(240.0)).child(tree);
                let harbor = TreeNode::new("harbor", "Harbor");
                let north = TreeNode::new("north", "North shore");
                let trail = TreeTrail {
                    node: harbor,
                    above: vec![north],
                };
                let part =
                    |name: &str, tree: Tree| col().gap(px(8.0)).child(shelf(name, window, cx)).child(shown(tree));
                row()
                    .items_start()
                    .gap(px(24.0))
                    .child(part(
                        "Boxes, lazy levels",
                        Tree::new("boxes", "Regions", regions())
                            .mode(TreeMode::Boxes)
                            .default_open(["north", "west", "east", "isles"])
                            .loads(loads())
                            .on_load(|_, _, _| {})
                            .selected(["harbor", "juniper"])
                            .unavailable(|node| (node.id == "larkspur").then(|| "No stock".into()))
                            .on_select(|_, _, _| {}),
                    ))
                    .child(part(
                        "Several, no boxes",
                        Tree::new("many", "Regions", regions())
                            .mode(TreeMode::Many)
                            .default_open(["south"])
                            .selected(["harbor", "juniper", "quay"])
                            .on_select(|_, _, _| {}),
                    ))
                    .child(part("A query", Tree::new("query", "Regions", regions()).query("harb")))
                    .child(
                        col()
                            .gap(px(16.0))
                            .child(part(
                                "The app's search",
                                Tree::new("found", "Regions", regions())
                                    .query("harb")
                                    .answers(TreeSearch::Found(Rc::new(vec![trail]))),
                            ))
                            .child(shown(
                                Tree::new("waiting", "Regions", regions())
                                    .query("x")
                                    .answers(TreeSearch::Waiting),
                            ))
                            .child(shown(
                                Tree::new("failed", "Regions", regions())
                                    .query("x")
                                    .answers(TreeSearch::Failed)
                                    .on_search_again(|_, _| {}),
                            ))
                            .child(shown(Tree::new("empty", "Regions", regions()).query("x")))
                            .child(shown(
                                Tree::new(
                                    "cut",
                                    "Sheets",
                                    vec![
                                        TreeNode::new("a", "Harbor inventory count: Sheet 170"),
                                        TreeNode::new("b", "Harbor inventory count: Sheet 95"),
                                    ],
                                )
                                .cut_middle(),
                            )),
                    )
            })
        }),
    ]
}
