//! What a tracked thing is, as a map draws it (sokkel-design `parts/track-glyph`).

use gpui::{
    App, LineJoin, Path, PathBuilder, PathStyle, Pixels, Point, Role, SharedString, StrokeOptions, Window, canvas, div,
    point, prelude::*, px,
};
use serde::{Deserialize, Serialize};

use crate::{PaintExt, TrackAffiliation, tokens, word};

/// What a track is, which picks its glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    Vessel,
    Aircraft,
    Vehicle,
    Sensor,
    Satellite,
    Other,
}

impl TrackKind {
    /// Every kind, in the order a filter lists them.
    pub const ALL: [Self; 6] = [
        Self::Vessel,
        Self::Aircraft,
        Self::Vehicle,
        Self::Sensor,
        Self::Satellite,
        Self::Other,
    ];

    /// The kind's outline pointing north, as the points of a polygon in a 48 square. A sensor has none; it is a ring around a dot.
    pub fn outline(self) -> &'static [[f32; 2]] {
        match self {
            // a hull: a pointed bow, straight sides and a narrower stern
            Self::Vessel => &[
                [24.0, 4.0],
                [35.0, 17.0],
                [35.0, 37.0],
                [30.0, 44.0],
                [18.0, 44.0],
                [13.0, 37.0],
                [13.0, 17.0],
            ],
            // an arrowhead with a notched tail
            Self::Aircraft => &[[24.0, 4.0], [41.0, 43.0], [24.0, 34.0], [7.0, 43.0]],
            // a box with a point on its front
            Self::Vehicle => &[
                [24.0, 5.0],
                [31.0, 13.0],
                [36.0, 13.0],
                [36.0, 43.0],
                [12.0, 43.0],
                [12.0, 13.0],
                [17.0, 13.0],
            ],
            // a body with a pointed nose between two solar panels, each on a short arm
            Self::Satellite => &[
                [24.0, 4.0],
                [29.0, 11.0],
                [29.0, 22.0],
                [34.0, 22.0],
                [34.0, 16.0],
                [46.0, 16.0],
                [46.0, 32.0],
                [34.0, 32.0],
                [34.0, 26.0],
                [29.0, 26.0],
                [29.0, 40.0],
                [19.0, 40.0],
                [19.0, 26.0],
                [14.0, 26.0],
                [14.0, 32.0],
                [2.0, 32.0],
                [2.0, 16.0],
                [14.0, 16.0],
                [14.0, 22.0],
                [19.0, 22.0],
                [19.0, 11.0],
            ],
            // a plain triangle
            Self::Other => &[[24.0, 6.0], [40.0, 41.0], [8.0, 41.0]],
            Self::Sensor => &[],
        }
    }

    /// The kind's shape `side` wide around `center`, turned `heading` degrees clockwise from north;
    /// a sensor never turns.
    pub fn path(self, center: Point<Pixels>, side: Pixels, heading: f32) -> Option<Path> {
        self.trace(PathBuilder::fill(), center, side, heading)
    }

    /// The same shape's edge, `width` out from it, to lay under it as a halo.
    pub fn halo(self, center: Point<Pixels>, side: Pixels, heading: f32, width: Pixels) -> Option<Path> {
        let edge = StrokeOptions {
            line_width: (width * 2.0).as_f32(),
            line_join: LineJoin::Round,
            ..StrokeOptions::default()
        };
        let path = PathBuilder::fill().with_style(PathStyle::Stroke(edge));
        self.trace(path, center, side, heading)
    }

    fn trace(self, mut path: PathBuilder, center: Point<Pixels>, side: Pixels, heading: f32) -> Option<Path> {
        let unit = side / 48.0;
        if self == Self::Sensor {
            // a ring 5 wide around a dot: circles in circles, filled in turn
            for radius in [16.5, 11.5, 4.5] {
                let radius = unit * radius;
                let radii = point(radius, radius);
                path.move_to(center - point(radius, px(0.0)));
                path.arc_to(radii, px(0.0), false, true, center + point(radius, px(0.0)));
                path.arc_to(radii, px(0.0), false, true, center - point(radius, px(0.0)));
                path.close();
            }
            return path.build().ok();
        }
        let (sin, cos) = heading.to_radians().sin_cos();
        let points: Vec<_> = self
            .outline()
            .iter()
            .map(|[x, y]| (x - 24.0, y - 24.0))
            .map(|(x, y)| center + point(unit * (x * cos - y * sin), unit * (x * sin + y * cos)))
            .collect();
        path.add_polygon(&points, true);
        path.build().ok()
    }

    /// What it is called.
    pub fn name(self, cx: &App) -> SharedString {
        word(
            cx,
            match self {
                Self::Vessel => "trackNames.vessel",
                Self::Aircraft => "trackNames.aircraft",
                Self::Vehicle => "trackNames.vehicle",
                Self::Sensor => "trackNames.sensor",
                Self::Satellite => "trackNames.satellite",
                Self::Other => "trackNames.other",
            },
        )
    }
}

/// How big a glyph is: 14 beside small text, 16 in a line of text, 20 leading a card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackGlyphSize {
    Sm,
    #[default]
    Md,
    Lg,
}

impl TrackGlyphSize {
    /// The square's side.
    pub fn side(self) -> Pixels {
        px(match self {
            Self::Sm => 14.0,
            Self::Md => 16.0,
            Self::Lg => 20.0,
        })
    }
}

/// What an affiliation is called.
pub fn affiliation_name(affiliation: TrackAffiliation, cx: &App) -> SharedString {
    word(
        cx,
        match affiliation {
            TrackAffiliation::Friend => "trackNames.friend",
            TrackAffiliation::Hostile => "trackNames.hostile",
            TrackAffiliation::Neutral => "trackNames.neutral",
            TrackAffiliation::Unknown => "trackNames.unknown",
            TrackAffiliation::Pending => "trackNames.pending",
        },
    )
}

/// A track named by its affiliation and kind ("Hostile vessel"), or by its kind alone.
pub fn track_name(kind: TrackKind, affiliation: Option<TrackAffiliation>, cx: &App) -> SharedString {
    match affiliation {
        Some(affiliation) => format!("{} {}", affiliation_name(affiliation, cx), kind.name(cx).to_lowercase()).into(),
        None => kind.name(cx),
    }
}

enum Label {
    Text(SharedString),
    Named,
}

/// The kind's shape filled in the affiliation's color and turned to the heading, so a list, a card
/// and a task's line show a track as the map does. Decoration, unless it is labelled.
#[derive(IntoElement)]
pub struct TrackGlyph {
    kind: TrackKind,
    affiliation: Option<TrackAffiliation>,
    heading: Option<f32>,
    size: TrackGlyphSize,
    label: Option<Label>,
}

impl TrackGlyph {
    pub fn new(kind: TrackKind) -> Self {
        Self {
            kind,
            affiliation: None,
            heading: None,
            size: TrackGlyphSize::default(),
            label: None,
        }
    }

    /// Fills it in the affiliation's color; without one it takes the ink around it.
    pub fn affiliation(mut self, affiliation: impl Into<Option<TrackAffiliation>>) -> Self {
        self.affiliation = affiliation.into();
        self
    }

    /// Which way it points, in degrees clockwise from north.
    pub fn heading(mut self, degrees: impl Into<Option<f32>>) -> Self {
        self.heading = degrees.into().filter(|degrees| degrees.is_finite());
        self
    }

    pub fn size(mut self, size: TrackGlyphSize) -> Self {
        self.size = size;
        self
    }

    /// Names it as an image.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(Label::Text(label.into()));
        self
    }

    /// Names it as an image by its affiliation and kind ("Hostile vessel").
    pub fn named(mut self) -> Self {
        self.label = Some(Label::Named);
        self
    }
}

impl RenderOnce for TrackGlyph {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let ink = match self.affiliation {
            Some(TrackAffiliation::Friend) => t.paint("track-glyph.base.rest.shape").ground,
            Some(affiliation) => Some(t.color(affiliation.token())),
            None => None,
        };
        let name = self.label.map(|label| match label {
            Label::Text(text) => text,
            Label::Named => track_name(self.kind, self.affiliation, cx),
        });
        let (kind, heading) = (self.kind, self.heading.unwrap_or(0.0));
        let shape = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let ink = ink.unwrap_or(window.text_style().color);
                if let Some(path) = kind.path(bounds.center(), bounds.size.width, heading) {
                    window.paint_path(path, ink);
                }
            },
        )
        .size_full();
        let glyph = div().square(self.size.side()).child(shape);
        match name {
            Some(name) => glyph
                .id(name.clone())
                .role(Role::Image)
                .aria_label(name)
                .into_any_element(),
            None => glyph.into_any_element(),
        }
    }
}
