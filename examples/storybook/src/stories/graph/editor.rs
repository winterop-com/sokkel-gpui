//! A pipeline being edited: the canvas tells of each gesture, and the story answers it in its own
//! steps, which undo takes back.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyView, App, ClickEvent, Context, Entity, IntoElement, KeyDownEvent, Modifiers, Pixels, Point, Render,
    SharedString, Window, div, point, prelude::*, px,
};
use sokkel_gpui::{Button, ButtonVariant, ChipTone, ControlSize, InputState, MenuItem, icons, row};
use sokkel_gpui_graph::{
    BlockBadge, BlockGroup, BlockPalette, BlockPicker, GraphAnchor, GraphEditing, GraphEvent, GraphHistory,
    GraphLayoutChoice, GraphLayoutMenu, GraphNodeWords, GraphNotice, GraphOptioned, GraphOverlay, GraphPointer,
    GraphToolbar, PipelineBlock, PipelineGraph, PipelineStep, cycle_path,
};

use crate::{Story, page};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Graph editor", "Editing", (1240.0, 560.0), |window, cx| {
            Editor::view(true, window, cx)
        })
        .act("chosen", |stage| stage.click("validate, schema"))
        .act("several", |stage| {
            stage.click("validate, schema");
            stage.click_with("Upload, upload · s3", Modifiers::shift());
        })
        .act("band", |stage| {
            let held = Modifiers::shift();
            stage.drag_with(at(600.0, 160.0), at(1130.0, 420.0), held);
        })
        .act("dragged", |stage| {
            let from = stage.find("notify, webhook").center();
            stage.drag(from, from + at(20.0, 80.0));
        })
        .act("nudged", |stage| {
            stage.click("notify, webhook");
            stage.keys("shift-down shift-down shift-down shift-down");
        })
        .act("connecting", |stage| {
            let from = stage.find("Fetch orders, fetch · http");
            stage.drag_and_hold(
                at(f32::from(from.right()), f32::from(from.center().y)),
                at(700.0, 420.0),
            );
        })
        .act("refused", |stage| {
            let (from, to) = (stage.find("notify, webhook"), stage.find("transform, sql"));
            stage.drag_and_hold(at(f32::from(from.right()), f32::from(from.center().y)), to.center());
        })
        .act("connecting by key", |stage| {
            stage.click("Fetch orders, fetch · http");
            stage.keys("c right right");
        })
        .act("connected by key", |stage| {
            stage.click("Fetch orders, fetch · http");
            stage.keys("c right right right enter");
        })
        .act("connected", |stage| {
            let (from, to) = (stage.find("Fetch orders, fetch · http"), stage.find("notify, webhook"));
            stage.drag(at(f32::from(from.right()), f32::from(from.center().y)), to.center());
        })
        .act("dropped", |stage| {
            let from = stage.find("notify, webhook");
            stage.drag(
                at(f32::from(from.right()), f32::from(from.center().y)),
                at(1080.0, 480.0),
            );
        })
        .act("edge", |stage| {
            let (from, to) = (stage.find("transform, sql"), stage.find("validate, schema"));
            stage.press_at(
                at(
                    (f32::from(from.right()) + f32::from(to.left())) / 2.0 - 12.0,
                    f32::from(from.center().y),
                ),
                1,
            );
        })
        .act("append", |stage| {
            stage.hover("notify, webhook");
            stage.click("Add a step after this one");
            stage.type_text("send");
        })
        .act("removed", |stage| {
            stage.click("validate, schema");
            stage.keys("backspace");
        })
        .act("undone", |stage| {
            stage.click("validate, schema");
            stage.keys("backspace cmd-z");
        })
        .act("menu", |stage| stage.click_right("validate, schema"))
        .act("menu_by_keys", |stage| stage.keys("tab tab tab shift-f10"))
        .act("edge_by_keys", |stage| stage.keys("tab tab enter"))
        .act("layout", |stage| stage.click("Layout"))
        .act("hint", |stage| {
            stage.click("validate, schema");
            stage.hover("Undo");
            stage.advance(Duration::from_secs(1));
        }),
        Story::new("Graph editor", "Palette", (1240.0, 560.0), |window, cx| {
            Editor::palette(window, cx)
        })
        .act("held", |stage| {
            let from = stage.find("Read CSV").center();
            stage.drag_and_hold(from, at(900.0, 440.0));
        })
        .act("dropped", |stage| {
            let from = stage.find("Read CSV").center();
            stage.drag(from, at(900.0, 440.0));
        }),
        Story::new("Graph editor", "Empty", (760.0, 360.0), |window, cx| {
            Editor::view(false, window, cx)
        })
        .act("first", |stage| stage.click("Add the first step")),
    ]
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn blocks() -> Vec<PipelineBlock> {
    vec![
        PipelineBlock::new("http.get", "source")
            .name("HTTP request")
            .description("Fetch records from a JSON endpoint.")
            .icon(icons::GLOBE),
        PipelineBlock::new("csv.read", "source")
            .name("Read CSV")
            .description("Read records from a CSV file in storage.")
            .icon(icons::FILE_SPREADSHEET)
            .badge(BlockBadge::new("legacy")),
        PipelineBlock::new("sql.query", "source")
            .name("SQL query")
            .description("Run a query and pass on its rows as records.")
            .icon(icons::DATABASE)
            .badge(
                BlockBadge::new("database")
                    .tone(ChipTone::Info)
                    .title("Reads from a database"),
            ),
        PipelineBlock::new("records.filter", "transform")
            .description("Keep the records that match a rule.")
            .icon(icons::FUNNEL),
        PipelineBlock::new("schema.check", "check")
            .name("Check the schema")
            .description("Stop on a record that does not fit.")
            .icon(icons::SHIELD_CHECK),
        PipelineBlock::new("email.send", "output")
            .name("Send an email")
            .description("Send the records on as a digest.")
            .icon(icons::MAIL),
        PipelineBlock::new("s3.put", "output")
            .name("Upload to storage")
            .description("Write the records as a file.")
            .icon(icons::CLOUD_UPLOAD),
    ]
}

fn groups() -> [BlockGroup; 4] {
    [
        BlockGroup::new("source", "Sources"),
        BlockGroup::new("transform", "Transforms"),
        BlockGroup::new("check", "Checks"),
        BlockGroup::new("output", "Outputs"),
    ]
}

#[derive(Clone, PartialEq)]
struct Step {
    code: SharedString,
    name: SharedString,
    kind: SharedString,
    needs: Vec<SharedString>,
}

#[derive(Clone, Default, PartialEq)]
struct Pipeline {
    steps: Vec<Step>,
    positions: BTreeMap<SharedString, (f32, f32)>,
}

impl Pipeline {
    fn nightly() -> Self {
        let steps = [
            ("fetch", "Fetch orders", "http", ""),
            ("transform", "", "sql", "fetch"),
            ("validate", "", "schema", "transform"),
            ("upload", "Upload", "s3", "validate"),
            ("notify", "", "webhook", "validate"),
        ];
        let steps = steps.map(|(code, name, kind, need)| Step {
            code: code.into(),
            name: name.into(),
            kind: kind.into(),
            needs: Some(need)
                .filter(|need| !need.is_empty())
                .map(Into::into)
                .into_iter()
                .collect(),
        });
        Self {
            steps: steps.into(),
            ..Self::default()
        }
    }

    fn drawn(&self) -> Vec<PipelineStep> {
        let steps = self.steps.iter().map(|step| {
            let drawn = PipelineStep::new(step.code.clone()).kind(step.kind.clone());
            drawn.name(step.name.clone()).needs(step.needs.iter().cloned())
        });
        steps.collect()
    }

    fn add(&mut self, kind: &SharedString, name: &SharedString, after: Option<&SharedString>) -> SharedString {
        let stem = kind.split('.').next().unwrap_or("step").to_owned();
        let free = |code: &String| !self.steps.iter().any(|step| step.code == *code);
        let code = (1..).map(|nth| format!("{stem}-{nth}")).find(free).unwrap_or(stem);
        let code = SharedString::from(code);
        self.steps.push(Step {
            code: code.clone(),
            name: name.clone(),
            kind: kind.clone(),
            needs: after.into_iter().cloned().collect(),
        });
        code
    }

    fn unneed(&mut self, target: &SharedString, source: &SharedString) {
        for step in self.steps.iter_mut().filter(|step| step.code == *target) {
            step.needs.retain(|need| need != source);
        }
    }

    fn remove(&mut self, codes: &[SharedString]) {
        self.steps.retain(|step| !codes.contains(&step.code));
        for step in &mut self.steps {
            step.needs.retain(|need| !codes.contains(need));
        }
        self.positions.retain(|code, _| !codes.contains(code));
    }
}

/// Where the picker stands, and what a block picked there comes after and before.
#[derive(Clone)]
struct Adding {
    at: GraphAnchor,
    title: SharedString,
    after: Option<SharedString>,
    before: Option<SharedString>,
    place: Option<Point<f32>>,
}

struct Editor {
    pipeline: GraphHistory<Pipeline>,
    selected: Vec<SharedString>,
    layout: GraphLayoutChoice,
    adding: Option<Adding>,
    refused: Option<SharedString>,
    search: Option<Entity<InputState>>,
}

impl Editor {
    fn new(pipeline: Pipeline) -> Self {
        Self {
            pipeline: GraphHistory::new(pipeline),
            selected: Vec::new(),
            layout: GraphLayoutChoice::default(),
            adding: None,
            refused: None,
            search: None,
        }
    }

    fn view(full: bool, _: &mut Window, cx: &mut App) -> AnyView {
        let pipeline = if full { Pipeline::nightly() } else { Pipeline::default() };
        cx.new(|_| Self::new(pipeline)).into()
    }

    fn palette(window: &mut Window, cx: &mut App) -> AnyView {
        let search = cx.new(|cx| InputState::new(window, cx));
        cx.new(|_| Self {
            search: Some(search),
            ..Self::new(Pipeline::nightly())
        })
        .into()
    }

    fn hear(&mut self, event: &GraphEvent, cx: &mut Context<Self>) {
        (self.refused, self.adding) = (None, None);
        let adding = |at: &GraphPointer, title: String| Adding {
            at: GraphAnchor::Point(at.graph),
            title: title.into(),
            after: None,
            before: None,
            place: None,
        };
        match event {
            GraphEvent::Connect { source, target } => self.pipeline.update(None, |pipeline| {
                for step in pipeline.steps.iter_mut().filter(|step| step.code == *target) {
                    if !step.needs.contains(source) {
                        step.needs.push(source.clone());
                    }
                }
            }),
            GraphEvent::Refuse { reason, .. } => self.refused = Some(reason.clone()),
            GraphEvent::Disconnect(edge) => {
                self.pipeline
                    .update(None, |pipeline| pipeline.unneed(&edge.target, &edge.source));
            }
            GraphEvent::Remove(codes) => {
                self.pipeline.update(None, |pipeline| pipeline.remove(codes));
                self.selected.retain(|code| !codes.contains(code));
            }
            GraphEvent::Move(moved) => self.pipeline.update(Some("move"), |pipeline| {
                let moved = moved.iter().map(|(code, at)| (code.clone(), (at.x, at.y)));
                pipeline.positions.extend(moved);
            }),
            GraphEvent::Append { node, at } => {
                self.adding = Some(Adding {
                    after: Some(node.clone()),
                    ..adding(at, format!("After {node}"))
                });
            }
            GraphEvent::Insert { edge, at } => {
                self.adding = Some(Adding {
                    after: Some(edge.source.clone()),
                    before: Some(edge.target.clone()),
                    ..adding(at, format!("Between {} and {}", edge.source, edge.target))
                });
            }
            GraphEvent::Drop { source, at } => {
                self.adding = Some(Adding {
                    after: Some(source.clone()),
                    place: Some(at.graph),
                    ..adding(at, format!("After {source}"))
                });
            }
            GraphEvent::DropItem { item, at } => {
                if let Some(block) = blocks().iter().find(|block| block.kind == *item) {
                    let place = Adding {
                        place: Some(at.graph),
                        ..adding(at, String::new())
                    };
                    self.add(block, &place);
                }
            }
        }
        cx.notify();
    }

    fn add(&mut self, block: &PipelineBlock, place: &Adding) {
        let mut added = SharedString::default();
        self.pipeline.update(None, |pipeline| {
            added = pipeline.add(&block.kind, block.title(), place.after.as_ref());
            if let Some((before, after)) = place.before.as_ref().zip(place.after.as_ref()) {
                pipeline.unneed(before, after);
                let target = pipeline.steps.iter_mut().find(|step| step.code == *before);
                target.into_iter().for_each(|step| step.needs.push(added.clone()));
            }
            let at = place.place.map(|at| (at.x, at.y - 20.0));
            pipeline.positions.extend(at.map(|at| (added.clone(), at)));
        });
        self.selected = vec![added];
        self.adding = None;
    }

    fn canvas(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let pipeline = self.pipeline.value();
        let steps = pipeline.drawn();
        let refusal = {
            let steps = Rc::new(pipeline.drawn());
            move |source: &str, target: &str| {
                let path = cycle_path(&steps, source, target)?;
                Some(SharedString::from(format!(
                    "{} would wait on itself",
                    path.join(" to ")
                )))
            }
        };
        let hears = cx.listener(|this, event: &GraphEvent, _, cx| this.hear(event, cx));
        let editing = GraphEditing::new(hears)
            .refuse(refusal)
            .append()
            .insert()
            .moves()
            .drop_on_ground()
            .drop_items();
        let can = (self.pipeline.can_undo(), self.pipeline.can_redo());
        let (layout, tools) = (self.layout, this.clone());
        let bar = move |controls: &sokkel_gpui_graph::GraphControls, _: &mut Window, _: &mut App| {
            let act = |act: fn(&mut Self)| {
                let this = tools.clone();
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    this.update(cx, |this, cx| {
                        act(this);
                        cx.notify();
                    })
                }
            };
            let this = tools.clone();
            GraphToolbar::new("tools")
                .controls(controls)
                .history(
                    can,
                    act(|this| {
                        this.pipeline.undo();
                    }),
                    act(|this| {
                        this.pipeline.redo();
                    }),
                )
                .on_layout(act(|this| {
                    this.pipeline.update(None, |pipeline| pipeline.positions.clear())
                }))
                .issues(0)
                .child(GraphLayoutMenu::new("layout", layout).on_change(move |to, _, cx| {
                    this.update(cx, |this, cx| {
                        this.layout = *to;
                        cx.notify();
                    })
                }))
        };
        let (adding, refused, held) = (self.adding.clone(), self.refused.clone(), this.clone());
        let over = move |controls: &sokkel_gpui_graph::GraphControls, _: &mut Window, _: &mut App| {
            let picker = adding.clone().map(|adding| {
                let (close, this) = (held.clone(), held.clone());
                let shut = move |cx: &mut App| {
                    close.update(cx, |this, cx| {
                        this.adding = None;
                        cx.notify();
                    })
                };
                let (title, link) = (
                    adding.title.clone(),
                    adding.after.clone().filter(|_| adding.place.is_some()),
                );
                GraphOverlay::new("adding", controls, adding.at.clone(), {
                    let shut = shut.clone();
                    move |room, _, _| {
                        let pick = move |block: &PipelineBlock, _: &mut Window, cx: &mut App| {
                            this.update(cx, |this, cx| {
                                this.add(block, &adding);
                                cx.notify();
                            })
                        };
                        BlockPicker::new("picker", blocks(), groups())
                            .title(title)
                            .room(room)
                            .on_select(pick)
                            .on_close(move |_, _, cx| shut(cx))
                    }
                })
                .link(link)
                .on_close(move |_, _, cx| shut(cx))
            });
            let notice = refused.clone().map(|words| {
                let this = held.clone();
                GraphNotice::new("refused", words).critical().on_close(move |_, _, cx| {
                    this.update(cx, |this, cx| {
                        this.refused = None;
                        cx.notify();
                    })
                })
            });
            notice
                .map(IntoElement::into_any_element)
                .into_iter()
                .chain(picker.map(IntoElement::into_any_element))
                .collect::<Vec<_>>()
        };
        let menu = {
            let this = this.clone();
            move |code: &SharedString, _: Point<f32>, _: &mut Window, _: &mut App| {
                let (this, code) = (this.clone(), code.clone());
                let remove = MenuItem::action("Remove step", move |_, _, cx| {
                    this.update(cx, |this, cx| this.hear(&GraphEvent::Remove(vec![code.clone()]), cx))
                });
                vec![MenuItem::Action(
                    remove.icon(icons::TRASH_2).shortcut("Del").destructive(),
                )]
            }
        };
        let first = move |_: &sokkel_gpui_graph::GraphControls, _: &mut Window, _: &mut App| {
            let this = this.clone();
            Button::new("first", "Add the first step")
                .icon(icons::PLUS)
                .variant(ButtonVariant::Outline)
                .size(ControlSize::Sm)
                .on_click(move |_, _, cx| {
                    this.update(cx, |this, cx| {
                        this.adding = Some(Adding {
                            at: GraphAnchor::Center,
                            title: "The first step".into(),
                            after: None,
                            before: None,
                            place: None,
                        });
                        cx.notify();
                    })
                })
        };
        let positions = pipeline
            .positions
            .iter()
            .map(|(code, (x, y))| (code.clone(), point(*x, *y)));
        PipelineGraph::new("editor", steps)
            .label("nightly-export")
            .selected(self.selected.iter().cloned())
            .positions(positions)
            .direction(self.layout.direction)
            .routing(self.layout.routing)
            .spacing(self.layout.spacing)
            .no_view_buttons()
            .editing(editing)
            .on_selected_change(cx.listener(|this, codes: &[SharedString], _, cx| {
                this.selected = codes.to_vec();
                cx.notify();
            }))
            .node_menu(menu)
            .toolbar(bar)
            .over(over)
            .empty_action(first)
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.search.as_ref().map(|search| {
            let palette = BlockPalette::new("blocks", search, blocks(), groups());
            let palette = palette.on_select(cx.listener(|this, block: &PipelineBlock, _, cx| {
                let after = this.selected.first().cloned();
                let place = Adding {
                    at: GraphAnchor::Center,
                    title: SharedString::default(),
                    after,
                    before: None,
                    place: None,
                };
                this.add(block, &place);
                cx.notify();
            }));
            div().flex_none().w(px(260.0)).h_full().child(palette)
        });
        let editor = row()
            .size_full()
            .items_stretch()
            .gap(px(16.0))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.pipeline.answer(&event.keystroke) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .children(palette)
            .child(div().flex_1().min_w_0().h_full().child(self.canvas(cx)));
        page().child(editor)
    }
}
