//! What a frame costs while the scene plays, in a window of 1280 x 800 at two pixels a point:
//! `cargo test -p scene-editor --release --test frame_time`. It measures and checks nothing.
//! Without a test harness, as gpui wants the main thread.

use std::time::{Duration, Instant};

use scene_editor::SceneEditor;
use tidevann_shared::shots::{NOW, stage};

const FRAMES: u32 = 60;

fn main() {
    let (mut stage, app) = stage::<SceneEditor>((1280.0, 800.0), false, false, NOW, "");
    let mut each = |passed: Duration| {
        let mut spent = Duration::ZERO;
        for _ in 0..FRAMES {
            stage.update(|window, cx| {
                app.update(cx, |app, cx| {
                    // a scene that does not play is left as it is
                    app.play_on(passed, cx);
                    cx.notify();
                });
                let began = Instant::now();
                window.draw(cx).clear(cx);
                spent += began.elapsed();
            });
        }
        stage.update(|_, cx| app.update(cx, |app, cx| app.play(cx)));
        spent.as_secs_f64() * 1000.0 / f64::from(FRAMES)
    };
    let (still, playing) = (each(Duration::ZERO), each(Duration::from_millis(16)));
    println!("{still:.2} ms with the scene still, {playing:.2} ms while it plays");
}
