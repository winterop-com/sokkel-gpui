//! The palette as the page itself: the content of a launcher's window in addition to its commands.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, Entity, IntoElement, Keystroke, Pixels, ScrollHandle, SharedString, Stateful, Window, canvas,
    div, prelude::*, px,
};

use super::{CommandPalette, PaletteState};
use crate::{
    Icon, InputState, Paint, PaintExt, TextExt, TextRole, Tokens, col, icons, probe, row, widgets::dialog::Act,
};

/// The search as the page's head.
pub(super) const SEARCH: Pixels = px(60.0);

pub(super) type Hear<E> = Rc<dyn Fn(&E, &mut Window, &mut App)>;

#[derive(Default)]
pub(super) struct Launcher {
    pub in_page: bool,
    pub input: Option<Entity<InputState>>,
    pub mark: Option<Icon>,
    pub working: bool,
    pub start_at: Option<SharedString>,
    pub on_query: Option<Hear<SharedString>>,
    pub on_active: Option<Hear<Option<SharedString>>>,
    pub on_back: Option<Act>,
    pub on_height: Option<Hear<Pixels>>,
    /// Only the search is drawn, and this is asked for the rest.
    pub folded: Option<Act>,
    pub steps: Vec<PaletteStep>,
    pub detail: Option<AnyElement>,
}

/// One step in the trail of a palette: an earlier choice of the user.
pub struct PaletteStep {
    label: SharedString,
    icon: Option<Icon>,
}

impl PaletteStep {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }
}

impl CommandPalette {
    /// Drawn in the page, filling the room it is given, with no box, shade or edge of its own: a
    /// launcher's window. Choosing a row closes nothing, as the command says itself what happens to
    /// the window. Escape empties the search, then goes a step back in the trail, then asks to close.
    /// Ctrl+N and Ctrl+P move the choice too, and a key it has no use for goes on to the app.
    pub fn in_page(mut self) -> Self {
        self.launcher.in_page = true;
        self
    }

    /// The app's own search field, whose words it reads and sets. Its placeholder is the app's too.
    pub fn input(mut self, input: &Entity<InputState>) -> Self {
        self.launcher.input = Some(input.clone());
        self
    }

    /// The app's mark at the search's start, in place of the search icon.
    pub fn mark(mut self, mark: Icon) -> Self {
        self.launcher.mark = Some(mark);
        self
    }

    /// The app is at work on what was asked: a spinner stands at the search's start.
    pub fn working(mut self, working: bool) -> Self {
        self.launcher.working = working;
        self
    }

    /// The command, by its id, that is active until the reader moves, in place of the first.
    pub fn start_at(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.launcher.start_at = id.into();
        self
    }

    /// Hears the words in the search as they change, whoever changed them.
    pub fn on_query(mut self, hear: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.launcher.on_query = Some(Rc::new(hear));
        self
    }

    /// Hears which command is active, by its id, at first and as it moves by key, pointer or query:
    /// to try a theme on, or show what a row holds. `None` where nothing or no command is.
    pub fn on_active(mut self, hear: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.launcher.on_active = Some(Rc::new(hear));
        self
    }

    /// What was chosen before this list, first to last, over it.
    pub fn trail(mut self, steps: impl IntoIterator<Item = PaletteStep>) -> Self {
        self.launcher.steps = steps.into_iter().collect();
        self
    }

    /// What the trail has come to, under it: a line of text, a picture.
    pub fn trail_detail(mut self, detail: impl IntoElement) -> Self {
        self.launcher.detail = Some(detail.into_any_element());
        self
    }

    /// Backspace in an empty search, and in the page Escape there while a trail stands.
    pub fn on_back(mut self, back: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.launcher.on_back = Some(Rc::new(back));
        self
    }

    /// In the page, hears how tall it would stand with all its rows in sight, for a window that
    /// grows and shrinks with what it holds.
    pub fn on_height(mut self, hear: impl Fn(&Pixels, &mut Window, &mut App) + 'static) -> Self {
        self.launcher.on_height = Some(Rc::new(hear));
        self
    }

    /// In the page, draws the search alone while `folded`. A key that is for the list (an arrow,
    /// Enter, Tab) asks for the rest instead.
    pub fn folded(mut self, folded: bool, unfold: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.launcher.folded = folded.then(|| Rc::new(unfold) as Act);
        self
    }
}

impl Launcher {
    /// Taken, as an element is drawn once.
    pub(super) fn trail(&mut self, pad: Pixels, t: &Rc<Tokens>) -> Option<AnyElement> {
        let detail = self.detail.take();
        if self.steps.is_empty() && detail.is_none() {
            return None;
        }
        let paint = |piece: &str| t.paint(&format!("command-palette.base.rest.{piece}"));
        let steps = self.steps.iter().enumerate().map(|(i, step)| {
            let then = (i > 0).then(|| icons::CHEVRON_RIGHT.size(px(14.0)).ink(paint("hint").ink));
            row().min_w_0().gap(px(4.0)).children(then).child(
                row()
                    .relative()
                    .min_w_0()
                    .max_w(px(220.0))
                    .h(px(24.0))
                    .px(px(8.0))
                    .gap(px(6.0))
                    .rounded(t.radius("control"))
                    .paint(paint("keys"))
                    .children(step.icon.map(|icon| icon.size(px(14.0))))
                    .child(div().min_w_0().truncate().child(step.label.clone()))
                    .child(probe(step.label.clone())),
            )
        });
        let steps = (!self.steps.is_empty()).then(|| row().flex_wrap().gap(px(4.0)).children(steps));
        Some(
            col()
                .flex_none()
                .gap(px(8.0))
                .px(pad)
                .py(px(10.0))
                .border_b_1()
                .when_some(paint("separator").ground, |trail, rule| trail.border_color(rule))
                .text_role(t, TextRole::Help)
                .children(steps)
                .children(detail.map(|detail| div().min_w_0().overflow_hidden().child(detail)))
                .into_any_element(),
        )
    }
}

/// The arrow a key means in a launcher's search: Ctrl+N and Ctrl+P, as in macOS's own lists.
pub(super) fn arrow(key: &Keystroke) -> Option<&'static str> {
    let held = key.modifiers;
    if !held.control || held.alt || held.shift || held.platform {
        return None;
    }
    match key.key.as_str() {
        "n" => Some("down"),
        "p" => Some("up"),
        _ => None,
    }
}

/// What ends the page's head: a rule and the trail, unless the search stands alone.
pub(super) fn ends(head: Stateful<Div>, folded: bool, rule: Paint, trail: Option<AnyElement>) -> Stateful<Div> {
    if folded {
        return head;
    }
    head.child(div().flex_none().h(px(1.0)).paint(rule)).children(trail)
}

/// Ends the page with `rest` at its foot, and tells how tall it would be with nothing scrolled away
/// and no room left over.
pub(super) fn measure(
    page: Stateful<Div>,
    rest: impl IntoIterator<Item = AnyElement>,
    scroll: Option<ScrollHandle>,
    state: Entity<PaletteState>,
    hear: Option<Hear<Pixels>>,
) -> AnyElement {
    let (top, spare) = (Rc::new(Cell::new(px(0.0))), Rc::new(Cell::new(px(0.0))));
    let (starts, left) = (top.clone(), spare.clone());
    page.relative()
        .child(
            canvas(move |bounds, _, _| starts.set(bounds.top()), |_, _, _, _| {})
                .absolute()
                .top_0()
                .size_0(),
        )
        .child(
            canvas(move |bounds, _, _| left.set(bounds.size.height), |_, _, _, _| {})
                .flex_1()
                .min_h_0(),
        )
        .children(rest)
        .child(
            canvas(
                move |bounds, window, cx| {
                    let hidden = scroll.map_or(px(0.0), |scroll| scroll.max_offset().y);
                    let height = (bounds.top() - top.get() - spare.get() + hidden).ceil();
                    let Some(hear) = hear.filter(|_| state.read(cx).height != Some(height)) else {
                        return;
                    };
                    state.update(cx, |state, _| state.height = Some(height));
                    window.defer(cx, move |window, cx| hear(&height, window, cx));
                },
                |_, _, _, _| {},
            )
            .flex_none()
            .h(px(0.0)),
        )
        .into_any_element()
}
