//! Hover card (sokkel-ui `HoverCard`): a card with more about the thing that a link names.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, ElementId, FocusHandle, Pixels, Subscription, Task, WeakEntity, Window, div, prelude::*,
    px,
};

use crate::within::within;
use crate::{
    Align, Place, Popover, PopoverHandle, Side, TextExt, TextRole, attach, focus, popover_state, popup_surface, tokens,
};

const OPEN_DELAY: Duration = Duration::from_millis(600);
/// The time that the pointer has to go from the trigger to the card.
const CLOSE_DELAY: Duration = Duration::from_millis(300);
const WIDTH: f32 = 256.0;

type Content = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;
type Change = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A trigger, such as a link in a sentence, and a card beside it that tells more about the thing.
///
/// The card opens after the pointer rests on the trigger, and immediately when the trigger gets the keyboard focus. It
/// stays open while the pointer is on the trigger or on the card, or while the focus is in one of them. Escape or a
/// press outside closes it. It then opens again only when the pointer or the focus comes back.
///
/// Tab does not go into the card, so put nothing there that the user finds nowhere else. A finger does not open it.
#[derive(IntoElement)]
pub struct HoverCard {
    id: ElementId,
    place: Place,
    delay: Duration,
    close_delay: Duration,
    width: Pixels,
    open: Option<bool>,
    default_open: bool,
    trigger: Option<AnyElement>,
    content: Option<Content>,
    change: Option<Change>,
}

impl HoverCard {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            place: Place::new(Side::Bottom, Align::Center).shift(px(4.0)),
            delay: OPEN_DELAY,
            close_delay: CLOSE_DELAY,
            width: px(WIDTH),
            open: None,
            default_open: false,
            trigger: None,
            content: None,
            change: None,
        }
    }

    /// The element that opens the card. For a user of the keyboard, it must be a control that Tab reaches, such as a
    /// [`TextLink`](crate::TextLink).
    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.trigger = Some(trigger.into_any_element());
        self
    }

    /// The content of the card, which is built only while the card is open.
    pub fn content<E: IntoElement>(mut self, content: impl FnOnce(&mut Window, &mut App) -> E + 'static) -> Self {
        self.content = Some(Box::new(|window, cx| content(window, cx).into_any_element()));
        self
    }

    /// The side of the trigger. The default is the bottom.
    pub fn side(mut self, side: Side) -> Self {
        self.place.side = side;
        self
    }

    /// The position along the trigger. The default is its center.
    pub fn align(mut self, align: Align) -> Self {
        self.place.align = align;
        self
    }

    /// The time that the pointer rests on the trigger before the card opens. The default is 600 ms.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// The time from when the pointer leaves until the card closes. The default is 300 ms.
    pub fn close_delay(mut self, delay: Duration) -> Self {
        self.close_delay = delay;
        self
    }

    /// The width of the card. The default is 256.
    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = width.into();
        self
    }

    /// Sets whether the card is open. The app then changes it in [`Self::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// Whether the card is open at the start.
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// Marks what is inside the trigger, to know when it has the focus.
#[derive(Clone)]
struct Trigger;

/// Where the pointer and the focus are, and what waits because of it.
struct Watch {
    card: PopoverHandle,
    around: FocusHandle,
    on_trigger: bool,
    on_card: bool,
    focused: bool,
    /// The keyboard focus opened the card, and holds it open. The focus from a press does not.
    held: bool,
    waiting: Option<Task<()>>,
    escape: Option<Subscription>,
}

impl Watch {
    /// The pointer came to the trigger or to the card, or left it.
    fn pointer(
        &mut self,
        trigger: Option<bool>,
        card: Option<bool>,
        wait: Duration,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let was = (self.on_trigger, self.on_card);
        self.on_trigger = trigger.unwrap_or(self.on_trigger);
        self.on_card = card.unwrap_or(self.on_card);
        if was == (self.on_trigger, self.on_card) {
            return;
        }
        let over = self.on_trigger || self.on_card;
        if over == self.card.is_open(cx) {
            self.waiting = None;
            return;
        }
        self.waiting = Some(cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            cx.background_executor().timer(wait).await;
            this.update_in(cx, |this, window, cx| this.settle(over, window, cx))
                .ok();
        }));
    }

    /// Opens or closes the card after the wait.
    fn settle(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.waiting = None;
        if open {
            self.card.show(window, cx);
        } else if !self.held && !self.card.focus_handle(cx).contains_focused(window, cx) {
            self.card.hide(window, cx);
        }
    }

    /// Compares the focus with that of the last frame.
    fn follow_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.around.contains_focused(window, cx);
        if focused != std::mem::replace(&mut self.focused, focused) {
            self.held = focused && window.last_input_was_keyboard();
            if self.held {
                self.waiting = None;
                self.card.show(window, cx);
            } else if !focused && !self.on_trigger && !self.on_card {
                self.settle(false, window, cx);
            }
        }
        let open = self.card.is_open(cx);
        if !open {
            (self.on_card, self.held) = (false, false);
        }
        self.listen(open, window, cx);
    }

    /// Hears Escape while the card is open, though the focus is somewhere else. The key closes only the card, not a
    /// dialog around it.
    fn listen(&mut self, open: bool, window: &Window, cx: &mut Context<Self>) {
        if self.escape.is_some() == open {
            return;
        }
        let (this, own) = (cx.weak_entity(), window.window_handle());
        self.escape = open.then(|| {
            cx.intercept_keystrokes(move |event, window, cx| {
                if event.keystroke.key != "escape" || window.window_handle() != own {
                    return;
                }
                let closed = this.update(cx, |this, cx| {
                    this.waiting = None;
                    this.card.hide(window, cx);
                });
                if closed.is_ok() {
                    cx.stop_propagation();
                }
            })
        });
    }
}

impl RenderOnce for HoverCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let card = popover_state(self.id.clone(), window, cx);
        let around = focus((self.id.clone(), "trigger"), window, cx).handle;
        let watch = window.use_keyed_state((self.id.clone(), "watch"), cx, |_, _| Watch {
            card: card.clone(),
            around: around.clone(),
            on_trigger: false,
            on_card: false,
            focused: false,
            held: false,
            waiting: None,
            escape: None,
        });
        watch.update(cx, |watch, cx| watch.follow_focus(window, cx));

        let (wait, close, width) = (self.delay, self.close_delay, self.width);
        let trigger = self.trigger.unwrap_or_else(|| div().into_any_element());
        let sensed = attach(within(Trigger, trigger).holding(around)).on_hover({
            let watch = watch.clone();
            move |over, window, cx| {
                let over = *over && !window.last_input_was_touch();
                let wait = if over { wait } else { close };
                watch.update(cx, |watch, cx| watch.pointer(Some(over), None, wait, window, cx));
            }
        });
        let popover = Popover::new(self.id)
            .held_by(&card)
            .keeps_focus()
            .place(self.place)
            .default_open(self.default_open)
            .trigger(move |_, _, _| sensed);
        let popover = match self.open {
            Some(open) => popover.open(open),
            None => popover,
        };
        let popover = match self.change {
            Some(change) => popover.on_open_change(move |open, window, cx| change(open, window, cx)),
            None => popover,
        };
        let Some(content) = self.content else {
            return popover;
        };
        popover.content(move |_, _, window, cx| {
            let t = tokens(window, cx);
            popup_surface(&t)
                .id("card")
                .w(t.px(width.into()))
                .p(t.px(10.0))
                .text_role(&t, TextRole::Sm)
                .on_hover(move |over, window, cx| {
                    let over = *over;
                    watch.update(cx, |watch, cx| watch.pointer(None, Some(over), close, window, cx));
                })
                .child(content(window, cx))
        })
    }
}
