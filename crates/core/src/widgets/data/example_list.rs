//! Example list (sokkel-ui `ExampleList`): examples to start from in an editor or a request builder, in groups below
//! headings.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::press;
use crate::{GroupLabel, TextExt, TextRole, col, focus, focus_outline, ring, tokens};

/// One example: its name, its source in the code face, or both.
#[derive(Clone, Debug, Default)]
pub struct Example {
    id: SharedString,
    label: Option<SharedString>,
    code: Option<SharedString>,
    description: Option<SharedString>,
}

impl Example {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            ..Self::default()
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// What the example shows, in a sentence.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }
}

/// Examples below a heading, with a sentence about what they have in common.
#[derive(Clone, Debug)]
pub struct ExampleGroup {
    title: SharedString,
    note: Option<SharedString>,
    examples: Vec<Example>,
}

impl ExampleGroup {
    pub fn new(title: impl Into<SharedString>, examples: impl IntoIterator<Item = Example>) -> Self {
        Self {
            title: title.into(),
            note: None,
            examples: examples.into_iter().collect(),
        }
    }

    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }
}

type Select = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// The list of examples. It has no frame, so its place can be a [`crate::FoldingRail`], a panel or a page.
#[derive(IntoElement)]
pub struct ExampleList {
    id: ElementId,
    groups: Vec<ExampleGroup>,
    chosen: Option<SharedString>,
    select: Option<Select>,
}

impl ExampleList {
    pub fn new(id: impl Into<ElementId>, groups: impl IntoIterator<Item = ExampleGroup>) -> Self {
        Self {
            id: id.into(),
            groups: groups.into_iter().collect(),
            chosen: None,
            select: None,
        }
    }

    /// The example in use, by its id.
    pub fn chosen(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.chosen = id.into();
        self
    }

    /// Called with the id of the example that the user presses.
    pub fn on_select(mut self, select: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }
}

impl RenderOnce for ExampleList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let (hover, accent, on_accent) = (t.color("hover"), t.color("accent"), t.color("accent-foreground"));
        let radius = t.radius("control");
        let mut groups = Vec::new();
        for (g, group) in self.groups.into_iter().enumerate() {
            let mut rows = Vec::new();
            for example in group.examples {
                let on = self.chosen.as_ref() == Some(&example.id);
                let own = focus((self.id.clone(), example.id.clone()), window, cx);
                let name = example
                    .label
                    .clone()
                    .or(example.code.clone())
                    .unwrap_or(example.id.clone());
                let (select, id) = (self.select.clone(), example.id.clone());
                let click = move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    if let Some(select) = &select {
                        select(&id, window, cx);
                    }
                };
                let labeled = example.label.is_some();
                let row = col()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .gap(px(2.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(radius)
                    .children(
                        example
                            .label
                            .map(|label| div().truncate().text_role(&t, TextRole::Sm).child(label)),
                    )
                    .children(example.code.map(|code| {
                        div()
                            .truncate()
                            .code_role(&t, TextRole::Xs)
                            .when(labeled, |el| el.text_color(muted))
                            .child(code)
                    }))
                    .children(
                        example
                            .description
                            .map(|words| div().text_role(&t, TextRole::Help).text_color(muted).child(words)),
                    );
                let row = press(row, example.id, Role::Button, name, &own, Rc::new(click))
                    .map(|el| match on {
                        true => el.aria_toggled(true.into()).bg(accent).text_color(on_accent),
                        false => el.hover(|el| el.bg(hover)),
                    })
                    .when(own.visible, |el| el.child(ring(focus_outline(&t), radius, px(0.0))));
                rows.push(row);
            }
            let head = col()
                .gap(px(2.0))
                .px(px(8.0))
                .pt(px(4.0))
                .child(GroupLabel::new(group.title).heading(3))
                .children(
                    group
                        .note
                        .map(|note| div().text_role(&t, TextRole::Help).text_color(muted).child(note)),
                );
            groups.push(
                col()
                    .id(("group", g))
                    .min_w_0()
                    .gap(px(4.0))
                    .child(head)
                    .child(col().min_w_0().children(rows)),
            );
        }
        col()
            .id(self.id)
            .w_full()
            .min_w_0()
            .gap(px(16.0))
            .p(px(8.0))
            .children(groups)
    }
}
