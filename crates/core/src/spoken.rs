//! Messages from a part to a screen reader, as with a live region on the web.

use gpui::{
    A11ySubtreeBuilder, AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Position, Role, SharedString, Style, Window,
    accesskit::{Live, Node},
};

/// A text that a screen reader speaks when it appears and each time it changes. It draws nothing,
/// unless it is [`around`](Spoken::around) an element that shows it.
pub fn spoken(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Spoken {
    Spoken {
        id: id.into(),
        words: words.into(),
        urgent: false,
        changes: false,
        times: 0,
        shown: None,
    }
}

/// A text for a screen reader. See [`spoken`].
#[must_use]
pub struct Spoken {
    id: ElementId,
    words: SharedString,
    urgent: bool,
    changes: bool,
    times: usize,
    shown: Option<AnyElement>,
}

impl Spoken {
    /// Speaks the text immediately, and interrupts the current speech. Use it for a problem.
    pub fn urgent(mut self, urgent: bool) -> Self {
        self.urgent = urgent;
        self
    }

    /// Speaks only a change, and not the first text. Use it for a line that is always there.
    pub fn changes(mut self) -> Self {
        self.changes = true;
        self
    }

    /// The number of times that the text was sent. If it changes, the screen reader speaks the same
    /// text again.
    pub fn again(mut self, times: usize) -> Self {
        self.times = times;
        self
    }

    /// Speaks this text for `shown`, with no effect from the content of `shown`.
    pub fn around(mut self, shown: impl IntoElement) -> Self {
        self.shown = Some(shown.into_any_element());
        self
    }
}

/// What stood here in the frame before.
struct Before {
    words: SharedString,
    times: usize,
    changed: bool,
}

/// The texts spoken since a test last read them. The test must set this global first.
#[derive(Default)]
pub struct Heard(pub Vec<SharedString>);

impl gpui::Global for Heard {}

impl Element for Spoken {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    // a label's words are its name and its value both, and each platform announces one of them
    fn a11y_role(&self) -> Option<Role> {
        Some(Role::Label)
    }

    fn write_a11y_info(&self, node: &mut Node) {
        // a space no one hears makes the same words others
        let end = if self.times % 2 == 1 { "\u{a0}" } else { "" };
        node.set_value(format!("{}{end}", self.words));
        if !self.changes {
            node.set_live(if self.urgent { Live::Assertive } else { Live::Polite });
        }
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        if let Some(id) = id {
            let (words, times, changes) = (self.words.clone(), self.times, self.changes);
            let fresh = window.with_element_state(id, |before: Option<Before>, _| {
                let fresh = before
                    .as_ref()
                    .is_none_or(|before| before.words != words || before.times != times);
                let changed = before.is_some_and(|before| before.changed || fresh);
                self.changes = changes && !changed;
                let now = Before { words, times, changed };
                (fresh && !self.changes, now)
            });
            if fresh && !self.words.is_empty() && cx.has_global::<Heard>() {
                cx.global_mut::<Heard>().0.push(self.words.clone());
            }
        }
        let layout = match &mut self.shown {
            Some(shown) => shown.request_layout(window, cx),
            None => {
                let nowhere = Style {
                    position: Position::Absolute,
                    ..Style::default()
                };
                window.request_layout(nowhere, [], cx)
            }
        };
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(shown) = &mut self.shown {
            shown.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(shown) = &mut self.shown {
            shown.paint(window, cx);
        }
    }
}

/// `el` with more accessibility data than the `aria_..` methods of gpui can set. For example, the
/// element is disabled, cannot be changed, or is the current step of a list.
pub fn noted<E: Element, F: Fn(&mut Node) + 'static>(el: E, note: F) -> impl IntoElement + use<E, F> {
    Noted { el, note }
}

struct Noted<E, F> {
    el: E,
    note: F,
}

impl<E: Element, F: Fn(&mut Node) + 'static> Element for Noted<E, F> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = E::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        self.el.id()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.el.source_location()
    }

    fn a11y_role(&self) -> Option<Role> {
        self.el.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut Node) {
        self.el.write_a11y_info(node);
        (self.note)(node);
    }

    fn a11y_synthetic_children(&mut self, prepaint: &mut Self::PrepaintState, builder: &mut A11ySubtreeBuilder) {
        self.el.a11y_synthetic_children(prepaint, builder);
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspected: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.el.request_layout(id, inspected, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspected: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.el.prepaint(id, inspected, bounds, layout, window, cx)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspected: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.el.paint(id, inspected, bounds, layout, prepaint, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{div, prelude::*};

    use super::*;

    fn told(el: &impl Element) -> Node {
        let mut node = Node::new(el.a11y_role().expect("it has a role"));
        el.write_a11y_info(&mut node);
        node
    }

    #[test]
    fn a_problem_is_said_over_what_is_being_read() {
        let node = told(&spoken("said", "The export failed").urgent(true));
        assert_eq!(
            (node.value(), node.live()),
            (Some("The export failed"), Some(Live::Assertive))
        );
        assert_eq!(told(&spoken("said", "Saved")).live(), Some(Live::Polite));
        assert_eq!(
            told(&spoken("said", "Slide 1 of 8").changes()).live(),
            None,
            "not as it opens"
        );
        let twice = [1, 2].map(|times| told(&spoken("said", "Column shown").again(times)));
        assert_ne!(twice[0].value(), twice[1].value());
    }

    #[test]
    fn a_note_stands_beside_what_the_element_tells() {
        let el = div().id("runs").role(Role::RadioGroup).aria_label("Runs");
        let noted = Noted {
            el,
            note: |node: &mut Node| node.set_read_only(),
        };
        let node = told(&noted);
        assert_eq!((node.label(), node.is_read_only()), (Some("Runs"), true));
    }
}
