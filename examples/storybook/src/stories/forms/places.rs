use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyView, App, Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::{Fielded, Issue, TreeLoad, TreeLoads, TreeNode, TreeSearch, TreeSelect, TreeTrail, col, icons};

use crate::{Story, page};

/// The company's places: harbors, their piers and the docks at them.
fn places() -> Vec<TreeNode> {
    let dock = |id: &'static str, label: &'static str, jobs: &'static str| TreeNode::new(id, label).meta(jobs);
    vec![
        TreeNode::new("harbor", "Harbor").icon(icons::ANCHOR).children([
            TreeNode::new("north", "North pier").children([
                dock("n1", "Dock 1", "4 jobs"),
                dock("n2", "Dock 2", "1 job"),
                dock(
                    "n3",
                    "Dock 3, behind the old customs house and the net store",
                    "12 jobs",
                ),
            ]),
            TreeNode::new("south", "South pier").children([dock("s4", "Dock 4", "2 jobs"), dock("s5", "Dock 5", "")]),
        ]),
        TreeNode::new("juniper", "Juniper")
            .icon(icons::ANCHOR)
            .children([dock("j1", "Fuel dock", "3 jobs"), dock("j2", "Dry dock", "1 job")]),
        TreeNode::new("larkspur", "Larkspur").icon(icons::ANCHOR),
    ]
}

/// The same places, a harbor's piers loaded once it is opened.
fn harbors() -> Vec<TreeNode> {
    let shallow = |node: TreeNode| {
        let bare = TreeNode::new(node.id.clone(), node.label.clone()).icon(icons::ANCHOR);
        if node.children.is_empty() {
            bare
        } else {
            bare.has_children()
        }
    };
    places().into_iter().map(shallow).collect()
}

struct Places {
    value: Vec<SharedString>,
    multiple: bool,
    lazy: bool,
    open: bool,
    loads: TreeLoads,
    answer: Option<TreeSearch>,
}

impl Places {
    fn load(&mut self, node: &TreeNode, cx: &mut Context<Self>) {
        let id = node.id.clone();
        self.loads.insert(id.clone(), TreeLoad::Loading);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let found = places().into_iter().find(|place| place.id == id);
            let load = match found.filter(|place| place.id != "juniper") {
                Some(place) => TreeLoad::Done(place.children),
                None => TreeLoad::Failed,
            };
            this.update(cx, |this, cx| {
                this.loads.insert(id, load);
                cx.notify();
            })
        })
        .detach();
    }

    fn search(&mut self, query: &SharedString, cx: &mut Context<Self>) {
        self.answer = Some(TreeSearch::Waiting);
        cx.notify();
        let query = query.to_lowercase();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let mut found = Vec::new();
            for harbor in places() {
                for node in harbor.children.iter() {
                    if node.label.to_lowercase().contains(&query) {
                        found.push(TreeTrail {
                            node: node.clone(),
                            above: vec![harbor.clone()],
                        });
                    }
                }
            }
            let answer = match query.as_str() {
                "down" => TreeSearch::Failed,
                _ => TreeSearch::Found(Rc::new(found)),
            };
            this.update(cx, |this, cx| {
                this.answer = Some(answer);
                cx.notify();
            })
        })
        .detach();
    }
}

impl Render for Places {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nodes = if self.lazy { harbors() } else { places() };
        let place = TreeSelect::new("place", "Place", nodes)
            .value(self.value.clone())
            .default_open(self.open)
            .on_change(cx.listener(|this, ids: &[SharedString], _, cx| {
                this.value = ids.to_vec();
                cx.notify();
            }));
        let place = if self.multiple { place.multiple() } else { place };
        let place = if self.lazy {
            place
                .loads(self.loads.clone())
                .on_load(cx.listener(|this, node: &TreeNode, _, cx| this.load(node, cx)))
                .search(
                    self.answer.clone(),
                    cx.listener(|this, query: &SharedString, _, cx| this.search(query, cx)),
                )
        } else {
            place.unavailable(|node| (node.id == "n2").then(|| "Full".into()))
        };
        let optional = TreeSelect::new("optional", "Moved from", places())
            .optional()
            .help("Leave it empty for a new boat.");
        let late = TreeSelect::new("late", "Winter place", places())
            .value(["larkspur"])
            .issues([Issue::critical("Larkspur is closed in winter.")]);
        let off = TreeSelect::new("off", "Home", places())
            .value(["j1", "j2"])
            .disabled(true);
        page().child(
            col()
                .w(px(340.0))
                .gap(px(20.0))
                .child(place)
                .child(optional)
                .child(late)
                .child(off),
        )
    }
}

fn story(value: &[&'static str], multiple: bool, lazy: bool, open: bool, cx: &mut App) -> AnyView {
    let value = value.iter().map(|id| SharedString::from(*id)).collect();
    cx.new(|_| Places {
        value,
        multiple,
        lazy,
        open,
        loads: TreeLoads::new(),
        answer: None,
    })
    .into()
}

const LONG: Duration = Duration::from_secs(2);

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Tree select", "Fields", (388.0, 460.0), |_, cx| {
            story(&["s4"], false, false, false, cx)
        })
        .act("focus", |s| s.keys("tab"))
        .act("optional", |s| s.click("Moved from")),
        Story::new("Tree select", "One", (388.0, 460.0), |_, cx| {
            story(&["n1"], false, false, true, cx)
        })
        .act("chosen", |s| {
            s.click("Dock 3, behind the old customs house and the net store")
        })
        .act("search", |s| s.type_text("dry"))
        .act("empty", |s| s.type_text("lighthouse"))
        .act("clear", |s| s.click("Clear"))
        .act("by key", |s| s.keys("tab tab down down")),
        Story::new("Tree select", "Several", (388.0, 460.0), |_, cx| {
            story(&["n1", "s4", "j2"], true, false, true, cx)
        })
        .act("one more", |s| s.click("Dock 5")),
        Story::new("Tree select", "Asked", (388.0, 460.0), |_, cx| {
            story(&[], false, true, true, cx)
        })
        .light_only()
        .act("loading", |s| s.click("Harbor toggle"))
        .act("loaded", |s| {
            s.click("Harbor toggle");
            s.advance(LONG);
        })
        .act("failed", |s| {
            s.click("Juniper toggle");
            s.advance(LONG);
        })
        .act("searching", |s| {
            s.type_text("dock");
            s.advance(Duration::from_millis(600));
        })
        .act("found", |s| {
            s.type_text("dock");
            s.advance(LONG);
            s.click("Fuel dock");
        })
        .act("no answer", |s| {
            s.type_text("down");
            s.advance(LONG);
        }),
    ]
}
