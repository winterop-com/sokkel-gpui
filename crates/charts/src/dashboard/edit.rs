//! The edit mode of a dashboard. The Edit button of the page starts a draft with the user's
//! changes. Done keeps the draft, and Cancel removes it.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, IntoElement, Window, prelude::*, px};
use sokkel_gpui::{Button, ControlSize, icons, row, word};

use super::arrange::DashboardItem;

/// Whether the user edits a dashboard, and the layout with the changes until now. `I` is the data
/// of the app for a panel: only its place, or the app's own widget with its settings.
#[derive(Clone, Debug, PartialEq)]
pub struct DashboardEdit<I = DashboardItem> {
    draft: Option<Vec<I>>,
}

impl<I> Default for DashboardEdit<I> {
    fn default() -> Self {
        Self { draft: None }
    }
}

impl<I: Clone + PartialEq> DashboardEdit<I> {
    pub fn editing(&self) -> bool {
        self.draft.is_some()
    }

    /// The layout to draw: the draft in edit mode, or the kept layout.
    pub fn layout<'a>(&'a self, kept: &'a [I]) -> &'a [I] {
        self.draft.as_deref().unwrap_or(kept)
    }

    pub fn edit(&mut self, kept: &[I]) {
        self.draft = Some(kept.to_vec());
    }

    /// Sets a changed layout from a `DashboardArrange`.
    pub fn change(&mut self, layout: &[I]) {
        self.draft = Some(layout.to_vec());
    }

    /// Stops edit mode. The result is the new layout to keep, or `None` when nothing changed.
    pub fn done(&mut self, kept: &[I]) -> Option<Vec<I>> {
        self.draft.take().filter(|draft| draft != kept)
    }

    pub fn cancel(&mut self) {
        self.draft = None;
    }

    pub fn changed(&self, kept: &[I]) -> bool {
        self.layout(kept) != kept
    }
}

type Edits<I> = Rc<dyn Fn(&DashboardEdit<I>, &mut Window, &mut App)>;
type Saves<I> = Rc<dyn Fn(&[I], &mut Window, &mut App)>;

/// The buttons for the edit mode of a dashboard, in the head of its page: Edit, and in edit mode
/// Reset, Cancel and Done.
#[derive(IntoElement)]
pub struct DashboardEditActions<I: Clone + PartialEq + 'static = DashboardItem> {
    id: ElementId,
    edit: DashboardEdit<I>,
    kept: Vec<I>,
    default: Option<Vec<I>>,
    size: ControlSize,
    before: Vec<AnyElement>,
    primary: Option<AnyElement>,
    change: Option<Edits<I>>,
    save: Option<Saves<I>>,
}

impl<I: Clone + PartialEq + 'static> DashboardEditActions<I> {
    pub fn new(id: impl Into<ElementId>, edit: &DashboardEdit<I>, kept: &[I]) -> Self {
        Self {
            id: id.into(),
            edit: edit.clone(),
            kept: kept.to_vec(),
            default: None,
            size: ControlSize::Sm,
            before: Vec::new(),
            primary: None,
            change: None,
            save: None,
        }
    }

    /// The layout that Reset sets. Without it, there is no Reset.
    pub fn default_layout(mut self, layout: &[I]) -> Self {
        self.default = Some(layout.to_vec());
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// An action of the page before Edit. It does not show in edit mode.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.before.push(action.into_any_element());
        self
    }

    /// The primary action of the page after Edit. It does not show in edit mode.
    pub fn primary(mut self, action: impl IntoElement) -> Self {
        self.primary = Some(action.into_any_element());
        self
    }

    /// Called when edit mode starts, stops or resets.
    pub fn on_change(mut self, change: impl Fn(&DashboardEdit<I>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Called with the layout to keep, on a press of Done when the layout changed.
    pub fn on_save(mut self, save: impl Fn(&[I], &mut Window, &mut App) + 'static) -> Self {
        self.save = Some(Rc::new(save));
        self
    }
}

impl<I: Clone + PartialEq + 'static> RenderOnce for DashboardEditActions<I> {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            edit,
            kept,
            default,
            size,
            before,
            primary,
            change,
            save,
        } = self;
        let turn = move |edit: DashboardEdit<I>| {
            let change = change.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(change) = &change {
                    change(&edit, window, cx);
                }
            }
        };
        let button = |name: &'static str| Button::new((id.clone(), name), word(cx, &format!("dashboardEdit.{name}")));
        let bar = row().flex_none().gap(px(8.0));
        if !edit.editing() {
            let editing = DashboardEdit { draft: Some(kept) };
            return bar
                .children(before)
                .child(
                    button("edit")
                        .outline()
                        .size(size)
                        .icon(icons::PENCIL)
                        .on_click(turn(editing)),
                )
                .children(primary);
        }
        let reset = default.map(|default| {
            let is_default = edit.layout(&kept) == default;
            button("reset")
                .ghost()
                .size(size)
                .icon(icons::ROTATE_CCW)
                .reason(is_default.then(|| word(cx, "dashboardEdit.isDefault")))
                .on_click(turn(DashboardEdit { draft: Some(default) }))
        });
        let leaves = turn(DashboardEdit::default());
        let cancel = button("cancel").outline().size(size).on_click(leaves.clone());
        let done = button("done")
            .size(size)
            .icon(icons::CHECK)
            .on_click(move |event, window, cx| {
                if let (Some(layout), Some(save)) = (edit.clone().done(&kept), &save) {
                    save(&layout, window, cx);
                }
                leaves(event, window, cx);
            });
        bar.children(reset).child(cancel).child(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PanelSpan;

    #[test]
    fn done_answers_only_a_layout_that_changed() {
        let kept = vec![
            DashboardItem::new("runs", PanelSpan::Half),
            DashboardItem::new("queue", PanelSpan::Half),
        ];
        let mut edit = DashboardEdit::default();
        edit.edit(&kept);
        assert!(edit.editing() && !edit.changed(&kept));
        assert_eq!(edit.done(&kept), None);
        assert!(!edit.editing());

        edit.edit(&kept);
        edit.change(&kept[1..]);
        assert!(edit.changed(&kept));
        assert_eq!(edit.done(&kept).as_deref(), Some(&kept[1..]));

        edit.edit(&kept);
        edit.change(&[]);
        edit.cancel();
        assert_eq!(edit.layout(&kept), kept);
    }

    #[test]
    fn an_app_s_own_widgets_are_held_with_their_options() {
        let kept = vec![("stat", "runs"), ("log", "worker")];
        let mut edit = DashboardEdit::default();
        edit.edit(&kept);
        edit.change(&[("stat", "queue"), ("log", "worker")]);
        assert!(edit.changed(&kept));
        assert_eq!(edit.done(&kept), Some(vec![("stat", "queue"), ("log", "worker")]));
    }
}
