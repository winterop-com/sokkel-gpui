//! The colors for values on a map: categories, or classes between breaks in a ramp of one or two
//! hues.

use std::rc::Rc;

use gpui::{App, Hsla, SharedString};
use sokkel_gpui::numbers::number_to;
use sokkel_gpui::{Tokens, locale, mix_oklab, word};

/// A color on a map: the name of a token, which is resolved again for each theme, or the app's own
/// color.
#[derive(Clone, Debug, PartialEq)]
pub enum MapColor {
    Token(SharedString),
    Own(Hsla),
    /// A mix of the two colors, as on the web. The number is the share of the first color.
    Mixed(Box<MapColor>, Box<MapColor>, f32),
}

impl MapColor {
    pub fn mixed(self, share: f32, over: impl Into<Self>) -> Self {
        Self::Mixed(Box::new(self), Box::new(over.into()), share)
    }

    /// The color in a theme. The name can come from the data of an app. For a name that is not in
    /// the theme, the color is the muted text color.
    pub fn resolve(&self, t: &Tokens) -> Hsla {
        match self {
            Self::Token(name) => t.try_color(name).unwrap_or_else(|| t.color("muted-foreground")),
            Self::Own(color) => *color,
            Self::Mixed(color, over, share) => mix_oklab(color.resolve(t), over.resolve(t), *share),
        }
    }
}

impl From<&'static str> for MapColor {
    fn from(token: &'static str) -> Self {
        Self::Token(token.into())
    }
}

impl From<SharedString> for MapColor {
    fn from(token: SharedString) -> Self {
        Self::Token(token)
    }
}

impl From<Hsla> for MapColor {
    fn from(color: Hsla) -> Self {
        Self::Own(color)
    }
}

/// The value that sets the color of a thing on the map: a number, a category, or no value.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum MapValue {
    #[default]
    None,
    Number(f64),
    Category(SharedString),
}

impl From<f64> for MapValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<&'static str> for MapValue {
    fn from(value: &'static str) -> Self {
        Self::Category(value.into())
    }
}

impl From<SharedString> for MapValue {
    fn from(value: SharedString) -> Self {
        Self::Category(value)
    }
}

impl<T: Into<MapValue>> From<Option<T>> for MapValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::None, Into::into)
    }
}

type Write = Rc<dyn Fn(f64) -> String>;

#[derive(Clone)]
enum Kind {
    /// The value each matches, and what it is called.
    Categories(Vec<(SharedString, SharedString)>),
    /// Ascending; a value at a break is above it.
    Classes { breaks: Vec<f64>, format: Option<Write> },
}

/// The color for each value. The colors follow the theme.
#[derive(Clone)]
pub struct ColorScale {
    kind: Kind,
    colors: Vec<MapColor>,
}

const CATEGORY_COLORS: [&str; 5] = ["chart-1", "chart-2", "chart-3", "chart-4", "chart-5"];

/// A step from 0 to 1 along a ramp of one hue: from near the card through the hue and on toward the
/// foreground, so a higher class always stands further from the ground.
fn ramp(hue: MapColor, step: f32) -> MapColor {
    if step <= 0.7 {
        hue.mixed((26.0 + 74.0 * step / 0.7).round() / 100.0, "card")
    } else {
        hue.mixed(1.0 - (35.0 * (step - 0.7) / 0.3).round() / 100.0, "foreground")
    }
}

impl ColorScale {
    /// Categories with names: the value of each, its name and its color.
    pub fn categories<V, L, C>(categories: impl IntoIterator<Item = (V, L, C)>) -> Self
    where
        V: Into<SharedString>,
        L: Into<SharedString>,
        C: Into<MapColor>,
    {
        let (names, colors) = categories
            .into_iter()
            .map(|(value, label, color)| ((value.into(), label.into()), color.into()))
            .unzip();
        Self {
            kind: Kind::Categories(names),
            colors,
        }
    }

    /// Categories with names, in the chart colors in their order.
    pub fn plain_categories<V, L>(categories: impl IntoIterator<Item = (V, L)>) -> Self
    where
        V: Into<SharedString>,
        L: Into<SharedString>,
    {
        let colors = CATEGORY_COLORS.into_iter().cycle();
        Self::categories(
            categories
                .into_iter()
                .zip(colors)
                .map(|((value, label), color)| (value, label, color)),
        )
    }

    /// Classes between ascending breaks, in a ramp of one hue. There is one class more than there
    /// are breaks.
    pub fn sequential(breaks: impl IntoIterator<Item = f64>, hue: impl Into<MapColor>) -> Self {
        let hue = hue.into();
        Self::classes(breaks, |breaks| {
            let last = breaks.len().max(1) as f32;
            let step = |nth: usize| if breaks.is_empty() { 1.0 } else { nth as f32 / last };
            (0..=breaks.len()).map(|nth| ramp(hue.clone(), step(nth))).collect()
        })
    }

    /// Classes in two hues that start from a neutral class around `midpoint`. The classes below it
    /// are a ramp in `low`, and the classes above it are a ramp in `high`.
    pub fn diverging(
        breaks: impl IntoIterator<Item = f64>,
        midpoint: f64,
        low: impl Into<MapColor>,
        high: impl Into<MapColor>,
    ) -> Self {
        let (low, high) = (low.into(), high.into());
        Self::classes(breaks, |breaks| {
            let below = breaks.iter().filter(|at| **at <= midpoint).count();
            let above = breaks.iter().filter(|at| **at >= midpoint).count();
            let classes = breaks.len() + 1;
            let share = |nth: usize, of: usize| 0.25 + 0.75 * nth as f32 / of as f32;
            (0..classes)
                .map(|nth| {
                    if nth < below {
                        ramp(low.clone(), share(below - nth, below))
                    } else if nth >= classes - above {
                        ramp(high.clone(), share(nth + above + 1 - classes, above))
                    } else {
                        MapColor::from("muted-foreground").mixed(0.36, "card")
                    }
                })
                .collect()
        })
    }

    fn classes(breaks: impl IntoIterator<Item = f64>, colors: impl FnOnce(&[f64]) -> Vec<MapColor>) -> Self {
        let mut breaks: Vec<f64> = breaks.into_iter().filter(|at| at.is_finite()).collect();
        breaks.sort_by(f64::total_cmp);
        Self {
            colors: colors(&breaks),
            kind: Kind::Classes { breaks, format: None },
        }
    }

    /// The app's own colors for the classes, in their order. If there are fewer colors than
    /// classes, the others keep the colors of the ramp.
    pub fn colors<C: Into<MapColor>>(mut self, colors: impl IntoIterator<Item = C>) -> Self {
        for (own, color) in self.colors.iter_mut().zip(colors) {
            *own = color.into();
        }
        self
    }

    /// Sets the format of a break. The default has groups of thousands and a maximum of one
    /// decimal.
    pub fn format(mut self, write: impl Fn(f64) -> String + 'static) -> Self {
        if let Kind::Classes { format, .. } = &mut self.kind {
            *format = Some(Rc::new(write));
        }
        self
    }

    /// The class of a value. It is `None` when the scale has no color for the value.
    pub fn class_of(&self, value: &MapValue) -> Option<usize> {
        match (&self.kind, value) {
            (Kind::Categories(names), MapValue::Category(value)) => names.iter().position(|(one, _)| one == value),
            (Kind::Classes { breaks, .. }, MapValue::Number(value)) if !value.is_nan() => {
                Some(breaks.iter().take_while(|at| value >= at).count())
            }
            _ => None,
        }
    }

    /// Whether every value falls in the same class of another scale.
    pub(crate) fn classes_as(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (Kind::Categories(names), Kind::Categories(others)) => names == others,
            (Kind::Classes { breaks, .. }, Kind::Classes { breaks: others, .. }) => breaks == others,
            _ => false,
        }
    }

    /// The color of a value.
    pub fn color_of(&self, value: &MapValue) -> Option<MapColor> {
        self.class_of(value).map(|class| self.colors[class].clone())
    }

    /// The color of every class, in the order of the classes.
    pub fn class_colors(&self) -> &[MapColor] {
        &self.colors
    }

    /// The number of values in each class, and the number without a class.
    pub fn counts<'a>(&self, values: impl IntoIterator<Item = &'a MapValue>) -> (Vec<usize>, usize) {
        let (mut counts, mut none) = (vec![0; self.colors.len()], 0);
        for value in values {
            match self.class_of(value) {
                Some(class) => counts[class] += 1,
                None => none += 1,
            }
        }
        (counts, none)
    }

    /// The text of each class: "Below 200", "200 – 260", "380 and above", or the name of a
    /// category.
    pub fn labels(&self, cx: &App) -> Vec<SharedString> {
        let (breaks, format) = match &self.kind {
            Kind::Categories(names) => return names.iter().map(|(_, label)| label.clone()).collect(),
            Kind::Classes { breaks, format } => (breaks, format),
        };
        let format = |at: f64| written(format.as_ref(), at, cx);
        let (Some(first), Some(last)) = (breaks.first(), breaks.last()) else {
            return vec![word(cx, "class.all")];
        };
        let between = breaks
            .windows(2)
            .map(|pair| format!("{} \u{2013} {}", format(pair[0]), format(pair[1])));
        std::iter::once(format!("{} {}", word(cx, "class.below"), format(*first)))
            .chain(between)
            .chain([format!("{} {}", format(*last), word(cx, "class.above"))])
            .map(Into::into)
            .collect()
    }

    /// The breaks as they are written under a ramp; none for categories.
    pub(crate) fn marks(&self, cx: &App) -> Option<Vec<SharedString>> {
        match &self.kind {
            Kind::Categories(_) => None,
            Kind::Classes { breaks, format } => {
                let mark = |at: &f64| written(format.as_ref(), *at, cx).into();
                Some(breaks.iter().map(mark).collect())
            }
        }
    }
}

/// A break as the scale writes it, or as the app's locale does.
fn written(format: Option<&Write>, at: f64, cx: &App) -> String {
    match format {
        Some(write) => write(at),
        None => number_to(at, 0..=1, locale(cx)),
    }
}

/// What an area with no value is drawn in: the hatch, on the muted ground.
pub(crate) fn no_data_hatch(t: &Tokens) -> Hsla {
    mix_oklab(t.color("muted-foreground"), t.color("muted"), 0.55)
}

/// What a point with no value is drawn in.
pub(crate) fn no_data_point(t: &Tokens) -> Hsla {
    mix_oklab(t.color("muted-foreground"), t.color("card"), 0.6)
}

/// The look of plain areas: the selected area, the areas highlighted with it, and the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaEmphasis {
    Selected,
    Highlighted,
    Plain,
}

impl AreaEmphasis {
    /// The color its areas are washed in, and how much of it.
    pub(crate) fn wash(self) -> (&'static str, f32) {
        match self {
            Self::Selected => ("map-selection", 0.3),
            Self::Highlighted => ("map-highlight", 0.16),
            Self::Plain => ("muted-foreground", 0.07),
        }
    }

    /// The color of its line.
    pub(crate) fn line(self) -> MapColor {
        match self {
            Self::Plain => MapColor::from("muted-foreground").mixed(0.7, "card"),
            _ => self.wash().0.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_at_a_break_is_above_it() {
        let scale = ColorScale::sequential([10.0, 20.0], "chart-2");
        let class = |value: f64| scale.class_of(&value.into());
        assert_eq!([class(9.9), class(10.0), class(25.0)], [Some(0), Some(1), Some(2)]);
        assert_eq!(class(f64::NAN), None);
        assert_eq!(scale.class_of(&MapValue::None), None);
        assert_eq!(scale.class_of(&"high".into()), None);
        let values = [5.0, 15.0, 15.5].map(MapValue::from);
        assert_eq!(scale.counts(values.iter().chain([&MapValue::None])), (vec![1, 2, 0], 1));
    }

    #[test]
    fn a_ramp_runs_from_the_card_through_the_hue_toward_the_ink() {
        let scale = ColorScale::sequential([1.0, 2.0, 3.0, 4.0], "chart-2");
        let hue = || MapColor::from("chart-2");
        assert_eq!(scale.class_colors()[0], hue().mixed(0.26, "card"));
        assert_eq!(scale.class_colors()[4], hue().mixed(0.65, "foreground"));
        assert_eq!(ColorScale::sequential([], "chart-2").class_colors().len(), 1);
    }

    #[test]
    fn a_diverging_scale_is_neutral_round_its_midpoint() {
        let scale = ColorScale::diverging([-10.0, -2.0, 2.0, 10.0], 0.0, "chart-2", "chart-5");
        let colors = scale.class_colors();
        assert_eq!(colors[2], MapColor::from("muted-foreground").mixed(0.36, "card"));
        assert_eq!(colors[0], ramp("chart-2".into(), 1.0));
        assert_eq!(colors[1], ramp("chart-2".into(), 0.625));
        assert_eq!(colors[4], ramp("chart-5".into(), 1.0));
        // a break at the midpoint leaves no class that holds it
        let sharp = ColorScale::diverging([0.0], 0.0, "chart-2", "chart-5");
        assert_eq!(sharp.class_colors()[0], ramp("chart-2".into(), 1.0));
        assert_eq!(sharp.class_colors()[1], ramp("chart-5".into(), 1.0));
    }

    #[test]
    fn categories_take_the_chart_colors_in_turn() {
        let scale = ColorScale::plain_categories([("a", "A"), ("b", "B")]);
        assert_eq!(scale.color_of(&"b".into()), Some("chart-2".into()));
        assert_eq!(scale.color_of(&"c".into()), None);
    }
}
