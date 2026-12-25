mod harbor;

use std::time::Duration;

use gpui::{App, Context, IntoElement, Modifiers, Point, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{Badge, BadgeVariant, ControlSize, IconButton, TextExt, TextRole, col, icons, row, tokens};
use sokkel_gpui_scene::{
    AxisGizmo, SceneCamera, SceneCanvas, SceneHandle, SceneObject, SceneSnap, SceneStatus, SceneTool, SceneView,
    TransformSpace, TransformSpaceValue, TransformTools, Transformed, ViewportOverlay, ViewportPlacement,
};

use crate::{Story, still};
use harbor::{beam, harbor, harbor_camera, shapes};

const ROOM: (f32, f32) = (840.0, 600.0);

/// A canvas whose objects and selection the page holds, as an app does.
struct Harbor {
    objects: Vec<SceneObject>,
    selected: Option<SharedString>,
    dress: fn(SceneCanvas) -> SceneCanvas,
}

fn harbor_page(cx: &mut App, selected: Option<&'static str>, dress: fn(SceneCanvas) -> SceneCanvas) -> gpui::AnyView {
    cx.new(|_| Harbor {
        objects: harbor(),
        selected: selected.map(Into::into),
        dress,
    })
    .into()
}

fn moved(objects: &mut [SceneObject], change: &Transformed) {
    if let Some(object) = objects.iter_mut().find(|object| object.id == change.id) {
        object.set_transform(change.to);
    }
}

impl Render for Harbor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (page, select) = (cx.entity(), cx.entity());
        let canvas = SceneCanvas::new("harbor", self.objects.clone())
            .default_camera(harbor_camera())
            .selected(self.selected.clone())
            .on_select(move |selected, _, cx| {
                select.update(cx, |this, cx| {
                    this.selected = selected.clone();
                    cx.notify();
                });
            })
            .on_transform(move |change, _, cx| {
                page.update(cx, |this, cx| {
                    moved(&mut this.objects, change);
                    cx.notify();
                });
            });
        (self.dress)(canvas)
    }
}

/// An editor's viewport: the tools, the axes and a view bar over the harbor, and beside it what the
/// canvas tells the app.
struct Editor {
    objects: Vec<SceneObject>,
    selected: Option<SharedString>,
    snap: bool,
    handle: SceneHandle,
    told: Vec<String>,
}

impl Editor {
    fn tell(&mut self, what: &str, detail: impl std::fmt::Display, cx: &mut Context<Self>) {
        self.told.push(format!("{what} {detail}"));
        cx.notify();
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let page = cx.entity();
        let tells = move |change: fn(&mut Editor, &mut Context<Editor>, String)| {
            let page = page.clone();
            move |detail: String, cx: &mut App| page.update(cx, |this, cx| change(this, cx, detail))
        };
        let (tool, space, view) = (
            tells(|this, cx, tool| this.tell("tool", tool, cx)),
            tells(|this, cx, space| this.tell("space", space, cx)),
            tells(|this, cx, view| this.tell("view", view, cx)),
        );
        let inspect = tells(|this, cx, id| this.tell("inspect", id, cx));
        let (select, drag, commit, frame) = (cx.entity(), cx.entity(), cx.entity(), self.handle.clone());
        let canvas = SceneCanvas::new("viewport", self.objects.clone())
            .default_camera(harbor_camera())
            .selected(self.selected.clone())
            .snap(self.snap)
            .handle(&self.handle)
            .on_select(move |selected, _, cx| {
                select.update(cx, |this, cx| {
                    this.tell("selected", selected.as_deref().unwrap_or("nothing"), cx);
                    this.selected = selected.clone();
                });
            })
            .on_tool(move |value, _, cx| tool(value.name().into(), cx))
            .on_space(move |value, _, cx| space(value.name().into(), cx))
            .on_view(move |value, _, cx| view(value.name().into(), cx))
            .on_inspect(move |id, _, cx| inspect(id.to_string(), cx))
            .on_transform(move |change, _, cx| {
                drag.update(cx, |this, cx| {
                    moved(&mut this.objects, change);
                    cx.notify();
                });
            })
            .on_transform_commit(move |change, _, cx| {
                let id = change.id.clone();
                let [x, y, z] = change.to.position;
                commit.update(cx, |this, cx| {
                    this.tell("commit", format!("{id} {x:.2} {y:.2} {z:.2}"), cx);
                });
            })
            .child(
                ViewportOverlay::new("tools", ViewportPlacement::TopLeft)
                    .bar()
                    .child(TransformTools::new("tools")),
            )
            .child(ViewportOverlay::new("axes", ViewportPlacement::TopRight).child(AxisGizmo::new("axes")))
            .child(
                ViewportOverlay::new("view", ViewportPlacement::Bottom)
                    .bar()
                    .label("View")
                    .child(TransformSpace::new("space"))
                    .child(
                        IconButton::new("snap", icons::MAGNET, "Snap")
                            .pressed(self.snap)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.snap = !this.snap;
                                cx.notify();
                            })),
                    )
                    .child(
                        IconButton::new("frame", icons::FOCUS, "Frame selection")
                            .on_click(move |_, _, cx| frame.frame(cx)),
                    ),
            );
        row()
            .size_full()
            .items_stretch()
            .child(div().flex_1().min_w_0().child(canvas))
            .child(
                col()
                    .w(px(220.0))
                    .flex_none()
                    .gap(px(4.0))
                    .p(px(12.0))
                    .border_l_1()
                    .border_color(t.color("border"))
                    .code_role(&t, TextRole::Xs)
                    .children(self.told.clone()),
            )
    }
}

/// A beam that turns while the scene plays.
struct Playing {
    playing: bool,
    turn: f32,
}

impl Render for Playing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut objects = harbor();
        objects.push(beam(self.turn));
        let page = cx.entity();
        let (icon, words) = if self.playing {
            (icons::PAUSE, "Pause")
        } else {
            (icons::PLAY, "Play")
        };
        SceneCanvas::new("playing", objects)
            .default_camera(harbor_camera())
            .playing(self.playing)
            .on_frame(move |elapsed, _, cx| {
                let seconds = elapsed.as_secs_f32();
                page.update(cx, |this, cx| {
                    this.turn = (this.turn + seconds * 90.0) % 360.0;
                    cx.notify();
                });
            })
            .child(ViewportOverlay::new("play", ViewportPlacement::Top).bar().child(
                IconButton::new("play", icon, words).on_click(cx.listener(|this, _, _, cx| {
                    this.playing = !this.playing;
                    cx.notify();
                })),
            ))
    }
}

/// The canvas's own ground, for what stands over a viewport with nothing in it.
fn ground(window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    div().relative().size_full().bg(t.color("canvas"))
}

fn at(x: f32, y: f32) -> Point<gpui::Pixels> {
    point(px(x), px(y))
}

fn tools(canvas: SceneCanvas) -> SceneCanvas {
    canvas.child(
        ViewportOverlay::new("tools", ViewportPlacement::TopLeft)
            .bar()
            .child(TransformTools::new("tools")),
    )
}

pub fn stories() -> Vec<Story> {
    let mut all = canvases();
    all.extend(parts());
    all
}

fn canvases() -> Vec<Story> {
    vec![
        Story::new("Scene canvas", "harbor", ROOM, |_, cx| {
            harbor_page(cx, None, |canvas| canvas)
        })
        .act("picked", |s| s.press_at(at(500.0, 250.0), 1))
        .act("turned", |s| s.drag(at(300.0, 500.0), at(420.0, 460.0)))
        .act("zoomed", |s| {
            s.scroll(at(420.0, 300.0), at(0.0, 400.0), Modifiers::default())
        })
        .act("by key", |s| {
            s.activate();
            s.keys("tab right right");
        })
        .act("framed", |s| {
            s.activate();
            s.keys("tab left f");
        }),
        Story::new("Scene canvas", "empty", ROOM, |_, cx| {
            cx.new(|_| Harbor {
                objects: Vec::new(),
                selected: None,
                dress: |canvas| canvas,
            })
            .into()
        }),
        Story::new("Scene canvas", "no grid", ROOM, |_, cx| {
            harbor_page(cx, None, |canvas| canvas.grid(false))
        })
        .light_only(),
        Story::new("Scene canvas", "shapes", (1080.0, 480.0), |_, cx| {
            cx.new(|_| Harbor {
                objects: shapes(),
                selected: None,
                dress: |canvas| canvas.default_camera(SceneCamera::new([0.0, 6.0, 12.0], [0.0, 0.5, 0.0])),
            })
            .into()
        })
        .light_only(),
        Story::new("Scene canvas", "selected", ROOM, |_, cx| {
            harbor_page(cx, Some("lighthouse"), |canvas| canvas)
        })
        .act("handle hover", |s| s.move_to(at(628.0, 344.0)))
        .act("handle dragged", |s| {
            s.drag_and_hold(at(628.0, 344.0), at(708.0, 372.0))
        })
        .act("dropped", |s| {
            s.activate();
            s.keys("tab escape");
        })
        .act("middle dragged", |s| {
            s.drag_and_hold(at(566.0, 327.0), at(500.0, 260.0))
        }),
        Story::new("Scene canvas", "scaling", ROOM, |_, cx| {
            harbor_page(cx, Some("trawler"), |canvas| canvas.default_tool(SceneTool::Scale))
        })
        .light_only()
        .act("plane dragged", |s| s.drag_and_hold(at(461.0, 245.0), at(480.0, 225.0))),
        Story::new("Scene canvas", "top view", ROOM, |_, cx| {
            harbor_page(cx, Some("trawler"), |canvas| {
                canvas
                    .default_view(SceneView::Top)
                    .default_tool(SceneTool::Rotate)
                    .child(ViewportOverlay::new("axes", ViewportPlacement::TopRight).child(AxisGizmo::new("axes")))
            })
        })
        .act("from the front", |s| s.click("Front"))
        .act("turned away", |s| s.drag(at(300.0, 500.0), at(360.0, 460.0))),
        Story::new("Scene canvas", "snapping", ROOM, |_, cx| {
            harbor_page(cx, Some("buoy-red"), |canvas| {
                tools(canvas.snap(true).snap_steps(SceneSnap {
                    move_by: 1.0,
                    rotate_by: 45.0,
                    scale_by: 0.25,
                }))
            })
        })
        .light_only()
        .act("rotate tool", |s| {
            s.activate();
            s.keys("tab e");
        }),
        Story::new("Scene canvas", "editor", (1080.0, 600.0), |_, cx| {
            cx.new(|_| Editor {
                objects: harbor(),
                selected: Some("lighthouse".into()),
                snap: false,
                handle: SceneHandle::default(),
                told: Vec::new(),
            })
            .into()
        })
        .act("used", |s| {
            s.activate();
            s.click("World");
            s.click("Rotate");
            s.click("Top");
            s.press_at(at(400.0, 500.0), 1);
            s.keys("right w enter");
        })
        .act("moved", |s| s.drag(at(636.0, 343.0), at(716.0, 371.0)))
        .act("framed", |s| s.click("Frame selection")),
        Story::new("Scene canvas", "playing", ROOM, |_, cx| {
            cx.new(|_| Playing {
                playing: false,
                turn: 0.0,
            })
            .into()
        })
        .light_only()
        .act("half a second on", |s| {
            s.click("Play");
            s.advance(Duration::from_millis(500));
        }),
        Story::new("Scene canvas", "loading", ROOM, |_, cx| {
            harbor_page(cx, None, |canvas| canvas.status(SceneStatus::Loading))
        })
        .light_only(),
        Story::new("Scene canvas", "failed", ROOM, |_, cx| {
            harbor_page(cx, None, |canvas| {
                tools(canvas.status(SceneStatus::failed(|_, _, _| {})))
            })
        }),
    ]
}

fn parts() -> Vec<Story> {
    vec![
        Story::new("Viewport overlay", "placements", (640.0, 400.0), |_, cx| {
            still(cx, |window, cx| {
                ground(window, cx).children(ViewportPlacement::ALL.map(|placement| {
                    ViewportOverlay::new(placement.name(), placement)
                        .child(Badge::new(placement.name(), placement.name()).variant(BadgeVariant::Secondary))
                }))
            })
        }),
        Story::new("Viewport overlay", "bars", (640.0, 400.0), |_, cx| {
            let badge = |name: &'static str| Badge::new(name, name).variant(BadgeVariant::Secondary);
            still(cx, move |window, cx| {
                ground(window, cx)
                    .child(
                        ViewportOverlay::new("left", ViewportPlacement::Left)
                            .bar()
                            .label("Layers")
                            .children(["Ground", "Props"].map(badge)),
                    )
                    .child(
                        ViewportOverlay::new("bottom", ViewportPlacement::Bottom)
                            .bar()
                            .vertical(true)
                            .label("Layers")
                            .children(["Lights", "Cameras"].map(badge)),
                    )
                    .child(
                        ViewportOverlay::new("top", ViewportPlacement::Top)
                            .bar()
                            .child(TransformTools::new("tools"))
                            .child(TransformSpace::new("space")),
                    )
            })
        }),
        Story::new("Axis gizmo", "views", (560.0, 160.0), |_, cx| {
            still(cx, |_, _| {
                row().gap(px(24.0)).items_start().children(
                    [
                        SceneView::Persp,
                        SceneView::Top,
                        SceneView::Front,
                        SceneView::Back,
                        SceneView::Right,
                    ]
                    .map(|view| AxisGizmo::new(view.name()).default_view(view)),
                )
            })
        }),
        Story::new("Axis gizmo", "turned", (360.0, 160.0), |_, cx| {
            still(cx, |_, _| {
                row()
                    .gap(px(24.0))
                    .items_start()
                    .child(AxisGizmo::new("quarter").orientation([0.0, 0.3827, 0.0, 0.9239]))
                    .child(AxisGizmo::new("tilted").orientation([-0.2391, 0.3696, 0.099, 0.8924]))
                    .child(AxisGizmo::new("small").size(ControlSize::Sm).hide_label())
            })
        })
        .light_only(),
        Story::new("Axis gizmo", "one", (160.0, 160.0), |_, cx| {
            still(cx, |_, _| AxisGizmo::new("one"))
        })
        .light_only()
        .act("hover", |s| s.hover("Left"))
        .act("top by key", |s| {
            s.activate();
            s.keys("tab tab tab tab");
        })
        .act("pressed", |s| s.click("Right")),
        Story::new("Transform tools", "all", (240.0, 240.0), |_, cx| {
            still(cx, |_, _| TransformTools::new("tools"))
        })
        .act("hover", |s| {
            s.hover("Rotate");
            s.advance(Duration::from_secs(1));
        })
        .act("by key", |s| {
            s.activate();
            s.keys("tab down down");
        })
        .act("picked", |s| {
            s.activate();
            s.keys("tab up up enter");
        }),
        Story::new("Transform tools", "sizes", (480.0, 260.0), |_, cx| {
            still(cx, |_, _| {
                row()
                    .gap(px(24.0))
                    .items_start()
                    .child(TransformTools::new("sm"))
                    .child(TransformTools::new("md").size(ControlSize::Md))
                    .child(
                        TransformTools::new("fewer")
                            .tools([SceneTool::Move, SceneTool::Rotate, SceneTool::Scale])
                            .default_value(SceneTool::Rotate)
                            .vertical(false),
                    )
            })
        })
        .light_only(),
        Story::new("Transform tools", "phone", (390.0, 300.0), |_, cx| {
            still(cx, |_, _| {
                row()
                    .gap(px(24.0))
                    .items_start()
                    .child(TransformTools::new("tools"))
                    .child(TransformSpace::new("space"))
            })
        })
        .phone()
        .light_only(),
        Story::new("Transform space", "both", (400.0, 120.0), |_, cx| {
            still(cx, |_, _| {
                row()
                    .gap(px(24.0))
                    .child(TransformSpace::new("world"))
                    .child(TransformSpace::new("local").default_value(TransformSpaceValue::Local))
                    .child(TransformSpace::new("md").size(ControlSize::Md))
            })
        })
        .act("focus", |s| {
            s.activate();
            s.keys("tab");
        })
        .act("switched", |s| {
            s.activate();
            s.keys("tab space");
        }),
    ]
}
