//! Bars with labels (after sokkel-ui's `BarList`, which has no spec). They compare the sizes of a few things.

use std::rc::Rc;

use gpui::{App, ElementId, Hsla, Role, SharedString, Window, div, prelude::*, px, relative};

use super::pieces::{Lettering, whole};
use crate::widgets::values::Change;
use crate::{TextExt, TextRole, Weight, col, numbers::locale_number, probe, row, text_width, tokens};

/// One bar: its label and its value.
#[derive(Clone, Debug)]
pub struct BarItem {
    id: SharedString,
    label: SharedString,
    value: f64,
    chosen: bool,
    note: Option<SharedString>,
}

impl BarItem {
    pub fn new(label: impl Into<SharedString>, value: f64) -> Self {
        let label = label.into();
        Self {
            id: label.clone(),
            label,
            value,
            chosen: false,
            note: None,
        }
    }

    /// The id of the bar for [`BarList::active`]. The default is its label.
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = id.into();
        self
    }

    /// Marks the bar as the answer, with the accent color.
    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }

    /// Text after the value, such as the counts behind a share.
    pub fn note(mut self, note: impl Into<Option<SharedString>>) -> Self {
        self.note = note.into();
        self
    }
}

type Format = Rc<dyn Fn(f64) -> SharedString>;

/// The list of bars. Each value is a share from 0 to 1 and shows as a percent, unless [`BarList::max`] sets the value
/// of a full bar. The labels, the bars and the values each have their own column.
#[derive(IntoElement)]
pub struct BarList {
    id: ElementId,
    label: SharedString,
    bars: Vec<BarItem>,
    max: Option<f64>,
    format: Option<Format>,
    active: Option<SharedString>,
    hover: Option<Change<Option<SharedString>>>,
}

impl BarList {
    /// `label` is the name of the list for a screen reader.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        bars: impl IntoIterator<Item = BarItem>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            bars: bars.into_iter().collect(),
            max: None,
            format: None,
            active: None,
            hover: None,
        }
    }

    /// The value of a full bar, for values in any unit.
    pub fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }

    /// The text for a value.
    pub fn format<S: Into<SharedString>>(mut self, format: impl Fn(f64) -> S + 'static) -> Self {
        self.format = Some(Rc::new(move |value| format(value).into()));
        self
    }

    /// The bar with a light tint behind it. An example is the bar for the place beside the list that the pointer is on.
    pub fn active(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.active = id.into();
        self
    }

    /// Called with the bar below the pointer, and with `None` when the pointer leaves.
    pub fn on_active_change(mut self, hover: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.hover = Some(Rc::new(hover));
        self
    }
}

/// How much of a full bar a value is, 0 to 1.
fn share(value: f64, max: Option<f64>) -> f32 {
    let full = max.filter(|max| *max > 0.0).unwrap_or(1.0);
    let share = value / full;
    if share.is_finite() {
        share.clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

impl RenderOnce for BarList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let max = self.max;
        let format = self.format.unwrap_or_else(|| {
            Rc::new(move |value| {
                if max.is_some() {
                    locale_number(value).into()
                } else {
                    format!("{}%", locale_number((value * 100.0).round())).into()
                }
            })
        });
        let values: Vec<SharedString> = self.bars.iter().map(|bar| format(bar.value)).collect();
        // a chosen bar's words are heavier, and wider
        let medium = |role: TextRole, words: &SharedString| {
            let mut spec = t.role(role);
            spec.weight = t.weight(Weight::Medium);
            spec.width(words, &t, window)
        };
        let widest = |widths: &mut dyn Iterator<Item = gpui::Pixels>| widths.fold(px(0.0), gpui::Pixels::max);
        let labels = widest(&mut self.bars.iter().map(|bar| medium(TextRole::Body, &bar.label)));
        let figures = widest(&mut values.iter().map(|value| medium(TextRole::Xs, value)));
        let notes = widest(
            &mut self
                .bars
                .iter()
                .filter_map(|bar| bar.note.as_ref())
                .map(|note| text_width(note, TextRole::Xs, &t, window)),
        );
        let quiet = t.color("muted-foreground");
        let radius = t.radius("mini");
        let rows: Vec<_> = self
            .bars
            .into_iter()
            .zip(values)
            .map(|(bar, value)| {
                let ink: Hsla = if bar.chosen { t.color("foreground") } else { quiet };
                let words = |words: gpui::Div| {
                    words
                        .text_color(ink)
                        .when(bar.chosen, |words| words.weight(&t, Weight::Medium))
                };
                let fill = if bar.chosen {
                    t.color("primary")
                } else {
                    t.color_at("muted-foreground", 0.75)
                };
                let said = [Some(bar.label.clone()), Some(value.clone()), bar.note.clone()];
                let said = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
                let at = |piece: &str| ElementId::from((self.id.clone(), format!("{piece}-{}", bar.id)));
                let mut spec = t.role(TextRole::Body);
                if bar.chosen {
                    spec.weight = t.weight(Weight::Medium);
                }
                let label = words(div().text_role(&t, TextRole::Body))
                    .id("label")
                    .flex_initial()
                    .w(labels)
                    .min_w_0()
                    .truncate()
                    .child(bar.label.clone());
                let label = whole(at("label"), &bar.label, Lettering::sans(spec, &t), 1, label, window, cx);
                let note = (notes > px(0.0)).then(|| {
                    let words = bar.note.clone().unwrap_or_default();
                    let note = div()
                        .id("note")
                        .flex_initial()
                        .w(notes)
                        .min_w_0()
                        .truncate()
                        .text_role(&t, TextRole::Xs)
                        .tabular()
                        .text_color(quiet)
                        .child(words.clone());
                    let face = Lettering::sans(t.role(TextRole::Xs), &t);
                    whole(at("note"), &words, face, 1, note, window, cx)
                });
                let hover = self.hover.clone().map(|hover| (hover, bar.id.clone()));
                row()
                    .id(bar.id.clone())
                    .role(Role::ListItem)
                    .aria_label(said)
                    .relative()
                    .gap(px(12.0))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(radius)
                    .when(self.active.as_ref() == Some(&bar.id), |line| line.bg(t.color("hover")))
                    .when_some(hover, |line, (hover, id)| {
                        line.on_hover(move |on, window, cx| hover(&on.then(|| id.clone()), window, cx))
                    })
                    .child(probe(bar.label))
                    .child(label)
                    .child(
                        div()
                            .flex_1()
                            .min_w(relative(0.4))
                            .h(px(6.0))
                            .rounded(radius)
                            .overflow_hidden()
                            .bg(t.color("muted"))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(share(bar.value, max)))
                                    .rounded(radius)
                                    .bg(fill),
                            ),
                    )
                    .child(
                        words(div().text_role(&t, TextRole::Xs))
                            .flex_none()
                            .w(figures)
                            .tabular()
                            .text_right()
                            .child(value),
                    )
                    .children(note)
            })
            .collect();
        col()
            .id(self.id)
            .role(Role::List)
            .aria_label(self.label)
            .w_full()
            .min_w_0()
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_is_held_between_none_and_full() {
        assert_eq!(share(0.25, None), 0.25);
        assert_eq!(share(3.0, Some(4.0)), 0.75);
        assert_eq!(share(9.0, Some(4.0)), 1.0);
        assert_eq!((share(-1.0, None), share(f64::NAN, None)), (0.0, 0.0));
        assert_eq!(share(0.5, Some(0.0)), 0.5, "no scale at all is a share");
    }
}
