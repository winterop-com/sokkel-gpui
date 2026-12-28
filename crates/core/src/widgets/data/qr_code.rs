//! QR code (sokkel-design `parts/qr-code`): a text for the camera of a phone, such as the setup of an authenticator app.

use std::rc::Rc;

use gpui::{App, Bounds, ElementId, Role, SharedString, Window, canvas, div, fill, point, prelude::*, px, size};
use qrcodegen::{QrCode as Encoded, QrCodeEcc};

use crate::{PaintExt, TextExt, TextRole, Tokens, col, probe, tokens, word};

/// The light modules around a code. A scanner needs them to find it.
const QUIET: i32 = 4;

/// The smallest module. A camera does not read a smaller one on a screen.
const LEAST: f32 = 2.0;

/// How much of a code can be dirty or covered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QrLevel {
    /// About 7%.
    Low,
    /// About 15%.
    #[default]
    Medium,
    /// About 25%.
    Quartile,
    /// About 30%.
    High,
}

impl QrLevel {
    fn ecc(self) -> QrCodeEcc {
        match self {
            Self::Low => QrCodeEcc::Low,
            Self::Medium => QrCodeEcc::Medium,
            Self::Quartile => QrCodeEcc::Quartile,
            Self::High => QrCodeEcc::High,
        }
    }
}

/// A text as a QR code. The part makes the code itself and sends the text nowhere, so the text can be a secret. The
/// code is dark on light in each theme, because many scanners do not read a light code on a dark ground.
///
/// A text that is too long for the size shows a sentence in place of the code. For a person who cannot scan, show the
/// same key below it with [`CodeReadout`](crate::CodeReadout).
#[derive(IntoElement)]
pub struct QrCode {
    id: ElementId,
    label: SharedString,
    value: SharedString,
    note: Option<SharedString>,
    level: QrLevel,
    size: f32,
}

impl QrCode {
    /// `label` tells a screen reader what the code is for. Do not put `value` in it.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.into(),
            note: None,
            level: QrLevel::default(),
            size: 200.0,
        }
    }

    /// A line below the code: what to do with it. It is not there when the text is too long for a code.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }

    /// The code uses a higher level when that makes it no larger.
    pub fn level(mut self, level: QrLevel) -> Self {
        self.level = level;
        self
    }

    /// The side of the light square. The square is smaller where its container is narrower.
    pub fn size(mut self, side: f32) -> Self {
        self.size = side;
        self
    }
}

/// The side of a module: a whole number of pixels, with the quiet modules in `side` too.
fn module(side: f32, modules: i32) -> f32 {
    (side / (modules + 2 * QUIET) as f32).floor()
}

/// The dark modules of a code, as runs along its rows: the row, the first module and the one after the last.
fn runs(code: &Encoded) -> Vec<(i32, i32, i32)> {
    let mut runs = Vec::new();
    for y in 0..code.size() {
        let mut x = 0;
        while x < code.size() {
            let from = x;
            while code.get_module(x, y) {
                x += 1;
            }
            if x > from {
                runs.push((y, from, x));
            }
            x += 1;
        }
    }
    runs
}

/// The modules on a side and the dark runs, kept while the text and the level stay.
type Drawn = Option<(i32, Rc<[(i32, i32, i32)]>)>;

fn encoded(value: &str, level: QrLevel) -> Drawn {
    let code = Encoded::encode_text(value, level.ecc()).ok()?;
    Some((code.size(), runs(&code).into()))
}

fn square(side: f32, t: &Tokens) -> gpui::Div {
    div()
        .relative()
        .w(px(side))
        .max_w_full()
        .aspect_square()
        .rounded(t.radius("md"))
}

impl RenderOnce for QrCode {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |piece: &str| t.paint(&format!("qr-code.base.rest.{piece}"));
        let kept = window.use_keyed_state((self.id.clone(), "code"), cx, |_, _| {
            None::<(SharedString, QrLevel, Drawn)>
        });
        let known = kept.read(cx).as_ref();
        let known = known.filter(|(value, level, _)| *value == self.value && *level == self.level);
        let drawn = match known {
            Some((_, _, drawn)) => drawn.clone(),
            None => {
                let drawn = encoded(&self.value, self.level);
                let keep = Some((self.value.clone(), self.level, drawn.clone()));
                kept.update(cx, |kept, _| *kept = keep);
                drawn
            }
        };
        let drawn = drawn.filter(|(modules, _)| module(self.size, *modules) >= LEAST);
        let side = f32::from(t.px(self.size));
        let scans = drawn.is_some();
        let picture = match drawn {
            Some((modules, runs)) => {
                let ink = t.color("shade");
                square(side, &t).paint(paint("ground")).child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, (), window, _| {
                            // whole pixels of the screen, so that each module has the same size and a sharp edge
                            let scale = window.scale_factor();
                            let room = f32::from(bounds.size.width) * scale;
                            let step = module(room, modules).max(1.0);
                            let spare = ((room - step * modules as f32) / 2.0).floor();
                            let left = (f32::from(bounds.left()) * scale).round() + spare;
                            let top = (f32::from(bounds.top()) * scale).round() + spare;
                            for &(row, from, to) in runs.iter() {
                                let start = point(left + from as f32 * step, top + row as f32 * step);
                                let run = Bounds {
                                    origin: start.map(|at| px(at / scale)),
                                    size: size(px((to - from) as f32 * step / scale), px(step / scale)),
                                };
                                window.paint_quad(fill(run, ink));
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            }
            None => square(side, &t)
                .flex()
                .items_center()
                .justify_center()
                .p(px(16.0))
                .text_center()
                .text_role(&t, TextRole::Help)
                .paint(paint("tooLong"))
                .child(div().min_w_0().child(word(cx, "qrCode.tooLong"))),
        };
        let note = self
            .note
            .filter(|_| scans)
            .map(|words| div().text_role(&t, TextRole::Xs).paint(paint("note")).child(words));
        col()
            .items_start()
            .min_w_0()
            .gap(px(8.0))
            .child(
                picture
                    .id(self.id)
                    .role(if scans { Role::Image } else { Role::Group })
                    .aria_label(self.label.clone())
                    .child(probe(self.label)),
            )
            .children(note)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;

    const SECRET: &str = "otpauth://totp/Tidevann:ada@example.org?secret=JBSWY3DPEHPK3PXP";

    struct Page;

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            QrCode::new("setup", "Code for your authenticator app", SECRET).note("Scan it.")
        }
    }

    #[gpui::test]
    fn a_screen_reader_gets_the_label_and_never_the_text(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Page);
        cx.simulate_accessibility_activation();
        let tree = cx.update(|window, cx: &mut App| {
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        let tree = tree.expect("the tree is on");
        assert!(tree.contains("Code for your authenticator app"), "{tree}");
        assert!(!tree.contains("otpauth") && !tree.contains("JBSWY3DP"), "{tree}");
    }

    #[test]
    fn a_module_is_whole_pixels_with_four_light_ones_around() {
        // 49 modules and 8 light ones: 3 pixels each in 200
        assert_eq!(module(200.0, 49), 3.0);
        assert_eq!(module(100.0, 49), 1.0);
    }

    #[test]
    fn the_runs_are_the_dark_modules() {
        let code = Encoded::encode_text("481226", QrCodeEcc::Medium).unwrap();
        let dark: i32 = runs(&code).iter().map(|(_, from, to)| to - from).sum();
        let all = (0..code.size()).flat_map(|y| (0..code.size()).map(move |x| (x, y)));
        assert_eq!(dark as usize, all.filter(|&(x, y)| code.get_module(x, y)).count());
        assert_eq!(runs(&code)[0], (0, 0, 7));
    }

    #[test]
    fn a_text_that_no_code_holds_has_no_drawing() {
        assert!(encoded(&"x".repeat(300), QrLevel::High).is_some());
        assert!(encoded(&"x".repeat(3000), QrLevel::Low).is_none());
    }
}
