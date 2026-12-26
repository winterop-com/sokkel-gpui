//! Description list (sokkel-design `parts/description-list`): facts about one thing, as terms and values.

use gpui::{AnyElement, App, Div, Pixels, SharedString, Window, div, prelude::*, px, relative};

use crate::{PaintExt, TextExt, TextRole, Tokens, code_width, col, row, text_width, tokens};

/// One fact: its term and its value.
pub struct Fact {
    term: SharedString,
    value: Option<FactValue>,
    code: bool,
    code_term: bool,
    numeric: bool,
    wide: bool,
}

enum FactValue {
    Text(SharedString),
    Element(AnyElement),
    Edit(AnyElement),
}

impl Fact {
    pub fn new(term: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self::with(term, Some(FactValue::Text(value.into())))
    }

    /// A fact without a value: a muted dash.
    pub fn missing(term: impl Into<SharedString>) -> Self {
        Self::with(term, None)
    }

    /// A component of its own for the value, such as a chip.
    pub fn element(term: impl Into<SharedString>, value: impl IntoElement) -> Self {
        Self::with(term, Some(FactValue::Element(value.into_any_element())))
    }

    /// An [`crate::InlineEdit`], or an [`crate::InlineValue`] beside others. Its box extends into the gap, so its words
    /// start at the same place as those of a plain value.
    pub fn edit(term: impl Into<SharedString>, value: impl IntoElement) -> Self {
        Self::with(term, Some(FactValue::Edit(value.into_any_element())))
    }

    fn with(term: impl Into<SharedString>, value: Option<FactValue>) -> Self {
        Self {
            term: term.into(),
            value,
            code: false,
            code_term: false,
            numeric: false,
            wide: false,
        }
    }

    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }

    /// Shows the term in the code face, as for the name of a parameter.
    pub fn code_term(mut self) -> Self {
        self.code_term = true;
        self
    }

    pub fn numeric(mut self) -> Self {
        self.numeric = true;
        self
    }

    /// Uses the full width of the list, with the value below the term.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FactLayout {
    /// Each term in a column beside its value.
    #[default]
    Side,
    /// Each term above its value.
    Stacked,
    /// The pairs one after the other, in a line that wraps.
    Row,
}

/// The width of the column of terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TermWidth {
    Fixed(Pixels),
    /// As wide as the longest term, at most 40 percent of the list.
    Auto,
}

#[derive(IntoElement)]
pub struct DescriptionList {
    facts: Vec<Fact>,
    layout: FactLayout,
    columns: usize,
    term: TermWidth,
    small: bool,
}

impl DescriptionList {
    pub fn new(facts: impl IntoIterator<Item = Fact>) -> Self {
        Self {
            facts: facts.into_iter().collect(),
            layout: FactLayout::default(),
            columns: 1,
            term: TermWidth::Fixed(px(96.0)),
            small: false,
        }
    }

    pub fn layout(mut self, layout: FactLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Shows two pairs in each row, and one below 768.
    pub fn two_columns(mut self) -> Self {
        self.columns = 2;
        self
    }

    pub fn term_width(mut self, width: TermWidth) -> Self {
        self.term = width;
        self
    }

    /// For a narrow inspector.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
}

impl RenderOnce for DescriptionList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let small = self.small;
        let size = |regular: f32, tight: f32| px(if small { tight } else { regular });
        let text = if small { TextRole::Xs } else { TextRole::Sm };
        let beside = self.layout != FactLayout::Stacked;
        let columns = if t.phone { 1 } else { self.columns };
        let widest = match self.term {
            TermWidth::Fixed(width) => width,
            TermWidth::Auto => {
                let terms = self.facts.iter().filter(|fact| !fact.wide);
                let widths = terms.map(|fact| {
                    let measure = if fact.code_term { code_width } else { text_width };
                    measure(&fact.term, TextRole::Xs, &t, window).ceil()
                });
                widths.fold(px(0.0), Pixels::max)
            }
        };
        // a term's smaller line stands on its value's baseline
        let down = t.role(text).baseline() - t.role(TextRole::Xs).baseline();
        // an edit's first line stands in the middle of a control
        let control = t.target(t.density("control")) - px(t.role(TextRole::Body).line_height);
        let pair = |fact: Fact| {
            let side = beside && !fact.wide;
            let edit = matches!(fact.value, Some(FactValue::Edit(_)));
            let down = if edit { down + control / 2.0 } else { down };
            let term = div()
                .text_role(&t, TextRole::Xs)
                .paint(t.paint("description-list.base.rest.term"))
                .when(side, |el| el.flex_none().pt(down))
                .when(side && self.layout == FactLayout::Side, |el| {
                    el.w(widest)
                        .when(self.term == TermWidth::Auto, |el| el.max_w(relative(0.4)))
                })
                .when(fact.code_term, |el| el.code_role(&t, TextRole::Xs))
                .child(fact.term.clone());
            let value = value(fact, text, &t);
            match (self.layout, side) {
                (FactLayout::Row, true) => row().items_start().gap(px(6.0)).child(term).child(value),
                (_, true) => row()
                    .items_start()
                    .gap(size(12.0, 8.0))
                    .child(term)
                    .child(value.flex_1()),
                _ => col().gap(px(2.0)).child(term).child(value),
            }
            .min_w_0()
        };
        let list = col().w_full().min_w_0().text_role(&t, text);
        if self.layout == FactLayout::Row {
            let pairs: Vec<Div> = self.facts.into_iter().map(pair).collect();
            let line = row()
                .items_start()
                .flex_wrap()
                .gap_x(size(20.0, 16.0))
                .gap_y(size(4.0, 2.0));
            return list.child(line.children(pairs));
        }
        // a wide one is a line of its own, a short line is filled up
        let mut lines: Vec<(bool, Vec<Div>)> = Vec::new();
        for fact in self.facts {
            let wide = fact.wide;
            let pair = pair(fact).flex_1();
            match lines.last_mut() {
                Some((false, line)) if !wide && line.len() < columns => line.push(pair),
                _ => lines.push((wide, vec![pair])),
            }
        }
        let gap = size(24.0, 16.0);
        list.gap(size(8.0, 4.0)).children(lines.into_iter().map(|(wide, line)| {
            let short = if wide { 0 } else { columns - line.len() };
            row()
                .items_start()
                .gap(gap)
                .children(line)
                .children((0..short).map(|_| div().flex_1()))
        }))
    }
}

fn value(fact: Fact, role: TextRole, t: &Tokens) -> Div {
    let el = div().min_w_0();
    match fact.value {
        None => el
            .paint(t.paint("description-list.base.missing.value"))
            .child("\u{2013}"),
        Some(FactValue::Element(element)) => el.flex().when(fact.code, |el| el.code_role(t, role)).child(element),
        Some(FactValue::Edit(element)) => el.flex().ml(px(-11.0)).child(element),
        Some(FactValue::Text(text)) => el
            .when(fact.code, |el| el.code_role(t, role))
            .when(fact.numeric, |el| el.tabular())
            .child(text),
    }
}
