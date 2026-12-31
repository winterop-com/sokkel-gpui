//! Dialog and confirm dialog (sokkel-design `parts/dialog`). Draw a dialog only while it is open:
//! `page.when(self.asking, |p| p.child(Dialog::new(..)))`. The dialog gets the focus when it opens. When it closes, for
//! any reason, it gives the focus back.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, EntityId, FocusHandle, Global, KeyDownEvent, Pixels, Role,
    SharedString, Task, Window, WindowId, div, prelude::*, px,
};
use gpui_base::FocusTrapElement as _;

use super::button::Click;
use crate::parts::keep_focus;
use crate::{
    Button, ButtonVariant, IconButton, Layer, PaintExt, TextExt, TextRole, Tokens, col, fade_in, focus, icons,
    over_window, probe, row, scroll_area, tokens, word,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogWidth {
    Sm,
    #[default]
    Md,
    Lg,
    Xl,
    /// The window minus 32 in width and in height, for a workbench.
    Full,
}

/// The reason for a request to close the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogClose {
    Cancel,
    Escape,
    Outside,
    /// The person stops waiting for a confirm that is busy. The work can still be in progress.
    StopWaiting,
    /// The task of the dialog is complete: a chosen command, Done in the settings, or the last step of a tour.
    Done,
}

pub(crate) type Act = Rc<dyn Fn(&mut Window, &mut App)>;
pub(crate) type Close = Rc<dyn Fn(&DialogClose, &mut Window, &mut App)>;

/// `close` told `why`.
pub(crate) fn closing(close: &Close, why: DialogClose) -> Act {
    let close = close.clone();
    Rc::new(move |window, cx| close(&why, window, cx))
}

/// The one button that confirms.
#[derive(Clone)]
pub struct DialogConfirm {
    label: SharedString,
    busy_label: Option<SharedString>,
    reason: Option<SharedString>,
    pub(crate) busy: bool,
    destructive: bool,
    act: Click,
}

impl DialogConfirm {
    pub fn new(label: impl Into<SharedString>, act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self {
            label: label.into(),
            busy_label: None,
            reason: None,
            busy: false,
            destructive: false,
            act: Rc::new(act),
        }
    }

    /// Why the user cannot confirm now.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// The work is in progress. The user cannot close the dialog until the work ends or `busy-release` is over.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// The words of the button while it is busy: "Deleting".
    pub fn busy_label(mut self, label: impl Into<SharedString>) -> Self {
        self.busy_label = Some(label.into());
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// The button itself, which `focus` moves the focus to.
    pub(crate) fn button(self, focus: FocusHandle) -> Button {
        let act = self.act;
        let label = self.busy_label.filter(|_| self.busy).unwrap_or(self.label);
        Button::new("confirm", label)
            .variant(if self.destructive {
                ButtonVariant::Destructive
            } else {
                ButtonVariant::Default
            })
            .busy(self.busy)
            .focus(focus)
            .reason(self.reason)
            .on_click(move |event, window, cx| act(event, window, cx))
    }
}

/// The dialogs open now, the last on top.
#[derive(Default)]
struct Stack(Vec<(WindowId, EntityId)>);

impl Global for Stack {}

pub(crate) struct DialogState {
    pub focus: FocusHandle,
    before: Option<FocusHandle>,
    /// What had the focus as it was last drawn.
    held: Option<FocusHandle>,
    pub settled: bool,
    busy: bool,
    released: bool,
    _timer: Option<Task<()>>,
}

impl DialogState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let before = window.focused(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let own = (window.window_handle().window_id(), cx.entity_id());
        cx.default_global::<Stack>().0.push(own);
        cx.on_release_in(window, move |state, window, cx| {
            cx.global_mut::<Stack>().0.retain(|open| *open != own);
            let (before, held) = (state.before.take(), state.held.take());
            // once all that went with it is gone: a focus elsewhere by then is the app's own wish
            window.defer(cx, move |window, cx| {
                let now = window.focused(cx);
                if let Some(before) = before.filter(|_| now.is_none() || now == held) {
                    window.focus(&before, cx);
                }
            });
            window.refresh();
        })
        .detach();
        Self {
            focus,
            before,
            held: None,
            settled: false,
            busy: false,
            released: false,
            _timer: None,
        }
    }

    /// Counts how long the confirm has been busy.
    fn wait(&mut self, busy: bool, release: Duration, cx: &mut Context<Self>) {
        if self.busy == busy {
            return;
        }
        self.busy = busy;
        self.released = false;
        self._timer = busy.then(|| {
            cx.spawn(async move |state, cx| {
                cx.background_executor().timer(release).await;
                state
                    .update(cx, |state, cx| {
                        state.released = true;
                        cx.notify();
                    })
                    .ok();
            })
        });
    }
}

#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    width: DialogWidth,
    fit: bool,
    header: Option<AnyElement>,
    status: Option<AnyElement>,
    note: Option<AnyElement>,
    count: Option<AnyElement>,
    confirm: Option<DialogConfirm>,
    back: Option<Click>,
    actions: Vec<AnyElement>,
    cancel_label: Option<SharedString>,
    dismissible: bool,
    outside: bool,
    focus_confirm: bool,
    initial: Option<FocusHandle>,
    release: Option<Duration>,
    close: Option<Close>,
    children: Vec<AnyElement>,
}

impl ParentElement for Dialog {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl Dialog {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            width: DialogWidth::default(),
            fit: false,
            header: None,
            status: None,
            note: None,
            count: None,
            confirm: None,
            back: None,
            actions: Vec::new(),
            cancel_label: None,
            dismissible: true,
            outside: true,
            focus_confirm: false,
            initial: None,
            release: None,
            close: None,
            children: Vec::new(),
        }
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    pub fn width(mut self, width: DialogWidth) -> Self {
        self.width = width;
        self
    }

    /// Keeps the dialog a box with the size of its content on a phone. Without it, a dialog fills the screen there.
    pub fn fit_on_phone(mut self) -> Self {
        self.fit = true;
        self
    }

    /// Content below the title and outside the scroll area: a step indicator or a tab bar.
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    /// Content between the body and the footer: a refusal or a status line.
    pub fn status(mut self, status: impl IntoElement) -> Self {
        self.status = Some(status.into_any_element());
        self
    }

    /// Content at the start of the footer, in small words.
    pub fn note(mut self, note: impl IntoElement) -> Self {
        self.note = Some(note.into_any_element());
        self
    }

    /// The issue count of the form, before the buttons.
    pub fn count(mut self, count: impl IntoElement) -> Self {
        self.count = Some(count.into_any_element());
        self
    }

    pub fn confirm(mut self, confirm: DialogConfirm) -> Self {
        self.confirm = Some(confirm);
        self
    }

    pub fn back(mut self, back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.back = Some(Rc::new(back));
        self
    }

    /// One more button in the footer, before the confirm button.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The words of the button that changes nothing: "Keep it".
    pub fn cancel_label(mut self, label: impl Into<SharedString>) -> Self {
        self.cancel_label = Some(label.into());
        self
    }

    /// Whether the user can dismiss the dialog. With false, there is no Cancel and no close button in the corner, and
    /// Escape and the backdrop do not close the dialog.
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    pub fn close_on_outside_press(mut self, outside: bool) -> Self {
        self.outside = outside;
        self
    }

    /// Puts the focus on the confirm button when the dialog opens, so that Enter confirms.
    pub fn focus_confirm(mut self) -> Self {
        self.focus_confirm = true;
        self
    }

    /// Puts the focus on this handle when the dialog opens, in place of the first control. An example is the one field
    /// to complete.
    pub fn initial_focus(mut self, handle: FocusHandle) -> Self {
        self.initial = Some(handle);
        self
    }

    /// The time that a busy confirm keeps the dialog open. The default is `busy-release`.
    pub fn busy_release(mut self, release: Duration) -> Self {
        self.release = Some(release);
        self
    }

    /// Called when the dialog asks to close. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = window.use_keyed_state((self.id.clone(), "dialog"), cx, DialogState::new);
        let busy = self.confirm.as_ref().is_some_and(|c| c.busy);
        let release = self.release.unwrap_or(t.duration("busy-release"));
        let held = window.focused(cx);
        state.update(cx, |state, cx| {
            state.held = held;
            state.wait(busy, release, cx)
        });
        over_window(Layer::Dialog, move |room, window, cx| {
            self.sheet(state, room, window, cx)
        })
    }
}

impl Dialog {
    fn sheet(
        self,
        state: Entity<DialogState>,
        room: gpui::Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("dialog.base.{state}.{piece}"));
        let (focus, released, settled) = {
            let state = state.read(cx);
            (state.focus.clone(), state.released, state.settled)
        };
        let busy = self.confirm.as_ref().is_some_and(|c| c.busy);
        let held = !self.dismissible || (busy && !released);
        let fills = t.phone && !self.fit;
        let on_top = on_top(&state, window, cx);
        keep_focus((self.id.clone(), "kept"), &focus, &focus, window, cx);
        let close = self.close.unwrap_or_else(|| Rc::new(|_, _, _| {}));

        let most = room.width - px(32.0);
        let wide = match self.width {
            DialogWidth::Sm => px(384.0),
            DialogWidth::Md => px(512.0),
            DialogWidth::Lg => px(672.0),
            DialogWidth::Xl => px(896.0),
            DialogWidth::Full => most,
        }
        .min(most);

        let corner = self.dismissible && self.confirm.is_none();
        let pad = px(16.0);
        let heading = col()
            .flex_none()
            .gap(px(8.0))
            .when(corner, |h| h.pr(px(32.0)))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(self.title.clone())
                    .text_role(&t, TextRole::DetailTitle)
                    .child(self.title.clone()),
            )
            .children(self.description.map(|words| {
                div()
                    .text_role(&t, TextRole::Body)
                    .paint(paint("rest", "description"))
                    .child(words)
            }));

        let verbs = Verbs {
            confirm: self.confirm,
            back: self.back,
            actions: self.actions,
            cancel: self.dismissible && !corner,
            cancel_label: self.cancel_label,
            released,
            focus_confirm: self.focus_confirm && !settled,
            close: close.clone(),
        };
        let foot = verbs.any() || self.note.is_some() || self.count.is_some();
        let body = (!self.children.is_empty()).then(|| {
            let children = self.children;
            // the scrollbar stands in the box's own padding, and so does the ring of the first and last field
            let ring = px(4.0);
            scroll_area("body", window, cx, |area| {
                area.px(pad).py(ring).gap(pad).children(children)
            })
            .when(fills, |b| b.flex_1())
            .mx(-pad)
            .my(-ring)
        });
        let footer = paint("rest", "footer");
        let radius = if fills { px(0.0) } else { t.radius("surface") };
        let inner = (radius - px(1.0)).max(px(0.0));
        let shade = close.clone();
        let outside = self.outside && !held && !busy;
        let shut = close.clone();

        let sheet = col()
            .id("box")
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .relative()
            .occlude()
            .child(probe(format!("{} dialog", self.title)))
            .paint(paint(if fills { "phone" } else { "rest" }, "box"))
            .text_role(&t, TextRole::Body)
            .map(|b| {
                if fills {
                    b.size_full()
                } else {
                    b.w(wide)
                        .max_h(room.height - px(64.0))
                        .when(self.width == DialogWidth::Full, |b| {
                            b.h(room.height - px(32.0)).max_h_full()
                        })
                        .border_1()
                        .rounded(radius)
                        .elevation(&t, "dialog")
                }
            })
            .child(
                col()
                    .min_h_0()
                    .flex_1()
                    .p(pad)
                    .gap(pad)
                    .child(heading)
                    .children(self.header.map(|h| div().flex_none().child(h)))
                    .children(body)
                    .children(self.status.map(|s| div().flex_none().child(s))),
            )
            .when(foot, |b| {
                b.child(
                    row()
                        .flex_none()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(8.0))
                        .p(pad)
                        .border_t_1()
                        .rounded_b(inner)
                        .paint(footer)
                        .when_some(footer.rule, |f, rule| f.border_color(rule))
                        .children(self.note.map(|note| {
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_role(&t, TextRole::Help)
                                .paint(paint("rest", "note"))
                                .child(note)
                        }))
                        .children(self.count)
                        .child(verbs),
                )
            })
            .when(corner, |b| {
                b.child(
                    div().absolute().top(px(8.0)).right(px(8.0)).child(
                        IconButton::new("close", icons::X, word(cx, "dialogShell.close"))
                            .on_click(move |_, window, cx| shut(&DialogClose::Cancel, window, cx)),
                    ),
                )
            })
            .when(!on_top, |b| {
                b.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(inner)
                        .paint(paint("nested", "nestedShade")),
                )
            });

        if !settled {
            state.update(cx, |state, _| state.settled = true);
            if !self.focus_confirm {
                let (focus, initial) = (focus.clone(), self.initial);
                // this frame's tab stops are known once it is drawn
                window.defer(cx, move |window, cx| match initial {
                    Some(initial) => window.focus(&initial, cx),
                    None => first_stop(&focus, window, cx),
                });
            }
        }

        let escape: Act = Rc::new(move |window, cx| {
            let why = if busy {
                DialogClose::StopWaiting
            } else {
                DialogClose::Escape
            };
            close(&why, window, cx);
        });
        let outside = outside.then(|| -> Act { Rc::new(move |window, cx| shade(&DialogClose::Outside, window, cx)) });
        let sheet = sheet.on_click(|_, _, cx| cx.stop_propagation());
        backdrop(
            self.id,
            &focus,
            room,
            &t,
            true,
            outside,
            (!held).then_some(escape),
            sheet.into_any_element(),
        )
    }
}

/// Whether no other dialog is over this one.
pub(crate) fn on_top(state: &Entity<DialogState>, window: &Window, cx: &App) -> bool {
    let own = (window.window_handle().window_id(), state.entity_id());
    let stack = cx.try_global::<Stack>();
    let top = stack.and_then(|stack| stack.0.iter().rev().find(|(w, _)| *w == own.0));
    top.is_none_or(|top| *top == own)
}

/// What a box over the window stands in the middle of: the shade, whose press and Escape close it
/// unless it holds, and the focus kept inside. A box that shades the page itself is not `dim`, and
/// keeps the presses from it itself.
pub(crate) fn backdrop(
    id: ElementId,
    focus: &FocusHandle,
    room: gpui::Size<Pixels>,
    t: &Tokens,
    dim: bool,
    outside: Option<Act>,
    escape: Option<Act>,
    sheet: AnyElement,
) -> impl IntoElement + use<> {
    let shell = div()
        .id("backdrop")
        .relative()
        .w(room.width)
        .h(room.height)
        .flex()
        .items_center()
        .justify_center()
        .when(dim, |b| b.occlude().paint(t.paint("dialog.base.rest.backdrop")))
        .when_some(outside, |b, close| b.on_click(move |_, window, cx| close(window, cx)))
        .child(sheet)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                if let Some(close) = &escape {
                    close(window, cx);
                }
            }
        });
    fade_in(
        ElementId::from((id.clone(), "fade")),
        t,
        div().child(shell.focus_trap(ElementId::from((id, "trap")), focus)),
    )
}

/// Moves the focus to the first control inside `within`; it stays where it is when there is none.
pub(crate) fn first_stop(within: &FocusHandle, window: &mut Window, cx: &mut App) {
    if !within.is_focused(window) {
        return;
    }
    for _ in 0..1000 {
        window.focus_next(cx);
        match window.focused(cx) {
            Some(at) if at != *within && within.contains(&at, window) => return,
            None => break,
            _ => {}
        }
    }
    window.focus(within, cx);
}

/// The footer's verbs in one row, the confirm last; on a narrow box a line each, the confirm on top.
#[derive(IntoElement)]
struct Verbs {
    confirm: Option<DialogConfirm>,
    back: Option<Click>,
    actions: Vec<AnyElement>,
    cancel: bool,
    cancel_label: Option<SharedString>,
    released: bool,
    focus_confirm: bool,
    close: Close,
}

impl Verbs {
    fn any(&self) -> bool {
        self.confirm.is_some() || self.back.is_some() || self.cancel || !self.actions.is_empty()
    }
}

impl RenderOnce for Verbs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let busy = self.confirm.as_ref().is_some_and(|c| c.busy);
        let own = focus("confirm", window, cx).handle;
        if self.focus_confirm && self.confirm.is_some() {
            window.focus(&own, cx);
        }
        let close = self.close;
        let stops = busy && self.released;
        let cancel = self.cancel.then(|| {
            let id = if stops {
                "dialogShell.stopWaiting"
            } else {
                "dialogShell.cancel"
            };
            let words = self.cancel_label.filter(|_| !stops).unwrap_or_else(|| word(cx, id));
            Button::new("cancel", words)
                .ghost()
                .disabled(busy && !stops)
                .on_click(move |_, window, cx| {
                    close(
                        if stops {
                            &DialogClose::StopWaiting
                        } else {
                            &DialogClose::Cancel
                        },
                        window,
                        cx,
                    )
                })
        });
        let back = self.back.map(|back| {
            Button::new("back", word(cx, "dialogShell.back"))
                .outline()
                .disabled(busy)
                .on_click(move |event, window, cx| back(event, window, cx))
        });
        let confirm = self.confirm.map(|confirm| confirm.button(own));
        row()
            .flex_wrap_reverse()
            .justify_end()
            .gap(px(8.0))
            .children(cancel)
            .children(back)
            .children(self.actions)
            .children(confirm)
    }
}

/// A question and its two answers, at the smallest width. It is a box at every width of the window.
#[derive(IntoElement)]
pub struct ConfirmDialog {
    dialog: Dialog,
}

impl ConfirmDialog {
    pub fn new(id: impl Into<ElementId>, question: impl Into<SharedString>, confirm: DialogConfirm) -> Self {
        let dialog = Dialog::new(id, question)
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .confirm(confirm);
        Self { dialog }
    }

    /// Asks before the user leaves a page with unsaved changes. `leave` continues without the changes.
    pub fn leaving(
        id: impl Into<ElementId>,
        leave: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> Self {
        let leave = DialogConfirm::new(word(cx, "leave.discard"), leave).destructive();
        Self::new(id, word(cx, "leave.question"), leave)
            .detail(word(cx, "leave.detail"))
            .cancel_label(word(cx, "leave.keep"))
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.dialog = self.dialog.description(detail);
        self
    }

    /// The words of the button that changes nothing: "Keep it".
    pub fn cancel_label(mut self, label: impl Into<SharedString>) -> Self {
        self.dialog = self.dialog.cancel_label(label);
        self
    }

    pub fn focus_confirm(mut self) -> Self {
        self.dialog = self.dialog.focus_confirm();
        self
    }

    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.dialog = self.dialog.on_close(close);
        self
    }
}

/// What stands between the question and its answers, such as a [`crate::ConsequenceList`].
impl ParentElement for ConfirmDialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.dialog.extend(elements);
    }
}

impl RenderOnce for ConfirmDialog {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.dialog
    }
}

/// The number of open dialogs in this window, for a component that must know whether the user can reach the page.
pub fn dialogs_open(window: &Window, cx: &App) -> usize {
    let own = window.window_handle().window_id();
    cx.try_global::<Stack>()
        .map_or(0, |stack| stack.0.iter().filter(|(w, _)| *w == own).count())
}
