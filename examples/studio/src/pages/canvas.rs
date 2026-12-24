//! The pipeline's steps as a graph that edits them: every gesture is written into the pipeline's
//! YAML, and the graph is drawn from it again.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Focusable, IntoElement, Pixels, Point, SharedString, Window, point, px,
    size,
};
use sokkel_gpui::{Button, ControlSize, DialogClose, Icon, Issue, MenuItem, icons};
use sokkel_gpui_graph::{
    BlockGroup, BlockPicker, GraphAnchor, GraphControlButton, GraphDirection, GraphEditing, GraphEvent, GraphNodeWords,
    GraphNotice, GraphOptioned, GraphOverlay, GraphToolbar, PipelineBlock, PipelineGraph, PipelineStep, cycle_path,
};

use crate::app::{Hand, Studio};
use crate::backend::Positions;
use crate::desk::{Below, Picking};
use crate::model::PipelineView;
use crate::pipeline::{Pipeline, STEP_KINDS, kind_docs};
use crate::pipeline_edit::{add_step, connect, disconnect, remove_steps};

/// How far a box goes from the one it follows.
const GAP_ACROSS: f32 = 64.0;
const GAP_DOWN: f32 = 48.0;
/// How far a box's corner sits from the point it was put at, so the box lands under the pointer.
const DROP_OFFSET: Point<f32> = Point { x: 16.0, y: 22.0 };

/// Each kind of step's glyph, on its box and in the picker.
pub fn kind_icon(kind: &str) -> Option<Icon> {
    Some(match kind {
        "fetch" => icons::DOWNLOAD,
        "transform" => icons::SHUFFLE,
        "validate" => icons::SHIELD_CHECK,
        "upload" => icons::UPLOAD,
        "notify" => icons::BELL,
        _ => return None,
    })
}

fn blocks() -> Vec<PipelineBlock> {
    let blocks = STEP_KINDS.iter().map(|kind| {
        let group = match *kind {
            "fetch" => "read",
            "transform" | "validate" => "shape",
            _ => "write",
        };
        let block = PipelineBlock::new(*kind, group).description(kind_docs(kind).unwrap_or_default());
        match kind_icon(kind) {
            Some(icon) => block.icon(icon),
            None => block,
        }
    });
    blocks.collect()
}

fn groups() -> [BlockGroup; 3] {
    [
        BlockGroup::new("read", "Read"),
        BlockGroup::new("shape", "Shape"),
        BlockGroup::new("write", "Write"),
    ]
}

/// The button that was pressed, as a box a picker stands beside.
fn pressed(event: &ClickEvent) -> Bounds<Pixels> {
    match event {
        ClickEvent::Keyboard(press) => press.bounds,
        _ => Bounds::centered_at(event.position(), size(px(28.0), px(28.0))),
    }
}

/// Why no edge goes from one step to another.
fn refusal(steps: &[PipelineStep], needs: &HashMap<String, Vec<String>>, from: &str, to: &str) -> Option<SharedString> {
    if needs.get(to)?.iter().any(|need| need == from) {
        return Some(format!("{to} already comes after {from}.").into());
    }
    let mut round: Vec<String> = cycle_path(steps, from, to)?.iter().map(ToString::to_string).collect();
    round.push(to.to_owned());
    Some(format!("That makes a loop: {}.", round.join(" \u{2192} ")).into())
}

impl Studio {
    /// Where the boxes of the pipeline shown were moved to.
    fn moved(&self) -> Positions {
        let shown = self.desk.as_ref().and_then(|desk| self.backend.layouts.get(&desk.id));
        shown.cloned().unwrap_or_default()
    }

    fn place(&mut self, places: impl IntoIterator<Item = (String, (f32, f32))>) {
        if let Some(desk) = &self.desk {
            let kept = self.backend.layouts.entry(desk.id.clone()).or_default();
            kept.extend(places);
        }
    }

    fn pick(&mut self, picking: Option<Picking>) {
        if let Some(bench) = self.pipeline_bench() {
            bench.picking = picking;
        }
    }

    fn say(&mut self, words: String, refusal: bool) {
        if let Some(bench) = self.pipeline_bench() {
            bench.say(words, refusal);
        }
    }

    /// Takes back the last edit of the text, or makes it again: the graph's own are among them.
    pub fn turn_back(&mut self, redo: bool, cx: &mut Context<Self>) {
        let Some(desk) = &self.desk else { return };
        let turned = desk
            .doc
            .update(cx, |doc, cx| if redo { doc.redo(cx) } else { doc.undo(cx) });
        if turned && let Some(bench) = self.pipeline_bench() {
            bench.said = None;
        }
    }

    fn remove(&mut self, gone: &[SharedString], cx: &mut Context<Self>) {
        let ids: Vec<&str> = gone.iter().map(SharedString::as_ref).collect();
        if ids.is_empty() {
            return;
        }
        self.rewrite(false, cx, |text| remove_steps(text, &ids));
        if let Some(bench) = self.pipeline_bench() {
            bench.selected = bench.selected.take().filter(|step| !gone.contains(step));
            bench.picking = None;
        }
        let them = if ids.len() == 1 { "it" } else { "them" };
        self.say(format!("Removed {}. Undo brings {them} back.", ids.join(", ")), false);
    }

    fn hear_graph(&mut self, event: &GraphEvent, cx: &mut Context<Self>) {
        match event {
            GraphEvent::Connect { source, target } => {
                self.rewrite(false, cx, |text| connect(text, source, target));
                if let Some(bench) = self.pipeline_bench() {
                    bench.said = None;
                }
            }
            GraphEvent::Refuse { reason, .. } => self.say(reason.to_string(), true),
            GraphEvent::Disconnect(edge) => {
                self.rewrite(false, cx, |text| disconnect(text, &edge.source, &edge.target));
                self.say(format!("{} no longer comes after {}.", edge.target, edge.source), false);
            }
            GraphEvent::Remove(gone) => self.remove(gone, cx),
            GraphEvent::Move(moved) => {
                self.place(moved.iter().map(|(step, at)| (step.to_string(), (at.x, at.y))));
            }
            GraphEvent::Append { node, .. } => {
                self.choose(Some(node.clone()), cx);
                self.pick(Some(Picking::After(node.clone())));
            }
            GraphEvent::Insert { edge, .. } => self.pick(Some(Picking::Between(edge.clone()))),
            GraphEvent::Drop { source, at } => {
                self.choose(Some(source.clone()), cx);
                self.pick(Some(Picking::Drop {
                    source: source.clone(),
                    at: at.graph,
                }));
            }
            GraphEvent::DropItem { .. } => {}
        }
        cx.notify();
    }

    /// Adds a step of the kind picked where the picker stands for.
    fn add(&mut self, kind: &str, pipeline: &Pipeline, cx: &mut Context<Self>) {
        let places = self.moved();
        let Some(bench) = self.pipeline_bench() else { return };
        let Some(picking) = bench.picking.take() else {
            return;
        };
        bench.said = None;
        let controls = bench.controls.clone();
        let placed = pipeline.steps.iter().any(|step| places.contains_key(&step.id));
        let down = controls.direction(cx) == GraphDirection::Down;
        let next = |of: Bounds<f32>| {
            if down {
                point(of.left(), of.bottom() + GAP_DOWN)
            } else {
                point(of.right() + GAP_ACROSS, of.top())
            }
        };
        // a graph laid out by itself places the new step; one placed by hand is told where it goes
        let beside = |step: &str| controls.node_box(step, cx).filter(|_| placed).map(next);
        let past_all = || {
            let boxes = pipeline.steps.iter().filter_map(|step| controls.node_box(&step.id, cx));
            boxes.reduce(|all, one| all.union(&one)).filter(|_| placed).map(next)
        };
        let under = |at: Point<f32>| Some(at - DROP_OFFSET);
        let (after, before, at) = match &picking {
            Picking::After(step) => (Some(step), None, beside(step)),
            Picking::Between(edge) => (Some(&edge.source), Some(&edge.target), None),
            Picking::Drop { source, at } => (Some(source), None, under(*at)),
            Picking::Here(at) => (None, None, under(*at)),
            Picking::Button { after: Some(step), .. } => (Some(step), None, beside(step)),
            Picking::Button { after: None, .. } => (None, None, past_all()),
        };
        let needs: Vec<String> = after.into_iter().map(ToString::to_string).collect();
        let mut added = String::new();
        self.rewrite(false, cx, |text| {
            let (text, id) = add_step(text, kind, &needs, before.map(SharedString::as_ref));
            added = id;
            text
        });
        if added.is_empty() {
            return;
        }
        self.place(at.map(|at| (added.clone(), (at.x, at.y))));
        self.choose(Some(added.into()), cx);
    }

    /// Opens the picker beside a button, or closes the one it opened.
    fn pick_from_button(&mut self, beside: Bounds<Pixels>) {
        if let Some(bench) = self.pipeline_bench() {
            bench.picking = match bench.picking {
                Some(Picking::Button { .. }) => None,
                _ => Some(Picking::Button {
                    after: bench.selected.clone(),
                    beside,
                }),
            };
        }
    }
}

/// The menu of a step pressed with the right button.
fn step_menu(step: &SharedString, hand: &Hand) -> Vec<MenuItem> {
    let item = |label, act: fn(&mut Studio, &SharedString, &mut Window, &mut Context<Studio>)| {
        let step = step.clone();
        MenuItem::action(label, hand.press(move |app, window, cx| act(app, &step, window, cx)))
    };
    vec![
        MenuItem::label(step.clone()),
        item("Add a step after", |app, step, _, _| {
            app.pick(Some(Picking::After(step.clone())));
        })
        .into(),
        item("Settings", |app, step, _, _| {
            if let Some(bench) = app.pipeline_bench() {
                (bench.selected, bench.below) = (Some(step.clone()), Below::Step);
            }
        })
        .into(),
        item("Show in the text", |app, step, window, cx| {
            if app.backend.prefs.pipeline_view == PipelineView::Graph {
                app.backend.prefs.pipeline_view = PipelineView::Split;
            }
            app.choose(Some(step.clone()), cx);
            if let Some(desk) = &app.desk {
                let text = desk.editor.focus_handle(cx);
                // once the menu has given the focus back
                window.defer(cx, move |window, cx| window.focus(&text, cx));
            }
        })
        .into(),
        MenuItem::Separator,
        item("Remove step", |app, step, _, cx| {
            app.remove(std::slice::from_ref(step), cx)
        })
        .destructive()
        .into(),
    ]
}

/// The picker of a step to add, and the sentence at the graph's foot.
fn over(
    app: &mut Studio,
    pipeline: &Rc<Pipeline>,
    hand: &Hand,
) -> impl Fn(&sokkel_gpui_graph::GraphControls) -> Vec<AnyElement> + 'static {
    let bench = app.pipeline_bench();
    let (picking, said) = bench.map_or((None, None), |bench| (bench.picking.clone(), bench.said.clone()));
    let (hand, pipeline) = (hand.clone(), pipeline.clone());
    move |controls| {
        let picker = picking.clone().map(|picking| {
            let after = |step: &SharedString| format!("After {step}");
            let (anchor, title, link) = match &picking {
                Picking::After(step) => {
                    let beside = GraphAnchor::Node {
                        code: step.clone(),
                        dx: 34.0,
                        dy: 0.0,
                    };
                    (beside, after(step), None)
                }
                Picking::Between(edge) => {
                    let title = format!("Between {} and {}", edge.source, edge.target);
                    (GraphAnchor::Edge(edge.clone()), title, None)
                }
                Picking::Drop { source, at } => (GraphAnchor::Point(*at), after(source), Some(source.clone())),
                Picking::Here(at) => (GraphAnchor::Point(*at), "A step on its own".to_owned(), None),
                Picking::Button { after: step, beside } => {
                    let title = step.as_ref().map_or("A step on its own".to_owned(), after);
                    (GraphAnchor::Box(*beside), title, None)
                }
            };
            let (add, pipeline, shut) = (hand.clone(), pipeline.clone(), hand.act(|app, _, _| app.pick(None)));
            GraphOverlay::new("adding", controls, anchor, move |room, _, _| {
                let pick = add.hear(move |app, block: &PipelineBlock, _, cx| {
                    app.add(&block.kind, &pipeline, cx);
                });
                BlockPicker::new("picker", blocks(), groups())
                    .title(title)
                    .placeholder("Find a kind of step")
                    .room(room)
                    .on_select(pick)
                    .on_close(move |_, window, cx| shut(window, cx))
            })
            .link(link)
            .on_close(hand.hear(|app, _: &DialogClose, _, _| app.pick(None)))
        });
        let notice = said.clone().map(|said| {
            let notice = GraphNotice::new("said", said.words);
            let notice = if said.refusal { notice.critical() } else { notice };
            notice.on_close(hand.press(|app, _, _| {
                if let Some(bench) = app.pipeline_bench() {
                    bench.said = None;
                }
            }))
        });
        let notice = notice.map(IntoElement::into_any_element);
        notice
            .into_iter()
            .chain(picker.map(IntoElement::into_any_element))
            .collect()
    }
}

/// The steps on a canvas that edits them. Undo and redo are the text's own, so the text and the
/// graph go back together.
pub fn canvas(
    app: &mut Studio,
    pipeline: &Rc<Pipeline>,
    issues: &HashMap<String, Vec<Issue>>,
    hand: &Hand,
    cx: &Context<Studio>,
) -> Option<PipelineGraph> {
    let places = app.moved();
    let placed = pipeline.steps.iter().any(|step| places.contains_key(&step.id));
    let doc = app.desk.as_ref()?.doc.read(cx);
    let can = (doc.can_undo(), doc.can_redo());
    let over = over(app, pipeline, hand);
    let bench = app.pipeline_bench()?;

    let known = |need: &String, of: &str| need != of && pipeline.steps.iter().any(|step| step.id == *need);
    let steps: Vec<PipelineStep> = pipeline
        .steps
        .iter()
        .map(|step| {
            let needs = step.needs.iter().filter(|need| known(need, &step.id)).cloned();
            let drawn = PipelineStep::new(step.id.clone())
                .kind(step.kind.clone())
                .needs(needs)
                .issues(issues.get(&step.id).cloned().unwrap_or_default());
            match kind_icon(&step.kind) {
                Some(icon) => drawn.icon(icon),
                None => drawn,
            }
        })
        .collect();

    let needs: HashMap<String, Vec<String>> = pipeline
        .steps
        .iter()
        .map(|step| (step.id.clone(), step.needs.clone()))
        .collect();
    let checked = steps.clone();
    let editing = GraphEditing::new(hand.hear(|app, event: &GraphEvent, _, cx| {
        app.hear_graph(event, cx);
    }))
    .refuse(move |from, to| refusal(&checked, &needs, from, to))
    .append()
    .insert()
    .moves()
    .drop_on_ground();

    let first_issue = pipeline.steps.iter().find(|step| issues.contains_key(&step.id));
    let first_issue = first_issue.map(|step| SharedString::from(step.id.clone()));
    let (count, wrong) = (pipeline.steps.len(), issues.len());
    let tools = hand.clone();
    let toolbar = move |_: &sokkel_gpui_graph::GraphControls, _: &mut Window, _: &mut gpui::App| {
        let bar = GraphToolbar::new("tools").history(
            can,
            tools.press(|app, _, cx| app.turn_back(false, cx)),
            tools.press(|app, _, cx| app.turn_back(true, cx)),
        );
        let bar = if placed {
            bar.on_layout(tools.press(|app, _, _| {
                if let Some(desk) = &app.desk {
                    app.backend.layouts.remove(&desk.id);
                }
            }))
        } else {
            bar
        };
        let bar = if count > 0 { bar.issues(wrong) } else { bar };
        match first_issue.clone() {
            Some(step) => bar.on_issues(tools.press(move |app, _, cx| app.choose(Some(step.clone()), cx))),
            None => bar,
        }
    };
    let (menu, ground, first, extra) = (hand.clone(), hand.clone(), hand.clone(), hand.clone());
    let name = if pipeline.name.is_empty() {
        "Pipeline"
    } else {
        &pipeline.name
    };
    Some(
        PipelineGraph::new("steps", steps)
            .label(name.to_owned())
            .empty_words("No steps yet")
            .selected(bench.selected.clone())
            .positions(places.iter().map(|(step, (x, y))| (step.clone(), point(*x, *y))))
            .controls(&bench.controls)
            .on_select(hand.hear(|app, step: &Option<SharedString>, _, cx| {
                app.choose(step.clone(), cx);
            }))
            .editing(editing)
            .node_menu(move |step, _, window, cx| {
                let chosen = step.clone();
                menu.act(move |app, _, cx| {
                    app.choose(Some(chosen.clone()), cx);
                    app.pick(None);
                })(window, cx);
                step_menu(step, &menu)
            })
            // the ground's menu is the picker itself
            .pane_menu(move |at, window, cx| {
                ground.act(move |app, _, _| app.pick(Some(Picking::Here(at))))(window, cx);
                Vec::new()
            })
            .toolbar(toolbar)
            .over(move |controls, _, _| over(controls))
            .empty_action(move |_, _, _| {
                Button::new("first", "Add step")
                    .icon(icons::PLUS)
                    .size(ControlSize::Sm)
                    .on_click(first.hear(|app, event: &ClickEvent, _, _| app.pick_from_button(pressed(event))))
            })
            .extra_buttons(move |_, _, _| {
                [GraphControlButton::new("add", icons::PLUS, "Add a step")
                    .on_click(extra.hear(|app, event: &ClickEvent, _, _| app.pick_from_button(pressed(event))))]
            }),
    )
}
