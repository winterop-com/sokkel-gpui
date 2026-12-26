//! A value that every part inside an element can read, as a property row reads the label width of
//! its group. [`within`] sets it around a child, and [`innermost`] reads the nearest one.

use std::cell::RefCell;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, FocusHandle, Global, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window,
};

struct Stack<T>(RefCell<Vec<T>>);

impl<T> Default for Stack<T> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<T: 'static> Global for Stack<T> {}

/// Whether the controls inside are drawn round, as a composer draws its tools.
#[derive(Clone, Copy)]
pub(crate) struct Round(pub bool);

pub(crate) fn is_round(cx: &App) -> bool {
    innermost::<Round>(cx).is_some_and(|round| round.0)
}

/// The nearest value of this type around the element that is drawn now.
pub fn innermost<T: Clone + 'static>(cx: &App) -> Option<T> {
    cx.try_global::<Stack<T>>()?.0.borrow().last().cloned()
}

/// Every value of its type set around what is drawn now, the nearest first.
pub(crate) fn around<T: Clone + 'static>(cx: &App) -> Vec<T> {
    cx.try_global::<Stack<T>>()
        .map(|stack| stack.0.borrow().iter().rev().cloned().collect())
        .unwrap_or_default()
}

/// Draws `child` with `value`, which every part inside it can read.
pub fn within<T: Clone + 'static>(value: T, child: impl IntoElement) -> Within<T> {
    Within {
        value,
        focus: None,
        child: child.into_any_element(),
    }
}

/// An element from [`within`] that sets a value around its child.
pub struct Within<T> {
    value: T,
    focus: Option<FocusHandle>,
    child: AnyElement,
}

impl<T: Clone + 'static> Within<T> {
    /// A handle that holds the focus of everything drawn inside, and takes none itself.
    pub(crate) fn holding(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    fn enter<R>(&mut self, cx: &mut App, f: impl FnOnce(&mut AnyElement, &mut App) -> R) -> R {
        cx.default_global::<Stack<T>>().0.borrow_mut().push(self.value.clone());
        let out = f(&mut self.child, cx);
        cx.global::<Stack<T>>().0.borrow_mut().pop();
        out
    }
}

impl<T: Clone + 'static> Element for Within<T> {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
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
        (self.enter(cx, |child, cx| child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(focus) = &self.focus {
            window.set_focus_handle(focus, cx);
        }
        self.enter(cx, |child, cx| {
            child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.enter(cx, |child, cx| child.paint(window, cx));
    }
}
