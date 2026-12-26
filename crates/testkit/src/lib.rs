//! Draws a view without a window, presses and hovers it by name, and compares the picture with a
//! saved one. It needs a GPU (Metal on macOS, wgpu on Linux) but no screen.

mod held;

mod png;
mod vector;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub use held::{Held, Test, run, stage};
pub use vector::{TownStreet, VectorFeature, town_streets, town_tile, vector_tile};

use gpui::{
    AnyView, AnyWindowHandle, App, AssetSource, Bounds, ExternalPaths, FileDropEvent, HeadlessAppContext, KeyDownEvent,
    KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput,
    PlatformTextSystem, Point, ScrollDelta, ScrollEvent, TouchEvent, TouchPhase, Window, point, px, size,
};
use gpui_base::ScrollbarMotion;
pub use image::RgbaImage;
use sokkel_gpui::{Appearance, Day, Heard, Motion, Probe, Zone};

thread_local! {
    static TEXT: Arc<dyn PlatformTextSystem> = gpui_platform::current_platform(true).text_system();
}

/// The day every stage takes for today: Thursday, December 3, 2026.
pub const TODAY: Day = Day(20_790);

/// One view in a window of its own that no screen shows, drawn at two pixels a point.
pub struct Stage {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    at: Point<Pixels>,
}

impl Stage {
    /// A window `width` by `height` showing what `build` returns, in `appearance` with motion off,
    /// drawn as a phone does or as a desktop does.
    pub fn new(
        size: (f32, f32),
        phone: bool,
        appearance: Appearance,
        build: impl FnOnce(&mut Window, &mut App) -> AnyView,
    ) -> Self {
        Self::with_assets(sokkel_gpui::Assets::new(), size, phone, appearance, build)
    }

    /// The same, with the pictures an app carries.
    pub fn with_assets(
        assets: impl AssetSource,
        (width, height): (f32, f32),
        phone: bool,
        appearance: Appearance,
        build: impl FnOnce(&mut Window, &mut App) -> AnyView,
    ) -> Self {
        let text = TEXT.with(Arc::clone);
        let assets = Arc::new(assets);
        let mut cx = HeadlessAppContext::with_platform(text, assets, gpui_platform::current_headless_renderer);
        cx.update(|cx| {
            sokkel_gpui::init(cx);
            // a scrollbar goes by the machine's own clock: once shown it stays, however slow the test
            let base = gpui_base::Theme::global_mut(cx);
            let motion = ScrollbarMotion::default().with_idle(Duration::from_secs(86_400));
            base.scrollbar = base.scrollbar.clone().with_motion(motion);
            sokkel_gpui::set_appearance(
                Appearance {
                    motion: Motion::Off,
                    ..appearance
                },
                cx,
            );
            sokkel_gpui::set_phone(Some(phone), cx);
            // pictures are the same on every day and every machine
            sokkel_gpui::set_zone(Zone::utc(), cx);
            sokkel_gpui::set_today(Some(TODAY), cx);
            cx.set_global(Probe::default());
            cx.set_global(Heard::default());
        });
        let window = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                let view = build(window, cx);
                sokkel_gpui::root(view, window, cx)
            })
            .expect("a window opens");
        let mut stage = Self {
            cx,
            window: window.into(),
            at: point(px(-1.0), px(-1.0)),
        };
        stage.settle();
        stage
    }

    /// Makes the window the active one: focus and blur are told there only, and a focused input
    /// shows its caret.
    pub fn activate(&mut self) {
        self.update(|window, _| window.activate_window());
    }

    /// Goes on in the window a part opened last. When that closes, the stage is back in the first.
    #[track_caller]
    pub fn other_window(&mut self) {
        let windows = self.cx.update(|cx| cx.windows());
        let other = windows.into_iter().rfind(|window| *window != self.window);
        self.window = other.expect("a part opened a window");
        self.settle();
    }

    /// Runs what is waiting and draws until nothing changes, in the first window where this one closes.
    pub fn settle(&mut self) {
        let mut drawn = 0;
        loop {
            self.cx.run_until_parked();
            let windows = self.cx.update(|cx| cx.windows());
            let Some(first) = windows.first() else { break };
            let closed = !windows.contains(&self.window);
            if closed {
                self.window = *first;
            }
            // closed by the last drawing, what it named is gone and the first window's is not known yet
            if drawn >= 3 && !closed {
                break;
            }
            self.cx.update(|cx| cx.set_global(Probe::default()));
            self.cx
                .update_window(self.window, |_, window, cx| window.draw(cx).clear(cx))
                .expect("the window is open");
            drawn += 1;
        }
    }

    /// Runs what is waiting and draws nothing, for a test that times the drawing itself.
    pub fn run_waiting(&mut self) {
        self.cx.run_until_parked();
    }

    /// Lets time pass, as a tooltip's delay needs.
    pub fn advance(&mut self, time: Duration) {
        self.cx.advance_clock(time);
        self.settle();
    }

    pub fn update<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let out = self
            .cx
            .update_window(self.window, |_, window, cx| f(window, cx))
            .expect("the window is open");
        self.settle();
        out
    }

    /// What a screen reader was told since this was last asked.
    pub fn heard(&mut self) -> Vec<String> {
        self.cx
            .update(|cx| std::mem::take(&mut cx.global_mut::<Heard>().0))
            .into_iter()
            .map(String::from)
            .collect()
    }

    /// Every named part drawn now, in the order drawn.
    pub fn names(&mut self) -> Vec<(String, Bounds<Pixels>)> {
        self.cx.update(|cx| {
            cx.global::<Probe>()
                .0
                .iter()
                .map(|(name, at)| (name.to_string(), *at))
                .collect()
        })
    }

    /// Where the part named `name` is.
    #[track_caller]
    pub fn find(&mut self, name: &str) -> Bounds<Pixels> {
        let names = self.names();
        match names.iter().find(|(n, _)| n == name) {
            Some((_, bounds)) => *bounds,
            None => panic!(
                "no part named `{name}` among {:?}",
                names.iter().map(|(n, _)| n).collect::<Vec<_>>()
            ),
        }
    }

    pub fn has(&mut self, name: &str) -> bool {
        self.names().iter().any(|(n, _)| n == name)
    }

    /// A key down and up again: a button acts on the up.
    fn stroke(&mut self, keystroke: Keystroke) {
        self.update(|window, cx| {
            window.dispatch_keystroke(keystroke.clone(), cx);
        });
        self.send(PlatformInput::KeyUp(KeyUpEvent { keystroke }));
    }

    fn send(&mut self, input: PlatformInput) {
        self.update(|window, cx| {
            window.dispatch_event(input, cx);
        });
    }

    pub fn move_to(&mut self, at: Point<Pixels>) {
        self.at = at;
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position: at,
            ..Default::default()
        }));
    }

    #[track_caller]
    pub fn hover(&mut self, name: &str) {
        let at = self.find(name).center();
        self.move_to(at);
    }

    pub fn press_at(&mut self, at: Point<Pixels>, count: usize) {
        self.press(at, MouseButton::Left, Modifiers::default(), count);
    }

    /// A press at a point with keys held.
    pub fn press_with(&mut self, at: Point<Pixels>, held: Modifiers) {
        self.press(at, MouseButton::Left, held, 1);
    }

    fn press(&mut self, at: Point<Pixels>, button: MouseButton, modifiers: Modifiers, click_count: usize) {
        self.move_to(at);
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position: at,
            modifiers,
            click_count,
            ..Default::default()
        }));
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position: at,
            modifiers,
            click_count,
        }));
    }

    #[track_caller]
    pub fn click(&mut self, name: &str) {
        self.click_with(name, Modifiers::default());
    }

    /// A press with keys held.
    #[track_caller]
    pub fn click_with(&mut self, name: &str, held: Modifiers) {
        let at = self.find(name).center();
        self.press(at, MouseButton::Left, held, 1);
    }

    /// A finger's tap, as a touch screen sends it.
    #[track_caller]
    pub fn tap(&mut self, name: &str) {
        let position = self.find(name).center();
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            self.send(PlatformInput::Touch(TouchEvent {
                phase,
                position,
                ..Default::default()
            }));
        }
    }

    /// A press with the right button.
    #[track_caller]
    pub fn click_right(&mut self, name: &str) {
        let at = self.find(name).center();
        self.press(at, MouseButton::Right, Modifiers::default(), 1);
    }

    /// Presses at the first point, moves to the second and lets go there.
    pub fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.drag_with(from, to, Modifiers::default());
    }

    /// A drag with keys held.
    pub fn drag_with(&mut self, from: Point<Pixels>, to: Point<Pixels>, held: Modifiers) {
        self.pull(from, to, held);
        self.release(held);
    }

    /// A drag still held at its end.
    pub fn drag_and_hold(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.pull(from, to, Modifiers::default());
    }

    /// Goes on with a drag still held.
    pub fn carry_to(&mut self, at: Point<Pixels>) {
        self.carry(at, Modifiers::default());
    }

    /// Lets go of what is dragged, where the pointer is.
    pub fn let_go(&mut self) {
        self.release(Modifiers::default());
    }

    fn pull(&mut self, from: Point<Pixels>, to: Point<Pixels>, modifiers: Modifiers) {
        self.move_to(from);
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: from,
            modifiers,
            click_count: 1,
            ..Default::default()
        }));
        // the first step is short, as a hand's is: a thing is held by where the pointer is then
        for share in [0.02, 0.25, 0.5, 0.75, 1.0] {
            let at = point(from.x + (to.x - from.x) * share, from.y + (to.y - from.y) * share);
            self.carry(at, modifiers);
        }
    }

    fn carry(&mut self, at: Point<Pixels>, modifiers: Modifiers) {
        self.at = at;
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position: at,
            pressed_button: Some(MouseButton::Left),
            modifiers,
        }));
    }

    fn release(&mut self, modifiers: Modifiers) {
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: self.at,
            modifiers,
            click_count: 1,
        }));
    }

    /// Files dragged in from another program and held over `at`.
    pub fn hold_files(&mut self, paths: &[&str], at: Point<Pixels>) {
        let paths = ExternalPaths(paths.iter().map(std::path::PathBuf::from).collect());
        self.send(PlatformInput::FileDrop(FileDropEvent::Entered { position: at, paths }));
        self.send(PlatformInput::FileDrop(FileDropEvent::Pending { position: at }));
        self.at = at;
    }

    /// Lets the files held go where they are.
    pub fn drop_files(&mut self) {
        let position = self.at;
        self.send(PlatformInput::FileDrop(FileDropEvent::Submit { position }));
    }

    pub fn scroll(&mut self, at: Point<Pixels>, by: Point<Pixels>, modifiers: Modifiers) {
        self.move_to(at);
        self.send(PlatformInput::Scroll(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(by),
            modifiers,
            ..Default::default()
        }));
    }

    /// Keys as gpui writes them, a space between: `"tab"`, `"cmd-k"`, `"down down enter"`.
    pub fn keys(&mut self, keys: &'static str) {
        for key in keys.split_whitespace() {
            let keystroke = Keystroke::parse(key)
                .ok()
                .unwrap_or_else(|| panic!("not a keystroke: {key}"));
            self.stroke(keystroke);
        }
    }

    /// A key pressed and held until it has come `again` times more.
    pub fn hold_key(&mut self, key: &'static str, again: usize) {
        let keystroke = Keystroke::parse(key)
            .ok()
            .unwrap_or_else(|| panic!("not a keystroke: {key}"));
        for nth in 0..=again {
            self.send(PlatformInput::KeyDown(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: nth > 0,
                prefer_character_input: false,
            }));
        }
        self.send(PlatformInput::KeyUp(KeyUpEvent { keystroke }));
    }

    /// Text typed into whatever has the focus.
    pub fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            let key = if ch == ' ' { "space".to_owned() } else { ch.to_string() };
            let keystroke = Keystroke {
                key,
                key_char: Some(ch.to_string()),
                ..Default::default()
            };
            self.stroke(keystroke);
        }
    }

    pub fn image(&mut self) -> RgbaImage {
        self.settle();
        self.cx.capture_screenshot(self.window).expect("the window draws")
    }
}

/// How a picture differs from its saved one.
#[derive(Debug)]
pub enum Difference {
    Missing,
    Size {
        saved: (u32, u32),
        drawn: (u32, u32),
    },
    /// The share of pixels that differ, 0 to 1.
    Pixels(f64),
}

/// Compares `image` with the PNG at `path`. A difference leaves `.new.png` and `.diff.png` beside
/// it; with `UPDATE_SNAPSHOTS=1` the saved picture is replaced instead.
pub fn compare(path: &Path, image: &RgbaImage) -> Result<(), Difference> {
    let new = path.with_extension("new.png");
    let diff = path.with_extension("diff.png");
    std::fs::remove_file(&new).ok();
    std::fs::remove_file(&diff).ok();
    let difference = match image::open(path) {
        Err(_) => Difference::Missing,
        Ok(saved) => {
            let saved = saved.into_rgba8();
            if saved == *image {
                return Ok(());
            }
            if saved.dimensions() != image.dimensions() {
                Difference::Size {
                    saved: saved.dimensions(),
                    drawn: image.dimensions(),
                }
            } else {
                let mut marked = RgbaImage::new(image.width(), image.height());
                let mut count = 0u64;
                for (x, y, drawn) in image.enumerate_pixels() {
                    let was = saved.get_pixel(x, y);
                    let far = drawn.0.iter().zip(was.0).any(|(a, b)| a.abs_diff(b) > 12);
                    let pale = |v: u8| 200 + v / 5;
                    marked.put_pixel(
                        x,
                        y,
                        if far {
                            count += 1;
                            image::Rgba([220, 0, 60, 255])
                        } else {
                            image::Rgba([pale(drawn[0]), pale(drawn[1]), pale(drawn[2]), 255])
                        },
                    );
                }
                let share = count as f64 / (image.width() as f64 * image.height() as f64);
                // a few stray pixels are the rasterizer's, not a change
                if count <= 6 {
                    return Ok(());
                }
                if std::env::var_os("UPDATE_SNAPSHOTS").is_none() {
                    marked.save(&diff).ok();
                }
                Difference::Pixels(share)
            }
        }
    };
    std::fs::create_dir_all(path.parent().expect("a snapshot has a folder")).ok();
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        png::save(image, path).expect("the snapshot is written");
        return Ok(());
    }
    image.save(&new).ok();
    Err(difference)
}
