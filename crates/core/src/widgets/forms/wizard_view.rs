//! Wizard view (sokkel-ui `WizardView`): the steps of a [`crate::WizardDialog`] as a page of the app, with its moves in
//! a [`FormBar`] at the bottom.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};

use super::steps::{After, Moves};
use crate::{
    Breakpoint, Button, ControlSize, DialogConfirm, FormBar, PageHeader, ShellPage, Step, SubNav, col, focus,
    parts::keep_focus,
    row, scroll_area, tokens,
    widgets::{button::Click, dialog::first_stop, values::Change},
    word,
};

/// The width of the column with the steps at the start.
const COLUMN: f32 = 256.0;

/// The width of the page around the body of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WizardWidth {
    /// The reading width of a form.
    #[default]
    Form,
    /// Wider, for a table or a board.
    Wide,
    /// All the space. The body also fills the height, for a map or a canvas.
    Full,
}

/// A form that the user completes one step at a time, as a page in a [`crate::Shell`]. The steps are in a column at the
/// side, and its children are the body of the current step. In a window narrower than 1024, the steps are above the
/// body. Cancel, Back and Next are at the bottom, and the last step has the button that finishes.
#[derive(IntoElement)]
pub struct WizardView {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    steps: Vec<Step>,
    current: usize,
    change: Change<usize>,
    finish: DialogConfirm,
    after: Option<After>,
    why: Option<SharedString>,
    cancel: Option<Click>,
    on_top: bool,
    width: WizardWidth,
    note: Option<AnyElement>,
    count: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl WizardView {
    /// `finish` is the button of the last step. While it is busy, the user cannot move between the steps.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        steps: impl IntoIterator<Item = Step>,
        finish: DialogConfirm,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            steps: steps.into_iter().collect(),
            current: 0,
            change: Rc::new(|_, _, _| {}),
            finish,
            after: None,
            why: None,
            cancel: None,
            on_top: false,
            width: WizardWidth::default(),
            note: None,
            count: None,
            children: Vec::new(),
        }
    }

    /// A sentence below the title: what the steps make.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// The current step, counted from 0.
    pub fn current(mut self, step: usize) -> Self {
        self.current = step;
        self
    }

    /// Called with the step to show next: from Next, from Back, or from a press on a completed step.
    pub fn on_current_change(mut self, change: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.change = Rc::new(change);
        self
    }

    /// Why the user cannot continue from the current step yet. Next is disabled and shows the reason.
    pub fn reason(mut self, why: impl Into<Option<SharedString>>) -> Self {
        self.why = why.into();
        self
    }

    /// Adds a last step, for the time after the user cannot go back any more. Its name is last, and it shows when
    /// `current` is the number of the other steps. It has no Cancel and no way back, and `actions` are the buttons at
    /// the bottom.
    pub fn after(mut self, step: Step, actions: impl IntoIterator<Item = AnyElement>) -> Self {
        self.after = Some(After {
            step,
            actions: actions.into_iter().collect(),
        });
        self
    }

    /// Adds Cancel at the start of the bottom row. The app must then leave the page without the finish.
    pub fn on_cancel(mut self, cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.cancel = Some(Rc::new(cancel));
        self
    }

    /// Puts the steps above the body at every width of the window.
    pub fn steps_on_top(mut self) -> Self {
        self.on_top = true;
        self
    }

    /// The width of the page. Set it for the current step, so that the steps with a form keep their width.
    pub fn width(mut self, width: WizardWidth) -> Self {
        self.width = width;
        self
    }

    /// A note in the bottom row, such as the time when the draft was saved.
    pub fn note(mut self, note: impl IntoElement) -> Self {
        self.note = Some(note.into_any_element());
        self
    }

    /// The issue count of the current step, before the buttons.
    pub fn count(mut self, count: impl IntoElement) -> Self {
        self.count = Some(count.into_any_element());
        self
    }
}

impl ParentElement for WizardView {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for WizardView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        window.with_id(id, |window| self.draw(window, cx))
    }
}

impl WizardView {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let finish = (self.finish, self.after);
        let moves = Moves::new(self.steps, self.current, finish, self.why, self.change, cx);
        let side = !self.on_top && window.viewport_size().width >= Breakpoint::Lg.width(&t);

        // a press can take its own control away: Back on the second step, the last completed step, or the finish
        let within = focus("within", window, cx).handle;
        let foot = focus("foot", window, cx).handle;
        let start = focus("start", window, cx).handle;
        let confirm = focus("confirm", window, cx).handle;
        let landing = focus("landing", window, cx).handle;
        let next = if moves.finished { &landing } else { &confirm };
        for (name, around) in [("within", &within), ("foot", &foot), ("start", &start)] {
            keep_focus(name, around, next, window, cx);
        }
        // the buttons past the finish are the app's own, so the first of them is known once it is drawn
        if landing.is_focused(window) {
            let foot = foot.clone();
            window.defer(cx, move |window, cx| {
                window.focus(&foot, cx);
                first_stop(&foot, window, cx);
            });
        }

        let steps = moves.indicator("steps");
        let (column, top) = match side {
            true => (Some(steps.vertical()), None),
            false => (None, Some(steps)),
        };
        let column = column.map(|steps| {
            SubNav::new("column")
                .label(self.title.clone())
                .default_size(px(COLUMN))
                .resize_label(word(cx, "wizardView.resize"))
                .child(div().px(px(8.0)).pt(px(4.0)).child(steps))
        });
        let top = top.map(|steps| {
            div()
                .py(px(10.0))
                .border_y_1()
                .border_color(t.color("border"))
                .child(steps)
        });
        let header = PageHeader::new("header", self.title);
        let header = match self.description {
            Some(words) => header.description(words),
            None => header,
        };
        let full = self.width == WizardWidth::Full;
        let body = col()
            .gap(px(16.0))
            .when(full, |body| body.flex_1().min_h_0())
            .children(self.children);
        let page = ShellPage::new().child(header).children(top).child(body);
        let page = match self.width {
            WizardWidth::Form => div().max_w(px(768.0)).child(page).into_any_element(),
            WizardWidth::Wide => div().max_w(px(1152.0)).child(page).into_any_element(),
            WizardWidth::Full => page.stretch().into_any_element(),
        };

        let back = moves.back().map(|back| {
            Button::new("back", word(cx, "wizard.back"))
                .outline()
                .size(ControlSize::Sm)
                .disabled(moves.busy)
                .on_click(back)
        });
        let cancel = self.cancel.filter(|_| !moves.finished).map(|cancel| {
            Button::new("cancel", word(cx, "wizard.cancel"))
                .ghost()
                .size(ControlSize::Sm)
                .disabled(moves.busy)
                .on_click(move |event, window, cx| cancel(event, window, cx))
        });
        let busy = moves.busy;
        let go = moves
            .confirm
            .map(|go| go.busy(busy).button(confirm).size(ControlSize::Sm));
        let mut bar = FormBar::new().child(
            row()
                .id("foot")
                .track_focus(&foot)
                .min_w_0()
                .flex_wrap()
                .justify_end()
                .gap(px(8.0))
                .child(div().absolute().size_0().track_focus(&landing))
                .children(self.count)
                .children(back)
                .children(moves.actions)
                .children(go),
        );
        if let Some(cancel) = cancel {
            bar = bar.start(div().id("start").track_focus(&start).child(cancel));
        }
        if let Some(note) = self.note {
            bar = bar.note(note);
        }
        col()
            .id(self.id)
            .track_focus(&within)
            .size_full()
            .min_h_0()
            .child(
                div().flex().flex_1().min_h_0().items_stretch().children(column).child(
                    scroll_area("page", window, cx, |area| area.child(page))
                        .flex_1()
                        .min_w_0(),
                ),
            )
            .child(bar)
    }
}
