//! A live or still picture of sound. It is a spectrum of bars, an area, a wave or a ring, in one
//! color or in a ramp of colors. The app gives the sound data. The simplest way is a
//! [`SoundMeter`].

use std::collections::VecDeque;
use std::f32::consts::PI;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Background, Bounds, BoxShadow, ColorSpace, ContentMask, Corners, ElementId, Hsla, LineCap,
    LineJoin, Path, PathBuilder, PathStyle, Pixels, Point, Role, SharedString, StrokeOptions, Window, canvas,
    container_query, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, size,
};
use sokkel_gpui::{mix_oklab, probe, row, tokens, word};

use crate::sound::{FRAME_MS, SoundKind, SoundMeter, auto_bands, bar_layout, mirror_base, resample, ring_radii};

/// How the ramp sets the color of a bar. An area and a wave always have colors by height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SoundRampBy {
    /// The ramp goes up the box, so a tall bar has every color from the bottom to its top.
    #[default]
    Height,
    /// Each bar has one color, for its loudness.
    Level,
}

/// The effect around the picture. There is no effect with reduced motion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SoundEffect {
    #[default]
    None,
    /// A glow around the bright parts, in their own colors.
    Glow,
    /// The previous frames stay for a short time and fade.
    Trails,
}

/// The colors of a picture from quiet to loud, as the names of theme tokens.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundRamp(Rc<[SharedString]>);

impl SoundRamp {
    pub fn new<S: Into<SharedString>>(stops: impl IntoIterator<Item = S>) -> Self {
        Self(stops.into_iter().map(Into::into).collect())
    }

    /// From the warning color to the critical color.
    pub fn heat() -> Self {
        Self::new(["warning", "critical"])
    }

    /// From teal through blue to violet.
    pub fn cool() -> Self {
        Self::new(["kind-teal", "kind-blue", "kind-violet"])
    }

    /// From green through teal to violet.
    pub fn lagoon() -> Self {
        Self::new(["kind-green", "kind-teal", "kind-violet"])
    }

    /// From the muted text color to the text color.
    pub fn ink() -> Self {
        Self::new(["muted-foreground", "foreground"])
    }

    /// From the muted text color to the primary color of the theme.
    pub fn primary() -> Self {
        Self::new(["muted-foreground", "primary"])
    }
}

/// How strong a backdrop is drawn, against the full drawing.
const BACKDROP: f32 = 0.32;
/// How strong a silent band is drawn; a band grows to full strength with its level.
const QUIET_INK: f32 = 0.55;
/// The shortest a bar or a spoke is drawn, so a silent one still shows as a tick.
const TICK: f32 = 2.0;
/// How strong a reflection starts at its baseline, fading to nothing at the foot.
const REFLECTION: f32 = 0.45;
/// The room between the bars and their reflection.
const MIRROR_GAP: f32 = 2.0;
/// A ring's middle, as a share of its inner circle's radius, across.
const MIDDLE: f32 = 1.6;
/// How far a glow reaches past what is lit.
const GLOW_REACH: f32 = 14.0;
/// How much of an afterimage is kept from one sixtieth of a second to the next.
const TRAIL_KEEP: f32 = 0.76;
/// How far apart the afterimages are, and when one has faded.
const TRAIL_STEP: Duration = Duration::from_millis(30);
const TRAIL_LASTS: Duration = Duration::from_millis(180);

type Middle = Rc<dyn Fn(Pixels, &mut Window, &mut App) -> AnyElement>;

/// A picture of sound that fills its box. Without sound, it draws its rest state: a row of ticks, a
/// base line, a flat line or a circle. Its children are drawn on top of it.
#[derive(IntoElement)]
pub struct SoundVisualizer {
    id: ElementId,
    levels: Rc<[f32]>,
    wave: Rc<[f32]>,
    look: Look,
    color: SharedString,
    ramp: Option<SoundRamp>,
    effect: SoundEffect,
    label: Option<SharedString>,
    middle: Option<Middle>,
    children: Vec<AnyElement>,
}

#[derive(Clone, Copy)]
struct Look {
    kind: SoundKind,
    centered: bool,
    bands: Option<usize>,
    floor: f32,
    ceiling: f32,
    bar_width: f32,
    ramp_by: SoundRampBy,
    mirror: bool,
    strength: f32,
}

impl Default for SoundVisualizer {
    #[track_caller]
    fn default() -> Self {
        Self::new()
    }
}

impl SoundVisualizer {
    /// Without an [`id`](Self::id), the picture is known by the line of the code that makes it.
    #[track_caller]
    pub fn new() -> Self {
        Self {
            id: ElementId::CodeLocation(*std::panic::Location::caller()),
            levels: Rc::new([]),
            wave: Rc::new([]),
            look: Look {
                kind: SoundKind::Spectrum,
                centered: false,
                bands: None,
                floor: 0.0,
                ceiling: 1.0,
                bar_width: f32::INFINITY,
                ramp_by: SoundRampBy::Height,
                mirror: false,
                strength: 1.0,
            },
            color: "primary".into(),
            ramp: None,
            effect: SoundEffect::None,
            label: None,
            middle: None,
            children: Vec::new(),
        }
    }

    /// Draws the current sound of a meter.
    pub fn meter(self, meter: &SoundMeter) -> Self {
        self.levels(meter.levels()).wave(meter.wave())
    }

    /// The loudness of each band from low to high, each from 0 to 1, for every kind but a wave. The
    /// values are stretched to the number of drawn bands.
    pub fn levels(mut self, levels: impl Into<Rc<[f32]>>) -> Self {
        self.levels = levels.into();
        self
    }

    /// The waveform for a wave, with each sample from -1 to 1.
    pub fn wave(mut self, samples: impl Into<Rc<[f32]>>) -> Self {
        self.wave = samples.into();
        self
    }

    pub fn kind(mut self, kind: SoundKind) -> Self {
        self.look.kind = kind;
        self
    }

    /// Centers the bars of a spectrum or the curve of an area on the middle line, and not on the
    /// bottom.
    pub fn centered(mut self) -> Self {
        self.look.centered = true;
        self
    }

    /// The number of bands. The default is as many as fit in the box.
    pub fn bands(mut self, bands: usize) -> Self {
        self.look.bands = Some(bands.max(1));
        self
    }

    /// The minimum and the maximum height of a band, as shares of its full height.
    pub fn reach(mut self, floor: f32, ceiling: f32) -> Self {
        (self.look.floor, self.look.ceiling) = (floor, ceiling);
        self
    }

    /// The maximum width of a bar. A row of narrower bars is centered.
    pub fn bar_width(mut self, width: impl Into<Pixels>) -> Self {
        self.look.bar_width = width.into().into();
        self
    }

    /// The color token of the picture, by name: `primary`, `chart-3`, `kind-teal`.
    pub fn color(mut self, token: impl Into<SharedString>) -> Self {
        self.color = token.into();
        self
    }

    /// Draws the picture with a ramp in place of the one color.
    pub fn ramp(mut self, ramp: SoundRamp) -> Self {
        self.ramp = Some(ramp);
        self
    }

    pub fn ramp_by(mut self, by: SoundRampBy) -> Self {
        self.look.ramp_by = by;
        self
    }

    /// Adds a faded reflection below a spectrum or an area.
    pub fn mirror(mut self) -> Self {
        self.look.mirror = true;
        self
    }

    pub fn effect(mut self, effect: SoundEffect) -> Self {
        self.effect = effect;
        self
    }

    /// Draws the picture faint, for a place behind words such as the title of a player.
    pub fn backdrop(mut self) -> Self {
        self.look.strength = BACKDROP;
        self
    }

    /// What the picture is known by beside another one from the same line of the code, such as in a list. Each picture
    /// keeps the trails of its own.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    /// The accessible name of the picture.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub(crate) fn is_ring(&self) -> bool {
        self.look.kind == SoundKind::Ring
    }

    /// The content inside a ring, such as a cover or a play button. The function gets the width of the room for it.
    /// The content must round itself, as [`Artwork::rounded`](crate::Artwork::rounded) does, because gpui clips to a
    /// rectangle.
    pub fn middle<E: IntoElement>(mut self, middle: impl Fn(Pixels, &mut Window, &mut App) -> E + 'static) -> Self {
        self.middle = Some(Rc::new(move |side, window, cx| {
            middle(side, window, cx).into_any_element()
        }));
        self
    }
}

impl ParentElement for SoundVisualizer {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SoundVisualizer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let look = self.look;
        let label = self.label.unwrap_or_else(|| word(cx, "soundVisualizer.label"));
        let ramp = match &self.ramp {
            Some(SoundRamp(stops)) if !stops.is_empty() => stops.iter().map(|stop| t.color(stop)).collect(),
            _ => vec![t.color(&self.color)],
        };
        let effect = if cx.reduce_motion() {
            SoundEffect::None
        } else {
            self.effect
        };
        let heard = if look.kind == SoundKind::Wave {
            self.wave
        } else {
            self.levels
        };
        let ghosts = match effect {
            SoundEffect::Trails => window.with_id(self.id.clone(), |window| trail(&heard, window, cx)),
            _ => Vec::new(),
        };
        let corner = f32::from(t.radius("control")).min(4.0);
        let picture = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if width <= 0.0 || height <= 0.0 {
                    return;
                }
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    let mut pen = Pen::new(look, &ramp, corner, bounds, window);
                    for (heard, share) in &ghosts {
                        pen.strength = look.strength * share;
                        pen.draw(heard);
                    }
                    pen.strength = look.strength;
                    pen.glow = effect == SoundEffect::Glow;
                    pen.draw(&heard);
                });
            },
        );
        let middle = self.middle.filter(|_| look.kind == SoundKind::Ring).map(|middle| {
            container_query(move |room, window, cx| {
                let (inner, _) = ring_radii(room.width.into(), room.height.into());
                let side = px((inner * MIDDLE).floor());
                let middle = div().size(side).child(middle(side, window, cx));
                row().size_full().justify_center().child(middle)
            })
        });
        div()
            .id(self.id)
            .role(Role::Image)
            .aria_label(label.clone())
            .relative()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .child(picture.absolute().inset_0())
            .children(middle.map(|middle| div().absolute().inset_0().child(middle)))
            .children(self.children)
            .child(probe(label))
    }
}

/// The frames before, each with how much of it is left, the oldest first; it asks for frames until
/// the last has faded.
fn trail(heard: &Rc<[f32]>, window: &mut Window, cx: &mut App) -> Vec<(Rc<[f32]>, f32)> {
    let now = cx.background_executor().now();
    let kept = window.use_keyed_state("trail", cx, |_, _| VecDeque::<(Instant, Rc<[f32]>)>::new());
    kept.update(cx, |kept, _| {
        kept.retain(|(since, _)| now - *since < TRAIL_LASTS);
        let last = kept.back();
        if last.is_none_or(|(since, last)| last != heard && now - *since >= TRAIL_STEP) && !heard.is_empty() {
            kept.push_back((now, heard.clone()));
        }
    });
    let ghosts = kept
        .read(cx)
        .iter()
        .filter(|(_, frame)| frame != heard)
        .map(|(since, frame)| {
            let age = (now - *since).as_secs_f32() * 1000.0;
            (frame.clone(), TRAIL_KEEP.powf(age / FRAME_MS + 1.0))
        });
    let ghosts = ghosts.collect::<Vec<_>>();
    if !ghosts.is_empty() {
        window.request_animation_frame();
    }
    ghosts
}

/// `share` of the way from one color to another, mixed in oklab, how clear each is with them.
fn between(from: Hsla, to: Hsla, share: f32) -> Hsla {
    mix_oklab(to, from, share).opacity(from.a + (to.a - from.a) * share)
}

/// The color a ramp has at a share of the way along it.
fn along(ramp: &[Hsla], share: f32) -> Hsla {
    let at = share.clamp(0.0, 1.0) * (ramp.len() - 1) as f32;
    let below = (at as usize).min(ramp.len().saturating_sub(2));
    match ramp.get(below + 1) {
        Some(next) => between(ramp[below], *next, at - below as f32),
        None => ramp[below],
    }
}

/// The colors down a box: each at its height, mixed between, from the top down.
#[derive(Clone)]
struct Wash(Vec<(f32, Hsla)>);

impl Wash {
    /// A ramp standing on `base`, or out from the middle to both edges.
    fn new(ramp: &[Hsla], base: f32, centered: bool) -> Self {
        let [_, .., _] = ramp else {
            return Self(vec![(0.0, ramp[0])]);
        };
        let reach = if centered { base / 2.0 } else { base };
        let step = reach / (ramp.len() - 1) as f32;
        let up = ramp.iter().enumerate().rev();
        let up = up.map(|(at, color)| (reach - at as f32 * step, *color));
        match centered {
            false => Self(up.collect()),
            true => {
                let down = ramp.iter().enumerate().skip(1);
                Self(
                    up.chain(down.map(|(at, color)| (reach + at as f32 * step, *color)))
                        .collect(),
                )
            }
        }
    }

    fn at(&self, y: f32) -> Hsla {
        let next = self.0.partition_point(|(height, _)| *height <= y);
        match (next.checked_sub(1).and_then(|last| self.0.get(last)), self.0.get(next)) {
            (Some((above, from)), Some((below, to))) => between(*from, *to, (y - above) / (below - above)),
            (Some((_, only)), None) | (None, Some((_, only))) => *only,
            (None, None) => gpui::transparent_black(),
        }
    }

    /// The same upside down under `base`, fading to nothing over `room`.
    fn reflected(&self, base: f32, room: f32) -> Self {
        let (head, foot) = (base + MIRROR_GAP, base + room);
        let cuts = self.0.iter().map(|(y, _)| 2.0 * base + MIRROR_GAP - y);
        let mut cuts = cuts
            .filter(|y| *y > head && *y < foot)
            .chain([head, foot])
            .collect::<Vec<_>>();
        cuts.sort_by(f32::total_cmp);
        let faded = cuts.into_iter().map(|y| {
            let left = (1.0 - (y - base) / room).clamp(0.0, 1.0);
            (y, self.at(2.0 * base + MIRROR_GAP - y).opacity(REFLECTION * left))
        });
        Self(faded.collect())
    }

    /// The stretches of a thing between two heights that each run from one color to one other.
    fn stretches(&self, top: f32, foot: f32) -> Vec<(f32, f32)> {
        let inside = self.0.iter().map(|(y, _)| *y).filter(|y| *y > top && *y < foot);
        let ends = [top].into_iter().chain(inside).chain([foot]).collect::<Vec<_>>();
        ends.windows(2).map(|pair| (pair[0], pair[1])).collect()
    }
}

/// Draws one picture into its box, in the box's own coordinates.
struct Pen<'a> {
    look: Look,
    ramp: &'a [Hsla],
    corner: f32,
    bounds: Bounds<Pixels>,
    width: f32,
    /// The box's height, and the height above a reflection's baseline.
    height: f32,
    base: f32,
    wash: Wash,
    reflection: Option<Wash>,
    strength: f32,
    glow: bool,
    window: &'a mut Window,
}

type Spot = (f32, f32);

impl<'a> Pen<'a> {
    fn new(look: Look, ramp: &'a [Hsla], corner: f32, bounds: Bounds<Pixels>, window: &'a mut Window) -> Self {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let stands = matches!(look.kind, SoundKind::Spectrum | SoundKind::Area) && !look.centered;
        let (base, room) = if look.mirror && stands {
            mirror_base(height)
        } else {
            (height, 0.0)
        };
        let wash = Wash::new(ramp, base, !stands);
        Self {
            reflection: (room > MIRROR_GAP).then(|| wash.reflected(base, room)),
            look,
            ramp,
            corner,
            bounds,
            width,
            height,
            base,
            wash,
            strength: 1.0,
            glow: false,
            window,
        }
    }

    fn draw(&mut self, heard: &[f32]) {
        if self.look.kind == SoundKind::Wave {
            return self.trace(heard);
        }
        let wanted = self
            .look
            .bands
            .unwrap_or_else(|| auto_bands(self.look.kind, self.width, self.height));
        let levels = match heard.is_empty() {
            true => vec![0.0; wanted],
            false => resample(heard, wanted),
        };
        match self.look.kind {
            SoundKind::Area => self.area(&levels),
            SoundKind::Ring => self.ring(&levels),
            _ => self.bars(&levels),
        }
    }

    /// How far a band stands, as a share of its reach.
    fn stands(&self, level: f32) -> f32 {
        self.look.floor + (self.look.ceiling - self.look.floor) * level.clamp(0.0, 1.0)
    }

    fn inked(&self, level: f32) -> f32 {
        self.strength * (QUIET_INK + (1.0 - QUIET_INK) * level.clamp(0.0, 1.0))
    }

    fn at(&self, (x, y): Spot) -> gpui::Point<Pixels> {
        self.bounds.origin + point(px(x), px(y))
    }

    /// Paints a thing that stands between two heights in a wash's colors, a stretch at a time, as a
    /// gradient has two stops.
    fn washed(
        &mut self,
        wash: &Wash,
        (top, foot): (f32, f32),
        alpha: f32,
        mut paint: impl FnMut(&mut Window, Background),
    ) {
        if let [(_, only)] = &wash.0[..] {
            return paint(self.window, only.opacity(alpha).into());
        }
        let tall = foot - top;
        let stretches = wash.stretches(top, foot);
        let whole = stretches.len() == 1;
        for (from, to) in stretches {
            let stop = |y: f32| linear_color_stop(wash.at(y).opacity(alpha), (y - top) / tall);
            let ground = linear_gradient(180.0, stop(from), stop(to)).color_space(ColorSpace::Oklab);
            let mask = ContentMask {
                bounds: Bounds::new(self.at((0.0, from)), size(self.bounds.size.width, px(to - from))),
            };
            let mask = (!whole).then_some(mask);
            self.window.with_content_mask(mask, |window| paint(window, ground));
        }
    }

    fn bars(&mut self, levels: &[f32]) {
        let layout = bar_layout(self.width, levels.len(), self.look.bar_width);
        for (index, level) in levels.iter().enumerate() {
            let tall = (self.stands(*level) * self.base).max(self.base.min(TICK));
            let left = layout.offset + index as f32 * (layout.bar + layout.gap);
            let top = match self.look.centered {
                true => (self.base - tall) / 2.0,
                false => self.base - tall,
            };
            let round = px(self.corner.min(layout.bar / 2.0).min(tall / 2.0));
            let alpha = self.inked(*level);
            let own = (self.look.ramp_by == SoundRampBy::Level).then(|| Wash(vec![(0.0, along(self.ramp, *level))]));
            let bar = Bounds::new(self.at((left, top)), size(px(layout.bar), px(tall)));
            let foot = if self.look.centered { round } else { px(0.0) };
            let corners = Corners {
                top_left: round,
                top_right: round,
                bottom_left: foot,
                bottom_right: foot,
            };
            let wash = own.clone().unwrap_or_else(|| self.wash.clone());
            if self.glow && *level > 0.0 {
                let halo = BoxShadow {
                    blur_radius: px(GLOW_REACH),
                    ..BoxShadow::new(px(0.0), px(0.0), wash.at(top + tall / 2.0).opacity(alpha * 0.5))
                };
                self.window.paint_drop_shadows(bar, corners, &[halo]);
            }
            self.washed(&wash, (top, top + tall), alpha, |window, ground| {
                window.paint_quad(fill(bar, ground).corner_radii(corners));
            });
            if let Some(reflection) = &self.reflection {
                let wash = match own {
                    Some(own) => own.reflected(self.base, self.height - self.base),
                    None => reflection.clone(),
                };
                let head = self.base + MIRROR_GAP;
                let tall = tall.min(self.height - head);
                let bar = Bounds::new(self.at((left, head)), size(px(layout.bar), px(tall)));
                let corners = Corners {
                    top_left: px(0.0),
                    top_right: px(0.0),
                    bottom_left: round,
                    bottom_right: round,
                };
                self.washed(&wash, (head, head + tall), alpha, |window, ground| {
                    window.paint_quad(fill(bar, ground).corner_radii(corners));
                });
            }
        }
    }

    fn area(&mut self, levels: &[f32]) {
        let centered = self.look.centered;
        let middle = if centered { self.height / 2.0 } else { self.base };
        let reach = (middle - TICK).max(0.0);
        let step = self.width / levels.len() as f32;
        let tops = levels.iter().enumerate();
        let tops = tops.map(|(index, level)| {
            let up = self.stands(*level).clamp(0.0, 1.0) * reach;
            (step * (index as f32 + 0.5), middle - TICK / 2.0 - up)
        });
        let top = curve(&tops.collect::<Vec<_>>(), self.width);
        let turned = |about: f32| top.iter().map(|(x, y)| (*x, 2.0 * about - y)).collect::<Vec<_>>();
        let foot = match centered {
            true => turned(middle),
            false => vec![(0.0, self.base), (self.width, self.base)],
        };
        let weight = (self.height * 0.008).clamp(1.5, 3.0);
        let wash = self.wash.clone();
        self.filled(&top, &foot, &wash);
        self.line(&top, weight, &wash);
        if centered {
            self.line(&foot, weight, &wash);
        }
        if let Some(reflection) = self.reflection.clone() {
            let under = turned(self.base + MIRROR_GAP / 2.0);
            let head = self.base + MIRROR_GAP;
            self.filled(&[(0.0, head), (self.width, head)], &under, &reflection);
            self.line(&under, weight, &reflection);
        }
    }

    fn trace(&mut self, samples: &[f32]) {
        let weight = (self.height * 0.01).clamp(1.5, 3.0);
        let middle = self.height / 2.0;
        let reach = (middle - weight / 2.0).max(0.0);
        let last = samples.len().saturating_sub(1).max(1) as f32;
        let mut line = samples.iter().enumerate().map(|(index, sample)| {
            let sample = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            (index as f32 / last * self.width, middle - sample * reach)
        });
        let line = match samples.len() {
            0 | 1 => vec![(0.0, middle), (self.width, middle)],
            _ => line.by_ref().collect(),
        };
        let wash = self.wash.clone();
        self.line(&line, weight, &wash);
    }

    fn ring(&mut self, levels: &[f32]) {
        let (inner, reach) = ring_radii(self.width, self.height);
        if inner <= 0.0 {
            return;
        }
        let center = (self.width / 2.0, self.height / 2.0);
        let thick = (PI * inner / levels.len() as f32 * 0.55).clamp(1.0, 8.0);
        let side = px(2.0 * (inner - thick));
        let hoop = Bounds::centered_at(self.at(center), size(side, side));
        let quiet = self.ramp[0].opacity(self.strength * 0.3);
        self.window
            .paint_quad(gpui::outline(hoop, quiet, gpui::BorderStyle::Solid).corner_radii(side / 2.0));
        let rounded = self.corner > 0.0;
        // the bands from the top down the right side, low to high, and mirrored down the left
        for side in [1.0, -1.0] {
            for (index, level) in levels.iter().enumerate() {
                let angle = -PI / 2.0 + side * PI * ((index as f32 + 0.5) / levels.len() as f32);
                let (sin, cos) = angle.sin_cos();
                let length = (self.stands(*level).clamp(0.0, 1.0) * (reach - thick)).max(TICK);
                let spot = |out: f32| (center.0 + cos * (inner + out), center.1 + sin * (inner + out));
                let alpha = self.inked(*level);
                let one = self.ramp.len() == 1 || self.look.ramp_by == SoundRampBy::Level;
                // a gradient cannot follow a slanted spoke, so it is cut along its length
                let pieces = if one { 1 } else { (length / 8.0).ceil() as usize };
                let mut paths = Vec::with_capacity(pieces);
                for piece in 0..pieces {
                    let share = |at: usize| length * at as f32 / pieces as f32;
                    let color = match (self.look.ramp_by, self.ramp) {
                        (_, [only]) => *only,
                        (SoundRampBy::Level, ramp) => along(ramp, *level),
                        (SoundRampBy::Height, ramp) => along(ramp, share(piece) / reach),
                    };
                    // solid pieces lap, or their joints show; lapped ones that let light through do too
                    let lap = if piece > 0 && alpha >= 1.0 { 0.5 } else { 0.0 };
                    let from = share(piece) - lap;
                    let rounds = (rounded && piece == 0, rounded && piece + 1 == pieces);
                    paths.push(([spot(from), spot(share(piece + 1))], color, rounds));
                }
                if self.glow && *level > 0.0 {
                    let color = paths[paths.len() / 2].1;
                    for (wide, faint) in glow() {
                        if let Some(path) = self.stroke(&[spot(0.0), spot(length)], thick + wide, LineCap::Round) {
                            self.window.paint_path(path, color.opacity(alpha * faint * 0.5));
                        }
                    }
                }
                for (ends, color, rounds) in paths {
                    if let Some(path) = spoke(ends.map(|end| self.at(end)), thick, rounds) {
                        self.window.paint_path(path, color.opacity(alpha));
                    }
                }
            }
        }
    }

    fn stroke(&self, points: &[Spot], weight: f32, cap: LineCap) -> Option<Path> {
        let mut line = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
            line_width: weight,
            line_cap: cap,
            line_join: LineJoin::Round,
            ..Default::default()
        }));
        let (first, rest) = points.split_first()?;
        line.move_to(self.at(*first));
        rest.iter().for_each(|spot| line.line_to(self.at(*spot)));
        line.build().ok()
    }

    fn line(&mut self, points: &[Spot], weight: f32, wash: &Wash) {
        let lit = self.glow;
        let halos = glow().filter(move |_| lit);
        for (wide, faint) in halos.chain([(0.0, 1.0)]) {
            let half = (weight + wide) / 2.0;
            let (top, foot) = extent(points);
            let Some(path) = self.stroke(points, weight + wide, LineCap::Butt) else {
                return;
            };
            self.washed(
                wash,
                (top - half, foot + half),
                self.strength * faint,
                |window, ground| {
                    window.paint_path(path.clone(), ground);
                },
            );
        }
    }

    /// The faint body of an area, from its top edge to its foot, both from left to right.
    fn filled(&mut self, top: &[Spot], foot: &[Spot], wash: &Wash) {
        let mut body = PathBuilder::fill();
        let mut outline = top.iter().chain(foot.iter().rev());
        let Some(first) = outline.next() else {
            return;
        };
        body.move_to(self.at(*first));
        outline.for_each(|spot| body.line_to(self.at(*spot)));
        body.close();
        let Ok(path) = body.build() else {
            return;
        };
        let (high, low) = (extent(top).0.min(extent(foot).0), extent(top).1.max(extent(foot).1));
        self.washed(wash, (high, low), self.strength * 0.34, |window, ground| {
            window.paint_path(path.clone(), ground);
        });
    }
}

/// What a glow along a line is laid up from, the widest first: how much wider than the line, and how
/// strong. Few enough to draw each frame, and faint enough that none of their edges shows.
fn glow() -> impl Iterator<Item = (f32, f32)> {
    const LAYERS: usize = 8;
    (1..=LAYERS).rev().map(|layer| {
        let out = layer as f32 / LAYERS as f32;
        (2.0 * GLOW_REACH * out, 0.075 * (1.15 - out))
    })
}

fn extent(points: &[Spot]) -> (f32, f32) {
    let heights = points.iter().map(|(_, y)| *y);
    heights.fold((f32::INFINITY, f32::NEG_INFINITY), |(top, foot), y| {
        (top.min(y), foot.max(y))
    })
}

/// A curve through the points, joined through the midpoints between neighbors and run flat to both
/// edges.
fn curve(points: &[Spot], width: f32) -> Vec<Spot> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let mix = |a: Spot, b: Spot, share: f32| (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share);
    let mut line = vec![(0.0, first.1), *first];
    let mut from = *first;
    for pair in points.windows(2).skip(1) {
        let to = mix(pair[0], pair[1], 0.5);
        line.extend((1..=6).map(|step| {
            let share = step as f32 / 6.0;
            mix(mix(from, pair[0], share), mix(pair[0], to, share), share)
        }));
        from = to;
    }
    line.extend([*last, (width, last.1)]);
    line
}

/// A length of a spoke as wide as `thick`, either end of it round or cut square: a stroke has one
/// cap for both.
fn spoke([from, to]: [Point<Pixels>; 2], thick: f32, rounds: (bool, bool)) -> Option<Path> {
    let along = to - from;
    let half = thick / 2.0;
    let share = half / f32::from(along.x).hypot(along.y.into());
    let aside = point(-along.y * share, along.x * share);
    let mut path = PathBuilder::fill();
    let end = |path: &mut PathBuilder, round: bool, to| match round {
        true => path.arc_to(point(px(half), px(half)), px(0.0), false, true, to),
        false => path.line_to(to),
    };
    path.move_to(from + aside);
    end(&mut path, rounds.0, from - aside);
    path.line_to(to - aside);
    end(&mut path, rounds.1, to + aside);
    path.close();
    path.build().ok()
}

#[cfg(test)]
mod tests {
    use gpui::{black, white};

    use super::*;

    /// Mixed there and back, a color comes out a hair off.
    fn close(a: Hsla, b: Hsla) -> bool {
        let (a, b) = (gpui::Rgba::from(a), gpui::Rgba::from(b));
        [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
            .iter()
            .all(|(a, b)| (a - b).abs() < 0.001)
    }

    #[test]
    fn a_ramp_runs_from_quiet_to_loud() {
        let ramp = [black(), gpui::red(), white()];
        for (share, stop) in [(0.0, ramp[0]), (0.5, ramp[1]), (1.0, ramp[2])] {
            assert!(close(along(&ramp, share), stop));
        }
        assert_eq!(along(&ramp[..1], 0.7), black());
    }

    #[test]
    fn a_wash_stands_on_its_base_or_about_the_middle() {
        let ramp = [black(), gpui::red(), white()];
        let floor = Wash::new(&ramp, 100.0, false);
        for (y, color) in [(100.0, ramp[0]), (50.0, ramp[1]), (0.0, ramp[2])] {
            assert!(close(floor.at(y), color));
        }
        assert_eq!(floor.stretches(20.0, 100.0), [(20.0, 50.0), (50.0, 100.0)]);
        let middle = Wash::new(&ramp, 100.0, true);
        for (y, color) in [(50.0, ramp[0]), (25.0, ramp[1]), (75.0, ramp[1])] {
            assert!(close(middle.at(y), color));
        }
        let reflected = floor.reflected(100.0, 30.0);
        assert!(reflected.at(103.0).a > reflected.at(120.0).a && reflected.at(130.0).a == 0.0);
    }
}
