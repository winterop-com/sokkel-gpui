//! The headings of a long page or form, as links to them (after sokkel-ui's `TableOfContents`, which has no spec).

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::values::Change;
use crate::{
    GroupLabel, Icon, TextExt, TextRole, Weight, col, focus, focus_outline, icons, probe, ring, row, tokens, word,
};

/// The progress of a section in a form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentsState {
    Complete,
    Issues,
    Open,
}

/// One heading: its id, its words and its level.
#[derive(Clone, Debug)]
pub struct ContentsEntry {
    id: SharedString,
    label: SharedString,
    level: u8,
    icon: Option<Icon>,
    state: Option<ContentsState>,
}

impl ContentsEntry {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>, level: u8) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            level,
            icon: None,
            state: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The state of a form section, shown as its mark.
    pub fn state(mut self, state: impl Into<Option<ContentsState>>) -> Self {
        self.state = state.into();
        self
    }
}

/// The list of headings. It shows nothing if there are no entries.
#[derive(IntoElement)]
pub struct TableOfContents {
    id: ElementId,
    entries: Vec<ContentsEntry>,
    title: Option<SharedString>,
    active: Option<SharedString>,
    jump: Option<Change<SharedString>>,
}

impl TableOfContents {
    pub fn new(id: impl Into<ElementId>, entries: impl IntoIterator<Item = ContentsEntry>) -> Self {
        Self {
            id: id.into(),
            entries: entries.into_iter().collect(),
            title: None,
            active: None,
            jump: None,
        }
    }

    /// The heading of the list, in place of "On this page".
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The heading that the user reads now.
    pub fn active(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.active = id.into();
        self
    }

    /// Called with the heading to scroll into view.
    pub fn on_jump(mut self, jump: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.jump = Some(Rc::new(jump));
        self
    }
}

impl RenderOnce for TableOfContents {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(top) = self.entries.iter().map(|entry| entry.level).min() else {
            return div().into_any_element();
        };
        let t = tokens(window, cx);
        let title = self.title.unwrap_or_else(|| word(cx, "tableOfContents.title"));
        let (ink, quiet) = (t.color("foreground"), t.color("muted-foreground"));
        let (strong, rest) = (t.color("border-strong"), gpui::transparent_black());
        let rows: Vec<_> = self
            .entries
            .into_iter()
            .map(|entry| {
                let on = self.active.as_ref() == Some(&entry.id);
                let own = focus((self.id.clone(), entry.id.clone()), window, cx);
                let mark = match (entry.state, entry.icon) {
                    (Some(ContentsState::Complete), _) => Some(
                        icons::CIRCLE_CHECK
                            .size(px(16.0))
                            .ink(t.color("good-ink"))
                            .into_any_element(),
                    ),
                    (Some(ContentsState::Issues), _) => Some(
                        icons::CIRCLE_ALERT
                            .size(px(16.0))
                            .ink(t.color("critical-ink"))
                            .into_any_element(),
                    ),
                    (Some(ContentsState::Open), _) => Some(
                        div()
                            .size(px(10.0))
                            .rounded_full()
                            .border_1()
                            .border_color(strong)
                            .into_any_element(),
                    ),
                    (None, icon) => icon.map(|icon| icon.size(px(16.0)).into_any_element()),
                };
                let said = entry.state.map(|state| {
                    let id = match state {
                        ContentsState::Complete => "complete",
                        ContentsState::Issues => "issues",
                        ContentsState::Open => "open",
                    };
                    word(cx, &format!("tableOfContents.state.{id}"))
                });
                let name: SharedString = match said {
                    Some(said) => format!("{}, {said}", entry.label).into(),
                    None => entry.label.clone(),
                };
                let (jump, id) = (self.jump.clone(), entry.id.clone());
                row()
                    .id(entry.id)
                    .role(Role::Link)
                    .aria_label(name.clone())
                    .relative()
                    .items_start()
                    .gap(px(8.0))
                    // the bar lies over the list's rule
                    .ml(px(-1.0))
                    .border_l_2()
                    .border_color(if on { t.color("primary") } else { rest })
                    .pl(px(12.0 + 12.0 * f32::from(entry.level - top)))
                    .pr(px(8.0))
                    .py(px(4.0))
                    .text_color(if on { ink } else { quiet })
                    .when(on, |row| row.weight(&t, Weight::Medium))
                    .when(!on, |row| {
                        row.hover(move |row| row.border_color(strong).text_color(ink))
                    })
                    .cursor_pointer()
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .on_click(move |_, window, cx| {
                        if let Some(jump) = &jump {
                            jump(&id, window, cx);
                        }
                    })
                    .children(mark.map(|mark| row().flex_none().justify_center().w(px(16.0)).h(px(20.0)).child(mark)))
                    .child(div().flex_1().min_w_0().line_height(px(20.0)).child(entry.label))
                    .when(own.visible, |row| row.child(ring(focus_outline(&t), px(0.0), px(0.0))))
                    .child(probe(name))
            })
            .collect();
        col()
            .id(self.id)
            .role(Role::Navigation)
            .aria_label(title.clone())
            .min_w_0()
            .gap(px(8.0))
            .text_role(&t, TextRole::Body)
            .child(GroupLabel::new(title).heading(2))
            .child(col().border_l_1().border_color(t.color("border")).children(rows))
            .into_any_element()
    }
}
