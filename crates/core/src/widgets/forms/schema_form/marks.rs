//! The strip along the edge of a form that scrolls. It marks the place of each issue.

use gpui::{
    AnyElement, App, AvailableSpace, Entity, Pixels, Role, ScrollHandle, SharedString, Window, canvas, div, point,
    prelude::*, px, relative, size,
};

use super::SchemaFormState;
use super::read::title_at;
use crate::widgets::chat::code::document::path_of;
use crate::widgets::frame::pressable;
use crate::{IssueTone, Tooltip, focus_outline, ring, tokens, word};

const WIDTH: Pixels = px(12.0);

/// Drawn over the edge of the area the form scrolls in, while it does. The form gives it last: a
/// field says where it is as it is placed.
#[derive(IntoElement)]
pub(super) struct IssueMarks {
    pub form: Entity<SchemaFormState>,
    pub scroll: ScrollHandle,
}

struct Mark {
    at: String,
    name: SharedString,
    tone: IssueTone,
    share: f32,
}

impl IssueMarks {
    fn marks(&self, cx: &App) -> Vec<Mark> {
        let (view, form) = (self.scroll.bounds(), self.form.read(cx));
        let total = view.size.height + self.scroll.max_offset().y;
        let top = view.top() + self.scroll.offset().y;
        let shown = form.shown(cx).into_iter();
        shown
            .filter_map(|(at, issues)| Some((form.boxes.get(&at)?.get(), at, issues)))
            .flat_map(|(field, at, issues)| {
                let label = title_at(form.schema(), &path_of(&at));
                issues.into_iter().map(move |issue| Mark {
                    at: at.clone(),
                    name: match label.is_empty() {
                        true => issue.text.clone(),
                        false => format!("{label}: {}", issue.text).into(),
                    },
                    tone: issue.tone,
                    share: ((field.center().y - top) / total).clamp(0.0, 1.0),
                })
            })
            .collect()
    }

    fn strip(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        if self.scroll.max_offset().y <= px(1.0) {
            return None;
        }
        let marks = self.marks(cx);
        if marks.is_empty() {
            return None;
        }
        let t = tokens(window, cx);
        let marks = marks.into_iter().enumerate().map(|(i, mark)| {
            let (face, focus) = pressable(("issue-mark", i), mark.name.clone(), window, cx);
            let color = t.color(match mark.tone {
                IssueTone::Critical => "critical",
                IssueTone::Warning => "warning",
            });
            let (form, at) = (self.form.clone(), mark.at);
            let face = face
                .occlude()
                .w_full()
                .h(px(8.0))
                .rounded(t.radius("sm"))
                .bg(color)
                .on_click(move |_, _, cx| form.update(cx, |form, cx| form.go(&at, cx)))
                .when(focus.visible, |f| {
                    f.child(ring(focus_outline(&t), t.radius("sm"), px(0.0)))
                });
            div()
                .absolute()
                .left(px(2.0))
                .right(px(2.0))
                .top(relative(mark.share))
                .mt(px(-4.0))
                .child(Tooltip::new(mark.name).on(("issue-mark-name", i), focus.visible, face, window, cx))
        });
        let marks: Vec<_> = marks.collect();
        Some(
            div()
                .id("issue-marks")
                .role(Role::Group)
                .aria_label(word(cx, "schemaForm.marks"))
                .relative()
                .size_full()
                .border_l_1()
                .border_color(t.color("border"))
                .bg(t.color_at("muted", 0.6))
                .children(marks)
                .into_any_element(),
        )
    }
}

impl RenderOnce for IssueMarks {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        canvas(
            move |_, window, cx| {
                let Some(mut strip) = self.strip(window, cx) else {
                    return;
                };
                let view = self.scroll.bounds();
                let room = size(WIDTH, view.size.height).map(AvailableSpace::Definite);
                strip.layout_as_root(room, window, cx);
                // over the area's scrollbar, which is drawn after what scrolls
                let mask = window.content_mask();
                window.defer_draw(strip, point(view.right() - WIDTH, view.top()), 0, Some(mask));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }
}
