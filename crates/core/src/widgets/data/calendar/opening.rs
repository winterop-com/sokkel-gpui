//! What a press on an event does: it opens its details beside it, and the app hears of it.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, SharedString, Stateful, Window, prelude::*, px};

use crate::widgets::button::Click;
use crate::{CalendarEvent, Day, Place, Popover, TextExt, TextRole, popup_surface, tokens};

type Detail = Rc<dyn Fn(&CalendarEvent, &mut Window, &mut App) -> AnyElement>;
type Select = Rc<dyn Fn(&CalendarEvent, &mut Window, &mut App)>;
type OpenChange = Rc<dyn Fn(&Option<SharedString>, &mut Window, &mut App)>;

#[derive(Clone, Default)]
pub(in crate::widgets::data) struct Opening {
    pub detail: Option<Detail>,
    pub open: Option<Option<SharedString>>,
    pub open_change: Option<OpenChange>,
    pub select: Option<Select>,
}

/// The builders of a part that keeps an [`Opening`] in `opening`.
macro_rules! opens {
    () => {
        /// What an event's popover holds; pressing an event opens it.
        pub fn detail<E: IntoElement>(
            mut self,
            detail: impl Fn(&CalendarEvent, &mut Window, &mut App) -> E + 'static,
        ) -> Self {
            self.opening.detail = Some(Rc::new(move |event, window, cx| {
                detail(event, window, cx).into_any_element()
            }));
            self
        }

        /// The event whose details are open, held by the app; pair it with [`Self::on_open_change`].
        /// One listed on several days opens on the first of them.
        pub fn open(mut self, event: impl Into<Option<SharedString>>) -> Self {
            self.opening.open = Some(event.into());
            self
        }

        pub fn on_open_change(
            mut self,
            change: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static,
        ) -> Self {
            self.opening.open_change = Some(Rc::new(change));
            self
        }

        /// Hears an event pressed.
        pub fn on_select(mut self, select: impl Fn(&CalendarEvent, &mut Window, &mut App) + 'static) -> Self {
            self.opening.select = Some(Rc::new(select));
            self
        }
    };
}
pub(in crate::widgets::data) use opens;

/// An event as one part draws it on one day.
pub(in crate::widgets::data) struct Shown<'a> {
    /// The part's own id.
    pub part: &'a ElementId,
    pub event: &'a CalendarEvent,
    pub day: Day,
    /// The first day it is drawn on, where its details open.
    pub first: bool,
    /// Where its details stand.
    pub place: Place,
}

impl Opening {
    /// Whether pressing an event does anything.
    pub fn answers(&self) -> bool {
        self.detail.is_some() || self.select.is_some()
    }

    /// `line` draws the event's control, told whether its details are open and what a press does.
    pub fn draw(
        &self,
        shown: Shown,
        line: impl FnOnce(bool, Click) -> Stateful<Div> + 'static,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let Shown {
            part,
            event,
            day,
            first,
            place,
        } = shown;
        let select = self.select.clone();
        let pressed = event.clone();
        let Some(detail) = self.detail.clone() else {
            let click = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(select) = &select {
                    select(&pressed, window, cx);
                }
            });
            return line(false, click).into_any_element();
        };
        // on a phone the details span the window between the insets every overlay keeps
        let (room, inset) = (
            window.viewport_size().width,
            tokens(window, cx).density("overlay-inset"),
        );
        let narrow = room < px(640.0);
        let (width, place) = if narrow {
            (room - inset * 2.0, Place { margin: inset, ..place })
        } else {
            (px(320.0), place)
        };
        let key = ElementId::from((
            ElementId::from((part.clone(), "details")),
            format!("{}/{}", day.0, event.id),
        ));
        let told = event.clone();
        let popover = Popover::new(key)
            .place(place)
            .trigger(move |popover, _, cx| {
                let handle = popover.clone();
                let toggle = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    if let Some(select) = &select {
                        select(&pressed, window, cx);
                    }
                    handle.toggle(window, cx);
                });
                line(popover.is_open(cx), toggle)
            })
            .content(move |_, _, window, cx| {
                let t = tokens(window, cx);
                let inside = detail(&told, window, cx);
                popup_surface(&t)
                    .flex()
                    .flex_col()
                    .w(width)
                    .p(px(14.0))
                    .gap(px(12.0))
                    .text_role(&t, TextRole::Body)
                    .child(inside)
            });
        let popover = match &self.open {
            Some(open) => popover.open(first && open.as_ref() == Some(&event.id)),
            None => popover,
        };
        match self.open_change.clone() {
            Some(change) => {
                let id = event.id.clone();
                popover
                    .on_open_change(move |open, window, cx| change(&open.then(|| id.clone()), window, cx))
                    .into_any_element()
            }
            None => popover.into_any_element(),
        }
    }
}
