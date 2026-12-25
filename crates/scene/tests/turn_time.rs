//! What turning the camera round a chosen object costs a window of 1200 x 800 at two pixels a point,
//! gpui's upload of the picture included: `cargo test -p sokkel-gpui-scene --release --test turn_time`.
//! It measures and checks nothing. Without a test harness, as gpui wants the main thread.

use std::time::Instant;

use gpui::{Context, IntoElement, Modifiers, Render, SharedString, Window, point, prelude::*, px};
use sokkel_gpui::Appearance;
use sokkel_gpui_scene::{SceneCanvas, SceneObject, SceneShape, SceneTool, ShapeKind};
use sokkel_gpui_testkit::Stage;

const TURNS: usize = 60;

struct Page;

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shape = SceneShape::new(ShapeKind::Box).color("#2563eb");
        SceneCanvas::new("canvas", [SceneObject::new("crate", "Crate", shape)])
            .selected(SharedString::from("crate"))
            .tool(SceneTool::Move)
    }
}

fn main() {
    let mut stage = Stage::new((1200.0, 800.0), false, Appearance::default(), |_, cx| {
        cx.new(|_| Page).into()
    });
    let middle = point(px(600.0), px(400.0));
    let mut each = |by: f32| {
        let began = Instant::now();
        for turn in 0..TURNS {
            let by = if turn % 2 == 0 { by } else { -by };
            stage.scroll(middle, point(px(0.0), px(by)), Modifiers::default());
        }
        began.elapsed().as_secs_f64() * 1000.0 / TURNS as f64
    };
    let (still, turned) = (each(0.0), each(40.0));
    println!("{still:.2} ms with the picture kept, {turned:.2} ms with a new one");
}
