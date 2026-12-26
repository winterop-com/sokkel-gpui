//! Words with different fonts and colors in one text that wraps. The text can contain code, a light tint behind words,
//! and links that work with a press and the keyboard. The user can select all of it together with the texts around it.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnimationExt as _, AnyElement, App, AvailableSpace, Bounds, ClickEvent, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, LayoutId, LineLayout, Pixels, Role, SharedString, StrikethroughStyle,
    StyledText, Subscription, TextAlign, TextLayout, TextRun, TextStyleRefinement, UnderlineStyle, WhiteSpace, Window,
    div, fill, point, prelude::*, px, size,
};
use gpui_base::{TextSelectionHandle, TextSelectionRegistration, TextSelectionRun};

use super::formula::Formula;
use super::page_text;
use crate::{Icon, Outline, TextSpec, Tokens, Tooltip, focus, focus_outline, one_line, probe, ring, tokens};

/// A space no line breaks at, which holds the room beside a chip's words.
const PAD: &str = "\u{a0}";
/// How wide it is in the reading face, in ems.
pub(super) const PAD_WIDTH: f32 = 0.236;

/// A face's box over and under its baseline, in ems; the reading and the code face share it.
const ASCENT: f32 = 1.025;
const DESCENT: f32 = 0.275;

/// The face whose space is only so many ems wide.
const FINE_FACE: &str = "Sokkel Mo04 400";
const FINE: f32 = 0.0375;

/// How one stretch of words is set.
#[derive(Clone)]
pub(crate) struct Face {
    pub family: SharedString,
    pub ink: Hsla,
    pub italic: bool,
    /// The line under the words, in the ink it is drawn in.
    pub underline: Option<Hsla>,
    pub strike: bool,
}

impl Face {
    pub fn new(family: SharedString, ink: Hsla) -> Self {
        Self {
            family,
            ink,
            italic: false,
            underline: None,
            strike: false,
        }
    }
}

/// A ground under some words: its color, its corners, how far it reaches past them, and how tall
/// its face stands beside the text's.
#[derive(Clone)]
pub(crate) struct Wash {
    pub range: Range<usize>,
    pub color: Hsla,
    pub radius: Pixels,
    pub past: f32,
    pub scale: f32,
}

pub(crate) type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Words that answer a press.
#[derive(Clone)]
pub(crate) struct RichLink {
    pub range: Range<usize>,
    pub name: SharedString,
    pub role: Role,
    /// None for words that only have a tooltip.
    pub press: Option<Press>,
    pub tooltip: Option<SharedString>,
    /// Underlined in this ink while the pointer is on it.
    pub hover_line: Option<Hsla>,
    /// Told where the words stand, for a link elsewhere to come back to.
    pub placed: Option<Rc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App)>>,
}

/// What is drawn over room held among the words, in a size of its own.
#[derive(Clone)]
pub(crate) enum Aside {
    /// An icon so large, before the words after it.
    Icon(Icon, f32, Hsla),
    /// An icon so large at the end of its room, on the baseline as a letter stands.
    Mark(Icon, f32, Hsla),
    /// Words in the plain face at this size.
    Words(SharedString, f32, Hsla),
}

#[derive(Clone)]
pub(crate) struct RichText {
    id: ElementId,
    text: String,
    /// Where room is held, beside a chip or for a formula, in bytes, and the words it stands for.
    rooms: Vec<(Range<usize>, String)>,
    runs: Vec<TextRun>,
    washes: Vec<Wash>,
    links: Vec<RichLink>,
    raised: Vec<(Range<usize>, Hsla)>,
    formulas: Vec<(Range<usize>, Formula, Hsla)>,
    /// How far under the top of its line the baseline of a formula on a line of its own is.
    display: Option<f32>,
    asides: Vec<(Range<usize>, Aside)>,
    size: f32,
    line_height: f32,
    align: TextAlign,
    wrap: bool,
    caret: bool,
    role: Role,
    level: Option<usize>,
}

impl RichText {
    pub fn new(id: impl Into<ElementId>, spec: TextSpec) -> Self {
        Self {
            id: id.into(),
            text: String::new(),
            rooms: Vec::new(),
            runs: Vec::new(),
            washes: Vec::new(),
            links: Vec::new(),
            raised: Vec::new(),
            formulas: Vec::new(),
            display: None,
            asides: Vec::new(),
            size: spec.size,
            line_height: spec.line_height,
            align: TextAlign::Left,
            wrap: true,
            caret: false,
            role: Role::Paragraph,
            level: None,
        }
    }

    pub fn line_height(mut self, height: f32) -> Self {
        self.line_height = height;
        self
    }

    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// Lines end only where the text breaks them.
    pub fn no_wrap(mut self) -> Self {
        self.wrap = false;
        self
    }

    /// A block after the last word, pulsing, while more is on its way.
    pub fn caret(mut self, caret: bool) -> Self {
        self.caret = caret;
        self
    }

    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    pub fn heading(mut self, level: u8) -> Self {
        self.role = Role::Heading;
        self.level = Some(level.into());
        self
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The words, without the room beside chips and with a formula's source for its own.
    pub fn words(&self) -> String {
        self.words_in(0..self.text.len())
    }

    fn words_in(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        let mut from = range.start;
        let first = self.rooms.partition_point(|(room, _)| room.end <= from);
        for (room, words) in self.rooms[first..]
            .iter()
            .take_while(|(room, _)| room.start < range.end)
        {
            out.push_str(self.text.get(from..room.start).unwrap_or_default());
            out.push_str(words);
            from = room.end.min(range.end);
        }
        out + self.text.get(from..range.end).unwrap_or_default()
    }

    /// Adds words and says where they went.
    pub fn push(&mut self, words: &str, face: &Face) -> Range<usize> {
        let from = self.text.len();
        self.text.push_str(words);
        let mut font = gpui::font(face.family.clone());
        if face.italic {
            font = font.italic();
        }
        self.runs.push(TextRun {
            len: words.len(),
            font,
            color: face.ink,
            background_color: None,
            underline: face.underline.map(|ink| UnderlineStyle {
                thickness: px(1.0),
                color: Some(ink),
                wavy: false,
            }),
            strikethrough: face.strike.then_some(StrikethroughStyle {
                thickness: px(1.0),
                color: Some(face.ink),
            }),
        });
        from..self.text.len()
    }

    /// Adds words that stand for others, as spaces for a tab: read out and copied as `words`.
    pub fn push_for(&mut self, shown: &str, words: String, face: &Face) {
        let range = self.push(shown, face);
        self.rooms.push((range, words));
    }

    /// Adds words with room beside them, a quarter of an em each side in `family`.
    pub fn push_chip(&mut self, words: &str, face: &Face, family: &SharedString) -> Range<usize> {
        let from = self.text.len();
        self.push_room(family);
        self.push(words, face);
        self.push_room(family);
        from..self.text.len()
    }

    /// Adds a quarter of an em of room in `family`, which is never copied or read out.
    pub fn push_room(&mut self, family: &SharedString) {
        let room = self.push(PAD, &Face::new(family.clone(), gpui::transparent_black()));
        self.rooms.push((room, String::new()));
    }

    /// Adds a formula, read out and copied as `source`. Every line grows with the tallest one,
    /// since a text has one line height.
    pub fn push_formula(&mut self, formula: Formula, source: String, family: &SharedString, ink: Hsla) -> Range<usize> {
        let (over, under) = formula.reach();
        let above = self.size * (ASCENT - DESCENT) / 2.0;
        let line = 2.0 * (over - above).max(under + above);
        self.line_height = self.line_height.max(line.ceil());
        let range = self.hold(formula.width(), source, family);
        self.formulas.push((range.clone(), formula, ink));
        range
    }

    /// A formula alone on its line, which is as tall as the formula.
    pub fn display(mut self, formula: Formula, source: String, family: &SharedString, ink: Hsla) -> Self {
        let (over, under) = formula.reach();
        self.line_height = over + under;
        self.display = Some(over);
        let range = self.hold(formula.width(), source, family);
        self.formulas.push((range, formula, ink));
        self.no_wrap()
    }

    /// Holds room so wide, which stands for `words`: spaces of the text's own face, which keep the
    /// line's baseline, and the rest in finer ones.
    fn hold(&mut self, width: f32, words: String, family: &SharedString) -> Range<usize> {
        let own = (width / (self.size * PAD_WIDTH)).floor().max(1.0);
        let rest = (width - own * self.size * PAD_WIDTH).max(0.0);
        let fine = (rest / (self.size * FINE)).ceil();
        let none = gpui::transparent_black();
        let range = self.push(&PAD.repeat(own as usize), &Face::new(family.clone(), none));
        let end = self.push(&PAD.repeat(fine as usize), &Face::new(FINE_FACE.into(), none));
        self.rooms.push((range.start..end.end, words));
        range.start..end.end
    }

    /// Adds room so wide with something drawn in it, read out and copied as `words`.
    pub fn push_aside(&mut self, aside: Aside, width: f32, words: String, family: &SharedString) -> Range<usize> {
        let range = self.hold(width, words, family);
        self.asides.push((range.clone(), aside));
        range
    }

    /// Adds a raised number, three quarters the size: `family` is the face at that size.
    pub fn push_raised(&mut self, words: &str, family: SharedString, ink: Hsla) -> Range<usize> {
        // the text only keeps its room; the number itself is painted over it, higher
        let range = self.push(words, &Face::new(family, gpui::transparent_black()));
        self.raised.push((range.clone(), ink));
        range
    }

    pub fn wash(&mut self, wash: Wash) {
        self.washes.push(wash);
    }

    pub fn link(&mut self, link: RichLink) {
        self.links.push(link);
    }

    /// The width of its longest word and of the whole on one line.
    pub fn widths(&self, window: &Window) -> (f32, f32) {
        let lines = self.shaped(None, window);
        let (mut word, mut whole) = (0.0_f32, 0.0_f32);
        let mut start = 0;
        for line in &lines {
            let flat = &line.unwrapped_layout;
            whole = whole.max(f32::from(flat.width));
            let mut glyphs = glyphs(flat);
            glyphs.sort_by_key(|glyph| glyph.index);
            let mut glyphs = glyphs.into_iter().peekable();
            let mut at = 0;
            for piece in self.text[start..start + flat.len].split(' ') {
                let end = at + piece.len();
                let own = std::iter::from_fn(|| glyphs.next_if(|glyph| glyph.index < end));
                if let Some((left, right)) = extent(own) {
                    word = word.max(f32::from(right - left));
                }
                at = end + 1;
                while glyphs.next_if(|glyph| glyph.index < at).is_some() {}
            }
            start += flat.len + 1;
        }
        (word.ceil(), whole.ceil())
    }

    /// Its height in this width.
    pub fn height(&self, width: f32, window: &Window) -> f32 {
        let rows: usize = self
            .shaped(Some(px(width)), window)
            .iter()
            .map(|line| line.wrap_boundaries().len() + 1)
            .sum();
        rows.max(1) as f32 * self.line_height
    }

    fn shaped(&self, width: Option<Pixels>, window: &Window) -> Vec<gpui::WrappedLine> {
        window
            .text_system()
            .shape_text(self.text.clone().into(), px(self.size), &self.runs, width, None)
            .map(|lines| lines.into_vec())
            .unwrap_or_default()
    }

    fn style(&self) -> TextStyleRefinement {
        TextStyleRefinement {
            font_size: Some(px(self.size).into()),
            line_height: Some(px(self.line_height).into()),
            text_align: Some(self.align),
            white_space: Some(if self.wrap {
                WhiteSpace::Normal
            } else {
                WhiteSpace::Nowrap
            }),
            ..Default::default()
        }
    }

    /// The box of a face `scale` as tall as the text's, on a row.
    fn face_box(&self, row: &Row, scale: f32) -> Bounds<Pixels> {
        let em = self.size * scale;
        Bounds::from_corners(
            point(row.left, row.baseline - px(em * ASCENT)),
            point(row.right, row.baseline + px(em * DESCENT)),
        )
    }

    fn link_elements(&self, layout: &TextLayout, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let t = tokens(window, cx);
        let mut out = Vec::new();
        let rows = Rows::new(layout, self.align);
        for (n, link) in self.links.iter().enumerate() {
            let rows = rows.of(link.range.clone());
            // a mark at its end is pressed with it, and not underlined
            let mark = self.asides.iter().find_map(|(range, aside)| match aside {
                Aside::Mark(..) if range.end == link.range.end => Some(range.clone()),
                _ => None,
            });
            let mark = mark.and_then(|range| Rows::new(layout, self.align).of(range).pop());
            let mark = mark.map_or(px(0.0), |mark| mark.right - mark.left);
            let focus = focus((self.id.clone(), n.to_string()), window, cx);
            let outline = Outline {
                offset: px(1.0),
                ..focus_outline(&t)
            };
            for (k, row) in rows.iter().enumerate() {
                let bounds = self.face_box(row, 1.0);
                if k == 0
                    && let Some(placed) = &link.placed
                {
                    placed(bounds, window, cx);
                }
                let mut hit = div()
                    .id((self.id.clone(), format!("link-{n}-{k}")))
                    .relative()
                    .w(bounds.size.width)
                    .h(bounds.size.height);
                if let Some(press) = link.press.clone() {
                    hit = hit
                        .cursor_pointer()
                        .on_click(move |event, window, cx| press(event, window, cx));
                    if k == 0 {
                        hit = hit.track_focus(&focus.handle.clone().tab_stop(true));
                    }
                }
                if k == 0 {
                    hit = hit
                        .role(link.role)
                        .aria_label(link.name.clone())
                        .child(probe(link.name.clone()));
                }
                if let Some(ink) = link.hover_line.filter(|_| mark > px(0.0)) {
                    let group = SharedString::from(format!("{}-link-{n}-{k}", self.id));
                    let line = div().absolute().bottom_0().left_0().h(px(1.0));
                    let short = if k + 1 == rows.len() { mark } else { px(0.0) };
                    let line = line.right(short).group_hover(group.clone(), move |s| s.bg(ink));
                    hit = hit.group(group).child(line);
                } else if let Some(ink) = link.hover_line {
                    hit = hit
                        .border_b_1()
                        .border_color(gpui::transparent_black())
                        .hover(move |s| s.border_color(ink));
                }
                if focus.visible && link.press.is_some() {
                    hit = hit.child(ring(outline, t.radius("sm"), px(0.0)));
                }
                let mut element = match &link.tooltip {
                    Some(tip) => Tooltip::new(tip.clone())
                        .on(
                            (self.id.clone(), format!("tip-{n}-{k}")),
                            focus.visible && k == 0,
                            hit,
                            window,
                            cx,
                        )
                        .into_any_element(),
                    None => hit.into_any_element(),
                };
                element.layout_as_root(bounds.size.map(AvailableSpace::Definite), window, cx);
                element.prepaint_at(bounds.origin, window, cx);
                out.push(element);
            }
        }
        out
    }

    fn caret_element(&self, layout: &TextLayout, t: &Tokens, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        if !self.caret {
            return None;
        }
        let last = Rows::new(layout, self.align).of(0..self.text.len().max(1)).pop();
        let (left, baseline) = match last {
            Some(row) => (row.right, row.baseline),
            None => {
                let bounds = layout.bounds();
                (bounds.left(), bounds.top() + px(self.line_height * 0.7))
            }
        };
        let ink = t.color("foreground");
        let pulse = gpui::Animation::new(std::time::Duration::from_secs(2))
            .repeat()
            .with_max_fps(crate::parts::PULSE_FPS);
        let mut element = div()
            .w(px(6.0))
            .h(px(16.0))
            .rounded(px(1.0))
            .bg(ink)
            .with_animation((self.id.clone(), "caret"), pulse, |caret, at| {
                caret.opacity(0.75 + 0.25 * (at * std::f32::consts::TAU).cos())
            })
            .into_any_element();
        element.layout_as_root(size(px(6.0), px(16.0)).map(AvailableSpace::Definite), window, cx);
        element.prepaint_at(point(left + px(2.0), baseline - px(13.0)), window, cx);
        Some(element)
    }
}

/// A glyph of a line: the byte its letter starts at and its two edges.
#[derive(Clone, Copy)]
struct Glyph {
    index: usize,
    left: Pixels,
    right: Pixels,
}

/// A line's glyphs from left to right, which in words written from the right is from their last.
fn glyphs(line: &LineLayout) -> Vec<Glyph> {
    let placed = line.runs.iter().flat_map(|run| run.glyphs.iter());
    let mut out: Vec<Glyph> = placed
        .map(|glyph| Glyph {
            index: glyph.index,
            left: glyph.position.x,
            right: line.width,
        })
        .collect();
    for at in 1..out.len() {
        out[at - 1].right = out[at].left;
    }
    out
}

/// The leftmost and the rightmost edge of some glyphs.
fn extent(glyphs: impl Iterator<Item = Glyph>) -> Option<(Pixels, Pixels)> {
    glyphs.fold(None, |held, glyph| {
        let (left, right) = held.unwrap_or((glyph.left, glyph.right));
        Some((left.min(glyph.left), right.max(glyph.right)))
    })
}

/// One wrapped row's part of a stretch of words, in the window.
struct Row {
    left: Pixels,
    right: Pixels,
    top: Pixels,
    baseline: Pixels,
}

/// A drawn text's rows, to find stretches of its words in.
struct Rows(Vec<Placing>);

struct Placing {
    /// By the letters they start, with their edges in the window.
    glyphs: Vec<Glyph>,
    top: Pixels,
    baseline: Pixels,
}

impl Rows {
    fn new(layout: &TextLayout, align: TextAlign) -> Self {
        let bounds = layout.bounds();
        let height = layout.line_height();
        let mut out = Vec::new();
        let (mut start, mut top) = (0, bounds.top());
        for line in layout.line_layouts() {
            let flat = &line.unwrapped_layout;
            let all = glyphs(flat);
            let mut before = vec![0];
            for run in &flat.runs {
                before.push(before[before.len() - 1] + run.glyphs.len());
            }
            let ends = line.wrap_boundaries().iter().map(|at| before[at.run_ix] + at.glyph_ix);
            let mut from = 0;
            for to in ends.chain([all.len()]) {
                let mut glyphs = all[from.min(to)..to].to_vec();
                if let Some((left, right)) = glyphs.first().zip(glyphs.last()).map(|(a, b)| (a.left, b.right)) {
                    let shift = match align {
                        TextAlign::Left => bounds.left(),
                        TextAlign::Center => bounds.left() + (bounds.size.width - (right - left)) / 2.0,
                        TextAlign::Right => bounds.right() - (right - left),
                    } - left;
                    for glyph in &mut glyphs {
                        glyph.index += start;
                        glyph.left += shift;
                        glyph.right += shift;
                    }
                    glyphs.sort_by_key(|glyph| glyph.index);
                }
                out.push(Placing {
                    glyphs,
                    top,
                    baseline: top + (height - flat.ascent - flat.descent) / 2.0 + flat.ascent,
                });
                from = to;
                top += height;
            }
            start += flat.len + 1;
        }
        Self(out)
    }

    /// Where a stretch of the text stands, a piece for each row it is on.
    fn of(&self, range: Range<usize>) -> Vec<Row> {
        let rows = self.0.iter().filter(|row| {
            let ends = row.glyphs.first().zip(row.glyphs.last());
            ends.is_some_and(|(first, last)| first.index < range.end && last.index >= range.start)
        });
        rows.filter_map(|row| {
            let from = row.glyphs.partition_point(|glyph| glyph.index < range.start);
            let own = row.glyphs[from..].iter().take_while(|glyph| glyph.index < range.end);
            let (left, right) = extent(own.copied())?;
            Some(Row {
                left,
                right,
                top: row.top,
                baseline: row.baseline,
            })
        })
        .collect()
    }
}

/// What the text keeps from frame to frame: its part in the window's selection.
struct Selected {
    handle: TextSelectionHandle,
    picked: Rc<RefCell<String>>,
    _refresh: Subscription,
}

pub(crate) struct Placed {
    hitbox: Hitbox,
    links: Vec<AnyElement>,
    caret: Option<AnyElement>,
}

impl Element for RichText {
    type RequestLayoutState = StyledText;
    type PrepaintState = Placed;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<Role> {
        Some(self.role)
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        node.set_label(self.words());
        if let Some(level) = self.level {
            node.set_level(level);
        }
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, StyledText) {
        let mut styled = StyledText::new(self.text.clone()).with_runs(self.runs.clone());
        let layout = window.with_text_style(Some(self.style()), |window| {
            styled.request_layout(id, inspector, window, cx).0
        });
        (layout, styled)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        styled: &mut StyledText,
        window: &mut Window,
        cx: &mut App,
    ) -> Placed {
        styled.prepaint(id, inspector, bounds, &mut (), window, cx);
        let layout = styled.layout().clone();
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let t = tokens(window, cx);
        Placed {
            hitbox,
            links: self.link_elements(&layout, window, cx),
            caret: self.caret_element(&layout, &t, window, cx),
        }
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        styled: &mut StyledText,
        placed: &mut Placed,
        window: &mut Window,
        cx: &mut App,
    ) {
        let t = tokens(window, cx);
        let layout = styled.layout().clone();
        let rows = Rows::new(&layout, self.align);
        for wash in &self.washes {
            for row in rows.of(wash.range.clone()) {
                let mut ground = self.face_box(&row, wash.scale);
                ground.origin.x -= px(wash.past);
                ground.size.width += px(wash.past * 2.0);
                window.paint_quad(fill(ground, wash.color).corner_radii(wash.radius));
            }
        }

        let (handle, picked) =
            window.with_element_state(id.expect("a rich text has an id"), |kept: Option<Selected>, window| {
                let kept = kept.unwrap_or_else(|| {
                    let handle = TextSelectionHandle::new("", cx);
                    let picked = Rc::new(RefCell::new(String::new()));
                    let copied = picked.clone();
                    handle.copy_with(move |_| copied.borrow().clone(), cx);
                    let refresh = handle.refresh_window_on_change(window, cx);
                    page_text::remember_press(&handle, cx);
                    Selected {
                        handle,
                        picked,
                        _refresh: refresh,
                    }
                });
                ((kept.handle.clone(), kept.picked.clone()), kept)
            });
        let registration = TextSelectionRegistration::new(placed.hitbox.clone(), bounds)
            .with_text_bounds(vec![bounds])
            .with_rendered_element(&handle, window, cx)
            .in_paint_order();
        handle.register(registration, window, cx);
        page_text::drawn(&handle, cx);
        let run = TextSelectionRun::new(self.text.clone(), layout.clone(), bounds);
        let selection = t
            .paint("code-editor.base.rest.selection")
            .ground
            .unwrap_or_else(|| t.color_at("primary", 0.28));
        let mut chosen = String::new();
        for range in handle.update_runs(&[run], cx).ranges().iter().flatten() {
            chosen.push_str(&self.words_in(range.clone()));
            for row in rows.of(range.clone()) {
                let area = Bounds::from_corners(
                    point(row.left, row.top),
                    point(row.right, row.top + layout.line_height()),
                );
                window.paint_quad(fill(area, selection));
            }
        }
        *picked.borrow_mut() = chosen;

        if placed.hitbox.is_hovered(window) {
            window.set_cursor_style(gpui::CursorStyle::IBeam, &placed.hitbox);
        }
        window.with_text_style(Some(self.style()), |window| {
            styled.paint(id, inspector, bounds, &mut (), &mut (), window, cx);
        });
        for (range, ink) in &self.raised {
            self.paint_raised(&rows, range.clone(), *ink, &t, window, cx);
        }
        for (range, formula, ink) in &self.formulas {
            if let Some(row) = rows.of(range.clone()).first() {
                let baseline = self.display.map_or(row.baseline, |over| row.top + px(over));
                formula.paint(point(row.left, baseline), *ink, window);
            }
        }
        for (range, aside) in &self.asides {
            if let Some(row) = rows.of(range.clone()).first() {
                aside.paint(row, &t, window, cx);
            }
        }
        for link in &mut placed.links {
            link.paint(window, cx);
        }
        if let Some(caret) = &mut placed.caret {
            caret.paint(window, cx);
        }
    }
}

impl Aside {
    fn paint(&self, row: &Row, t: &Tokens, window: &mut Window, cx: &mut App) {
        match self {
            Self::Icon(icon, side, ink) => {
                // an eighth of it under the baseline, as a word's own descent
                let at = point(row.left, row.baseline - px(side * 0.875));
                icon.paint(Bounds::new(at, size(px(*side), px(*side))), *ink, window, cx);
            }
            Self::Mark(icon, side, ink) => {
                let at = point(row.right - px(*side), row.baseline - px(*side));
                icon.paint(Bounds::new(at, size(px(*side), px(*side))), *ink, window, cx);
            }
            Self::Words(words, em, ink) => {
                let line = small_line(words, *em, *ink, t, window);
                let at = point(row.right - line.width, row.baseline - px(em * ASCENT));
                line.paint(at, px(em * (ASCENT + DESCENT)), TextAlign::Left, None, window, cx)
                    .ok();
            }
        }
    }
}

/// Words in the plain face at a size of their own.
pub(super) fn small_line(words: &SharedString, em: f32, ink: Hsla, t: &Tokens, window: &Window) -> gpui::ShapedLine {
    let run = TextRun {
        len: words.len(),
        font: gpui::font(t.sans(400.0)),
        color: ink,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(words.clone(), px(em), &[run], None)
}

impl RichText {
    fn paint_raised(&self, rows: &Rows, range: Range<usize>, ink: Hsla, t: &Tokens, window: &mut Window, cx: &mut App) {
        let words = one_line(&self.text[range.clone()].to_owned().into());
        let em = self.size * 0.75;
        let line = small_line(&words, em, ink, t, window);
        for row in rows.of(range) {
            let height = em * (ASCENT + DESCENT);
            let top = row.baseline - px(em * (0.5 + ASCENT));
            line.paint(point(row.left, top), px(height), TextAlign::Left, None, window, cx)
                .ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line whose words `from..` are written from the right.
    fn line(count: usize, from: usize) -> LineLayout {
        let order = (0..from).chain((from..count).rev());
        let glyphs = order.enumerate().map(|(place, index)| gpui::ShapedGlyph {
            id: gpui::GlyphId(0),
            position: point(px(place as f32 * 10.0), px(0.0)),
            index,
            is_emoji: false,
        });
        LineLayout {
            width: px(count as f32 * 10.0),
            len: count,
            runs: vec![gpui::ShapedRun {
                font_id: gpui::FontId(0),
                glyphs: gpui::ShapedGlyphs::from_vec(glyphs.collect()),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn a_stretch_written_from_the_right_has_its_width() {
        let mut glyphs = glyphs(&line(10, 4));
        glyphs.sort_by_key(|glyph| glyph.index);
        let rows = Rows(vec![Placing {
            glyphs,
            top: px(0.0),
            baseline: px(0.0),
        }]);
        let of = |range| {
            let row = rows.of(range).remove(0);
            (f32::from(row.left), f32::from(row.right))
        };
        assert_eq!(of(1..3), (10.0, 30.0));
        // letters 5 and 6 of 4..10, the first of which stands at the right
        assert_eq!(of(5..7), (70.0, 90.0));
        assert_eq!(of(0..10), (0.0, 100.0));
    }

    #[test]
    fn the_room_beside_a_chip_is_not_one_of_its_words() {
        let spec = TextSpec {
            size: 14.0,
            line_height: 22.0,
            weight: 400.0,
            tracking: 0.0,
        };
        let sans = Face::new("Sokkel Sans 400".into(), gpui::black());
        let mono = Face::new("Sokkel Mo87 400".into(), gpui::black());
        let mut text = RichText::new("t", spec);
        text.push("Runs ", &sans);
        let chip = text.push_chip("nightly-export", &mono, &sans.family);
        text.push(" took 10\u{a0}000 rows", &sans);
        // the text's own no-break space is a letter of it
        assert_eq!(text.words(), "Runs nightly-export took 10\u{a0}000 rows");
        assert_eq!(text.words_in(chip.clone()), "nightly-export");
        assert_eq!(text.text[chip].chars().count(), "nightly-export".len() + 2);
    }

    #[gpui::test]
    fn a_formula_is_read_and_copied_as_its_source(cx: &mut gpui::TestAppContext) {
        let spec = TextSpec {
            size: 14.0,
            line_height: 22.0,
            weight: 400.0,
            tracking: 0.0,
        };
        let sans = Face::new("Sokkel Sans 400".into(), gpui::black());
        let mut text = RichText::new("t", spec);
        text.push("Of ", &sans);
        let formula = cx.update(|cx| Formula::read("x^2", false, 14.0, cx)).unwrap();
        let range = text.push_formula(formula, "x^2".into(), &sans.family, gpui::black());
        text.push(" hours", &sans);
        assert_eq!(text.words(), "Of x^2 hours");
        // half of it is the whole
        assert_eq!(text.words_in(1..range.end - PAD.len()), "f x^2");
        assert_eq!(text.line_height, 22.0);
        let tall = cx.update(|cx| Formula::read(r"\dfrac{a}{b}", false, 14.0, cx)).unwrap();
        text.push_formula(tall, r"\dfrac{a}{b}".into(), &sans.family, gpui::black());
        assert!(text.line_height > 30.0);
    }
}
