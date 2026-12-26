//! ANSI text (sokkel-ui `AnsiText`): the output of a program, with the colors that its escapes set.

use gpui::{App, ElementId, Hsla, Role, SharedString, Window, div, prelude::*, px, rgb};

use super::chat::rich_text::{Face, RichText, Wash};
use crate::ansi::{AnsiColor, AnsiStyle, parse_ansi};
use crate::{TextRole, Tokens, tokens};

/// Program output with its colors. The sixteen basic colors are the text colors of the theme, so they are readable on
/// the page's background in light and dark. The palette of 256 colors and 24-bit color stay as they are.
///
/// The user can select the text. A screen reader reads it without its escapes. For output of many lines, use
/// [`crate::LogView`].
#[derive(IntoElement)]
pub struct AnsiText {
    id: ElementId,
    text: SharedString,
    start: AnsiStyle,
    block: bool,
    wrap: bool,
}

impl AnsiText {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            start: AnsiStyle::default(),
            block: false,
            wrap: false,
        }
    }

    /// The style at the start of the text, for output that arrives in pieces. Use the end style that [`parse_ansi`]
    /// gives for the piece before.
    pub fn start(mut self, style: AnsiStyle) -> Self {
        self.start = style;
        self
    }

    /// A block of its own in the code face. It keeps its spaces and lines, and long lines scroll sideways.
    pub fn block(mut self) -> Self {
        self.block = true;
        self
    }

    /// Wraps the long lines of a block. They then do not scroll.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
}

/// The ink each of the sixteen is drawn in. A bright one shares its plain one's but for black,
/// white, green, blue and magenta, which take a neighbor's so the two stay apart.
const SIXTEEN: [&str; 16] = [
    "faint",
    "status-failed-ink",
    "kind-green-ink",
    "status-completed-with-errors-ink",
    "kind-blue-ink",
    "kind-violet-ink",
    "kind-teal-ink",
    "foreground",
    "muted-foreground",
    "status-failed-ink",
    "kind-jade-ink",
    "status-completed-with-errors-ink",
    "code-function",
    "kind-pink-ink",
    "kind-teal-ink",
    "foreground",
];

const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn color(color: AnsiColor, t: &Tokens) -> Hsla {
    let plain = |r: u8, g: u8, b: u8| rgb(u32::from_be_bytes([0, r, g, b])).into();
    match color {
        AnsiColor::Rgb(r, g, b) => plain(r, g, b),
        AnsiColor::Index(at @ ..16) => t.color(SIXTEEN[at as usize]),
        AnsiColor::Index(at @ 16..232) => {
            let at = at as usize - 16;
            plain(CUBE[at / 36], CUBE[at / 6 % 6], CUBE[at % 6])
        }
        AnsiColor::Index(at) => {
            let gray = 8 + (at - 232) * 10;
            plain(gray, gray, gray)
        }
    }
}

/// How much of a ground's color washes the page's: the words over it stay legible.
const GROUND: f32 = 0.32;
const DIM: f32 = 0.65;

impl RenderOnce for AnsiText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let plain = t.color("foreground");
        let mut spec = t.role(TextRole::Body);
        if self.block {
            spec.size *= t.mono_scale(spec.size);
        }
        let family = |bold: bool| match (self.block, bold) {
            (true, true) => t.mono(600.0),
            (true, false) => t.mono(400.0),
            (false, true) => t.sans(600.0),
            (false, false) => t.sans(spec.weight),
        };
        let mut text = RichText::new((self.id.clone(), "text"), spec).role(Role::Label);
        for run in parse_ansi(&self.text, self.start).runs {
            let style = run.style;
            let ink = style.color.map(|ink| color(ink, &t));
            let ground = style.ground.map(|ground| color(ground, &t));
            let (ink, ground) = match style.inverse {
                true => (ground.unwrap_or(t.color("background")), Some(ink.unwrap_or(plain))),
                false => (ink.unwrap_or(plain), ground.map(|ground| ground.opacity(GROUND))),
            };
            let fade = if style.dim { DIM } else { 1.0 };
            let ink = ink.opacity(fade);
            let mut face = Face::new(family(style.bold), ink);
            face.italic = style.italic;
            face.underline = style.underline.then_some(ink);
            face.strike = style.strike;
            let range = text.push(&run.text, &face);
            if let Some(ground) = ground {
                text.wash(Wash {
                    range,
                    color: ground.opacity(fade),
                    radius: px(0.0),
                    past: 0.0,
                    scale: 1.0,
                });
            }
        }
        if !self.block || self.wrap {
            return div().id(self.id).min_w_0().child(text).into_any_element();
        }
        div()
            .id(self.id)
            .w_full()
            .min_w_0()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .child(text.no_wrap())
            .into_any_element()
    }
}
