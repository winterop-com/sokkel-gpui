//! The texts of a page that draws only some of its rows, for a selection that includes the other rows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, EntityId, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, LayoutId, Pixels,
    Window, point, prelude::*, px,
};
use gpui_base::{TextSelectionHandle, TextSelectionRegistration};

use crate::within::around;

/// The texts of the rows of a long page that were drawn last, to know the rows a selection starts
/// and ends in: those go on being drawn, or it would end.
#[derive(Default)]
pub(super) struct PageTexts {
    drawn: RefCell<HashMap<EntityId, (usize, TextSelectionHandle)>>,
    /// The text pressed last, from where a press with Shift goes on.
    pressed: Rc<Cell<Option<EntityId>>>,
}

/// The row of a long page that is being drawn.
#[derive(Clone)]
pub(super) struct PageRow {
    pub row: usize,
    pub texts: Rc<PageTexts>,
}

impl PageTexts {
    /// The rows the selection starts and ends in, for the frame drawn next.
    pub fn take_ends(&self, cx: &App) -> Vec<usize> {
        let drawn = self.drawn.take();
        let selection = drawn.values().find_map(|(_, text)| text.snapshot(cx));
        let ends = selection.map(|s| [s.anchor().entity_id(), s.cursor().entity_id()]);
        let ends = ends.into_iter().flatten().chain([self.pressed.get()]).flatten();
        ends.filter_map(|id| Some(drawn.get(&id)?.0)).collect()
    }
}

/// Tells the pages a text stands in that it was drawn.
pub(super) fn drawn(text: &TextSelectionHandle, cx: &App) {
    for page in around::<PageRow>(cx) {
        let mut drawn = page.texts.drawn.borrow_mut();
        drawn.insert(text.entity_id(), (page.row, text.clone()));
    }
}

/// Tells them when it is pressed.
pub(super) fn remember_press(text: &TextSelectionHandle, cx: &mut App) {
    let pages = around::<PageRow>(cx).into_iter();
    let pressed: Rc<[_]> = pages.map(|page| page.texts.pressed.clone()).collect();
    if pressed.is_empty() {
        return;
    }
    let (id, cleared) = (text.entity_id(), pressed.clone());
    text.focus_with(move |_, _| pressed.iter().for_each(|one| one.set(Some(id))), cx);
    text.clear_with(move |_| cleared.iter().for_each(|one| one.set(None)), cx);
}

type Words = Rc<dyn Fn(&mut App) -> String>;

/// Stands for texts that are not drawn, among those that are: a selection over them copies their
/// `words`.
pub(super) struct Unseen {
    id: ElementId,
    words: Words,
}

impl Unseen {
    pub fn new(id: impl Into<ElementId>, words: impl Fn(&mut App) -> String + 'static) -> Self {
        Self {
            id: id.into(),
            words: Rc::new(words),
        }
    }
}

struct UnseenTexts {
    handle: TextSelectionHandle,
    words: Rc<RefCell<Words>>,
}

impl Element for Unseen {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(gpui::Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        // no pointer is ever over it
        let nowhere = gpui::ContentMask::default();
        window.with_content_mask(Some(nowhere), |window| {
            window.insert_hitbox(Bounds::default(), HitboxBehavior::Normal)
        })
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let words = self.words.clone();
        let handle = window.with_element_state(id.expect("it has an id"), |kept: Option<UnseenTexts>, _| {
            let kept = kept.unwrap_or_else(|| {
                let handle = TextSelectionHandle::new("", cx);
                let words = Rc::new(RefCell::new(words.clone()));
                let said = words.clone();
                handle.copy_with(
                    move |cx| {
                        let words = said.borrow().clone();
                        words(cx)
                    },
                    cx,
                );
                UnseenTexts { handle, words }
            });
            *kept.words.borrow_mut() = words;
            (kept.handle.clone(), kept)
        });
        // a pointer beside every text takes the nearest one above it, and never this
        let below_all = Bounds::new(point(px(0.0), px(1e7)), gpui::Size::default());
        let registration = TextSelectionRegistration::new(hitbox.clone(), below_all)
            .with_rendered_element(&handle, window, cx)
            .in_paint_order();
        handle.register(registration, window, cx);
    }
}
