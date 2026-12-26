//! Detail pane (sokkel-design `parts/detail-pane`): the data about one thing, in sections with lines between them. A
//! section has a summary, facts and content, and the actions are at the bottom of the pane. Its place is a
//! [`SidePanel`](crate::SidePanel) or a page, and it has no background of its own.

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};

use super::PanelSection;
use crate::{DescriptionList, Fact, PaintExt, TermWidth, TextExt, TextRole, col, row, tokens};

/// One section. Only the title is required.
pub struct DetailSection {
    title: SharedString,
    summary: Option<SharedString>,
    facts: Vec<Fact>,
    content: Option<AnyElement>,
    actions: Vec<AnyElement>,
}

impl DetailSection {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            summary: None,
            facts: Vec::new(),
            content: None,
            actions: Vec::new(),
        }
    }

    pub fn summary(mut self, words: impl Into<SharedString>) -> Self {
        self.summary = Some(words.into());
        self
    }

    /// The facts, each with its term beside its value.
    pub fn facts(mut self, facts: impl IntoIterator<Item = Fact>) -> Self {
        self.facts = facts.into_iter().collect();
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// An action at the end of the heading.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

#[derive(IntoElement)]
pub struct DetailPane {
    sections: Vec<DetailSection>,
    actions: Vec<AnyElement>,
    term: TermWidth,
}

impl DetailPane {
    pub fn new(sections: impl IntoIterator<Item = DetailSection>) -> Self {
        Self {
            sections: sections.into_iter().collect(),
            actions: Vec::new(),
            term: TermWidth::Auto,
        }
    }

    /// An action at the bottom, below all the sections.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The width of the terms in every section. The default is the longest term of each section, up to two fifths of
    /// the pane.
    pub fn term_width(mut self, width: TermWidth) -> Self {
        self.term = width;
        self
    }
}

impl RenderOnce for DetailPane {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let last = self.sections.len().saturating_sub(1);
        let verbs = !self.actions.is_empty();
        let sections: Vec<PanelSection> = self
            .sections
            .into_iter()
            .enumerate()
            .map(|(i, section)| {
                let summary = section.summary.map(|words| {
                    div()
                        .text_role(&t, TextRole::Body)
                        .paint(t.paint("detail-pane.base.rest.summary"))
                        .child(words)
                });
                let facts =
                    (!section.facts.is_empty()).then(|| DescriptionList::new(section.facts).term_width(self.term));
                let drawn = PanelSection::new(section.title)
                    .last(i == last && !verbs)
                    .children(summary)
                    .children(facts)
                    .children(section.content);
                section.actions.into_iter().fold(drawn, PanelSection::action)
            })
            .collect();
        col().w_full().min_w_0().children(sections).when(verbs, |p| {
            p.child(
                row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .children(self.actions),
            )
        })
    }
}
