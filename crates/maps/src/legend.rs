//! The key to the colors of a map, as `MapLegend` of sokkel-ui.

use gpui::{App, Hsla, Pixels, Role, SharedString, Window, canvas, div, fill, pattern_slash, prelude::*, px, relative};
use sokkel_gpui::numbers::number;
use sokkel_gpui::{
    Button, ButtonVariant, ControlSize, IconButton, Paint, PaintExt, TextExt, TextRole, Tokens, TrackAffiliation,
    Weight, affiliation_name, col, icons, mix_oklab, probe, row, text_width, tokens, word,
};

use crate::control::plate;
use crate::paint::Brush;
use crate::scale::{no_data_hatch, no_data_point};
use crate::{
    AreaEmphasis, ColorScale, Drawn, MapColor, MapCorner, MapFrame, MapPart, MapTone, Track, TrackMark, ZoneFill,
};

/// The width of a map under which its legend starts as a button.
const NARROW: f32 = 480.0;

/// The meaning of the swatches of a legend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LegendShape {
    #[default]
    Area,
    Point,
    Line,
    /// A point with the shape of a square.
    Square,
    /// A point with the shape of a diamond.
    Diamond,
}

impl From<TrackMark> for LegendShape {
    fn from(mark: TrackMark) -> Self {
        match mark {
            TrackMark::Circle => Self::Point,
            TrackMark::Square => Self::Square,
            TrackMark::Diamond => Self::Diamond,
        }
    }
}

/// A line of a legend with its own color.
#[derive(Clone, Debug, PartialEq)]
pub struct LegendEntry {
    label: SharedString,
    color: MapColor,
    edge: Option<MapColor>,
    fill: Option<f32>,
    hatched: bool,
    shape: Option<LegendShape>,
}

impl LegendEntry {
    pub fn new(label: impl Into<SharedString>, color: impl Into<MapColor>) -> Self {
        Self {
            label: label.into(),
            color: color.into(),
            edge: None,
            fill: None,
            hatched: false,
            shape: None,
        }
    }

    /// The color of the edge of the swatch, for a thing that the map draws with its own outline.
    pub fn edge(mut self, edge: impl Into<MapColor>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// The opacity of the inside of the swatch, as in the tint of an area in a layer. The edge has
    /// the full color.
    pub fn fill(mut self, share: f32) -> Self {
        self.fill = Some(share);
        self
    }

    /// The shape of this swatch, in place of the shape of the legend.
    pub fn shape(mut self, shape: impl Into<LegendShape>) -> Self {
        self.shape = Some(shape.into());
        self
    }

    /// A line for areas without a scale, with the tint and outline of a boundary layer.
    pub fn emphasis(label: impl Into<SharedString>, one: AreaEmphasis) -> Self {
        let (color, share) = one.wash();
        Self::new(label, color)
            .fill(share)
            .edge(one.line())
            .shape(LegendShape::Area)
    }

    /// A line for a kind of zone, with the look of a zone layer.
    pub fn zone(label: impl Into<SharedString>, tone: MapTone, fill: ZoneFill) -> Self {
        Self {
            fill: Some(if fill == ZoneFill::Solid { 0.18 } else { 0.0 }),
            hatched: fill == ZoneFill::Hatched,
            shape: Some(LegendShape::Area),
            ..Self::new(label, tone.token())
        }
    }

    /// A line for each affiliation in its color, in the order of [`affiliation_counts`].
    pub fn affiliations(cx: &App) -> Vec<Self> {
        let all = TrackAffiliation::ALL.into_iter();
        all.map(|one| Self::new(affiliation_name(one, cx), one.token()).shape(LegendShape::Point))
            .collect()
    }

    fn swatch(&self, shape: LegendShape, t: &Tokens) -> Swatch {
        let color = self.color.resolve(t);
        let edge = self.edge.as_ref().map(|edge| edge.resolve(t));
        let line = shape == LegendShape::Line;
        let wash = self.fill.filter(|_| !line);
        Swatch {
            ground: wash.map_or(color, |share| match share {
                0.0 => gpui::transparent_black(),
                share => mix_oklab(color, t.color("card"), share),
            }),
            hatch: self.hatched.then_some(color),
            edge: edge.or(wash.map(|_| color)),
            shape,
        }
    }
}

/// The number of tracks of each affiliation, in the order of [`LegendEntry::affiliations`].
pub fn affiliation_counts(tracks: &[Track]) -> Vec<usize> {
    let of = |one| tracks.iter().filter(|track| track.affiliation == one).count();
    TrackAffiliation::ALL.into_iter().map(of).collect()
}

struct Swatch {
    ground: Hsla,
    hatch: Option<Hsla>,
    edge: Option<Hsla>,
    shape: LegendShape,
}

impl Swatch {
    fn render(self, t: &Tokens) -> impl IntoElement + use<> {
        let mini = t.length("radius-mini");
        let (edge, width) = match self.edge {
            Some(edge) => (edge, px(2.0)),
            None => (t.color_at("foreground", 0.15), px(1.0)),
        };
        let base = div().flex_none();
        match self.shape {
            LegendShape::Line => base.w(px(12.0)).h(px(3.0)).rounded(mini).bg(self.ground),
            LegendShape::Diamond => base.square(px(12.0)).child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        let mut brush = Brush::new(window, cx);
                        // as long across as a square of 10 stood on its corner
                        let radius = 10.0 / 2.0 * std::f32::consts::SQRT_2 / 1.2;
                        let mark = TrackMark::Diamond;
                        if self.edge.is_some() {
                            mark.paint(bounds.center(), radius, edge, &mut brush);
                            mark.paint(bounds.center(), radius - 2.4, self.ground, &mut brush);
                        } else {
                            mark.paint(bounds.center(), radius, self.ground, &mut brush);
                        }
                    },
                )
                .size_full(),
            ),
            shape => {
                let (side, radius) = match shape {
                    LegendShape::Point => (px(12.0), px(6.0)),
                    LegendShape::Square => (px(10.0), mini),
                    _ => (px(12.0), mini),
                };
                base.square(side)
                    .when(shape == LegendShape::Square, |one| one.mx(px(1.0)))
                    .rounded(radius)
                    .relative()
                    .bg(self.ground)
                    .when_some(self.hatch, |one, hatch| {
                        one.child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, (), window, _| {
                                    window
                                        .paint_quad(fill(bounds, pattern_slash(hatch, 1.0, 3.0)).corner_radii(radius));
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                    })
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(radius)
                            .border(width)
                            .border_color(edge),
                    )
            }
        }
    }
}

/// The key to the colors of a map. It is in its own card in a corner of the map, or without a frame
/// in a panel that already has one.
///
/// Categories are a list of swatches. A scale with breaks is a ramp in steps with its breaks below
/// it, or the same list with the range of each class as text. On a map narrower than 480, the
/// legend starts as a button that opens it.
#[derive(Clone, IntoElement)]
pub struct MapLegend {
    title: Option<SharedString>,
    description: Option<SharedString>,
    scale: Option<ColorScale>,
    entries: Vec<LegendEntry>,
    listed: bool,
    captions: Option<(SharedString, SharedString)>,
    shape: LegendShape,
    no_data: Option<Option<SharedString>>,
    counts: Vec<usize>,
    no_data_count: Option<usize>,
    framed: bool,
    collapses: bool,
    width: Pixels,
    corner: MapCorner,
}

impl Default for MapLegend {
    fn default() -> Self {
        Self {
            title: None,
            description: None,
            scale: None,
            entries: Vec::new(),
            listed: false,
            captions: None,
            shape: LegendShape::Area,
            no_data: None,
            counts: Vec::new(),
            no_data_count: None,
            framed: true,
            collapses: true,
            width: px(224.0),
            corner: MapCorner::BottomLeft,
        }
    }
}

impl MapLegend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A line below the title, such as the period or the unit.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn scale(mut self, scale: ColorScale) -> Self {
        self.scale = Some(scale);
        self
    }

    /// Lines with their own colors, after the classes of the scale or in place of a scale.
    pub fn entries(mut self, entries: impl IntoIterator<Item = LegendEntry>) -> Self {
        self.entries = entries.into_iter().collect();
        self
    }

    /// Shows each class of a scale with breaks on its own line, in place of the ramp.
    pub fn listed(mut self) -> Self {
        self.listed = true;
        self
    }

    /// The words below the two ends of a ramp, such as "Fewer" and "More".
    pub fn captions(mut self, low: impl Into<SharedString>, high: impl Into<SharedString>) -> Self {
        self.captions = Some((low.into(), high.into()));
        self
    }

    /// The meaning of the swatches. The default is areas.
    pub fn shape(mut self, shape: impl Into<LegendShape>) -> Self {
        self.shape = shape.into();
        self
    }

    /// Adds the swatch for things without a value.
    pub fn no_data(mut self) -> Self {
        self.no_data = Some(None);
        self
    }

    /// The same as `no_data`, with a label other than "No data".
    pub fn no_data_label(mut self, label: impl Into<SharedString>) -> Self {
        self.no_data = Some(Some(label.into()));
        self
    }

    /// The number of things for each line, in the order of the lines.
    pub fn counts(mut self, counts: impl IntoIterator<Item = usize>) -> Self {
        self.counts = counts.into_iter().collect();
        self
    }

    pub fn no_data_count(mut self, count: usize) -> Self {
        self.no_data_count = Some(count);
        self
    }

    /// Whether the legend has its own card.
    pub fn framed(mut self, framed: bool) -> Self {
        self.framed = framed;
        self
    }

    /// Whether the legend starts as a button on a narrow map.
    pub fn collapses(mut self, collapses: bool) -> Self {
        self.collapses = collapses;
        self
    }

    /// The width of the card. The default is 224.
    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = width.into();
        self
    }

    /// The corner of the map for the legend. The default is the bottom left.
    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Its card, with `hide` in its corner.
    fn card(self, hide: Option<IconButton>, t: &Tokens, window: &Window, cx: &App) -> gpui::AnyElement {
        let name = self.title.clone().or_else(|| self.description.clone());
        let headed = name.is_some();
        let labels = self.scale.as_ref().map(|scale| scale.labels(cx)).unwrap_or_default();
        let colors: Vec<MapColor> = self
            .scale
            .as_ref()
            .map(|scale| scale.class_colors().to_vec())
            .unwrap_or_default();
        let marks = self
            .scale
            .as_ref()
            .and_then(|scale| scale.marks(cx))
            .filter(|_| !self.listed);
        let listed = marks.is_none();
        let muted = t.color("muted-foreground");
        let ramp = marks.map(|marks| {
            let classes = colors.len() as f32;
            let last = colors.len() - 1;
            let mini = t.length("radius-mini");
            // in a card, breaks too long to stand beside each other are written every other one, or fewer
            let class = (self.width - px(24.0)) / classes;
            let widest = marks.iter().map(|mark| text_width(mark, TextRole::TwoXs, t, window));
            let widest = widest.fold(px(0.0), Pixels::max) + px(4.0);
            let every = if self.framed {
                (widest / class).ceil().max(1.0) as usize
            } else {
                1
            };
            col()
                .child(
                    row()
                        .id("ramp")
                        .role(Role::Image)
                        .aria_label(labels.join(", "))
                        .relative()
                        .h(px(10.0))
                        .children(colors.iter().enumerate().map(|(nth, color)| {
                            div()
                                .flex_1()
                                .h_full()
                                .bg(color.resolve(t))
                                .when(nth == 0, |one| one.rounded_l(mini))
                                .when(nth == last, |one| one.rounded_r(mini))
                        }))
                        .child(
                            div()
                                .absolute()
                                .inset(px(-1.0))
                                .rounded(mini + px(1.0))
                                .border_1()
                                .border_color(t.color_at("foreground", 0.1)),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .mt(px(4.0))
                        .h(px(16.0))
                        .text_role(t, TextRole::TwoXs)
                        .text_color(muted)
                        .tabular()
                        .children(marks.into_iter().enumerate().step_by(every).map(|(nth, mark)| {
                            // a box as wide as two classes, its middle at the break
                            row()
                                .absolute()
                                .top_0()
                                .left(relative(nth as f32 / classes))
                                .w(relative(2.0 / classes))
                                .justify_center()
                                .whitespace_nowrap()
                                .child(probe(mark.clone()))
                                .child(mark)
                        })),
                )
                .children(self.captions.clone().map(|(low, high)| {
                    row()
                        .justify_between()
                        .text_role(t, TextRole::TwoXs)
                        .text_color(muted)
                        .child(low)
                        .child(high)
                }))
        });
        let classes = labels
            .into_iter()
            .zip(colors)
            .map(|(label, color)| LegendEntry::new(label, color));
        let lines: Vec<LegendEntry> = classes.filter(|_| listed).chain(self.entries).collect();
        let count = |count: Option<usize>| {
            count.map(|count| {
                div()
                    .ml_auto()
                    .pl(px(12.0))
                    .text_color(muted)
                    .tabular()
                    .child(number(count as f64, cx))
            })
        };
        let line = |swatch: Swatch, label: SharedString, how_many: Option<usize>| {
            row()
                .gap(px(8.0))
                .child(swatch.render(t))
                .child(probe(label.clone()))
                .child(div().min_w_0().tabular().child(label))
                .children(count(how_many))
        };
        let no_data = self.no_data.map(|label| {
            let swatch = match self.shape {
                LegendShape::Area => Swatch {
                    ground: t.color("muted"),
                    hatch: Some(no_data_hatch(t)),
                    edge: None,
                    shape: LegendShape::Area,
                },
                shape => Swatch {
                    ground: no_data_point(t),
                    hatch: None,
                    edge: None,
                    shape,
                },
            };
            let label = label.unwrap_or_else(|| word(cx, "mapLegend.noData"));
            line(swatch, label, self.no_data_count).mt(px(if listed { 4.0 } else { 6.0 }))
        });
        let under = headed || !listed;
        let head = headed.then(|| {
            row().items_start().gap(px(4.0)).child(
                col()
                    .flex_1()
                    .min_w_0()
                    .line_height(relative(1.375))
                    .children(
                        self.title
                            .map(|title| div().weight(t, Weight::Medium).child(probe(title.clone())).child(title)),
                    )
                    .children(self.description.map(|words| div().text_color(muted).child(words))),
            )
        });
        // the button hangs in the corner, clear of the first line
        let body = col()
            .id("legend")
            .role(Role::Group)
            .aria_label(name.unwrap_or_else(|| word(cx, "mapLegend.legend")))
            .text_role(t, TextRole::Xs)
            .text_color(t.color("card-foreground"))
            .child(
                row()
                    .items_start()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .children(head)
                            .children(ramp.map(|ramp| ramp.when(headed, |ramp| ramp.mt(px(8.0))))),
                    )
                    .children(hide.map(|hide| div().flex_none().mt(px(-4.0)).mr(px(-6.0)).ml(px(4.0)).child(hide))),
            )
            .when(!lines.is_empty(), |body| {
                body.child(col().gap(px(4.0)).when(under, |list| list.mt(px(8.0))).children(
                    lines.into_iter().enumerate().map(|(nth, one)| {
                        let swatch = one.swatch(one.shape.unwrap_or(self.shape), t);
                        line(swatch, one.label, self.counts.get(nth).copied())
                    }),
                ))
            })
            .children(no_data);
        if !self.framed {
            return body.into_any_element();
        }
        let look = Paint {
            ground: Some(t.color_at("card", 0.95)),
            ring: Some((t.color_at("foreground", 0.1), px(1.0))),
            ..Paint::default()
        };
        plate(look, t.radius("surface"), t)
            .w(self.width)
            .px(px(12.0))
            .py(px(10.0))
            .child(body)
            .into_any_element()
    }
}

impl RenderOnce for MapLegend {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        self.card(None, &t, window, cx)
    }
}

impl MapPart for MapLegend {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let corner = self.corner;
        let narrow = self.framed && self.collapses && frame.map.bounds.size.width < px(NARROW);
        if !narrow {
            return Drawn::new().corner(corner, self.card(None, &frame.t, window, cx));
        }
        let opened = window.use_keyed_state("legend", cx, |_, _| false);
        let open = *opened.read(cx);
        let turn = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            opened.update(cx, |opened, cx| {
                *opened = !open;
                cx.notify();
            })
        };
        if open {
            let hide = IconButton::new("hide", icons::X, word(cx, "mapLegend.hide"))
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Xs)
                .no_tooltip()
                .on_click(turn);
            return Drawn::new().corner(corner, self.card(Some(hide), &frame.t, window, cx));
        }
        let name = self.title.unwrap_or_else(|| word(cx, "mapLegend.legend"));
        let button = Button::new("show", name)
            .outline()
            .size(ControlSize::Sm)
            .icon(icons::LIST)
            .on_click(turn);
        let t = &frame.t;
        let ground = Paint {
            ground: Some(t.color("card")),
            ..Paint::default()
        };
        Drawn::new().corner(corner, plate(ground, ControlSize::Sm.radius(t), t).child(button))
    }
}
