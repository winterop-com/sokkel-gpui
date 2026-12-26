//! Windowed pane (sokkel-ui `WindowedPane`): a pane with a button that opens the same content near the full size of the
//! app's window. An example is an editor with a reference beside it.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, ElementId, Entity, Pixels, Role, SharedString, Window, div, prelude::*, px};

use super::SplitPane;
use crate::{
    ControlSize, IconButton, Layer, PaintExt, TextExt, TextRole, col, icons, innermost, over_window, probe, row,
    scroll_area, tokens,
    widgets::dialog::{Act, DialogState, backdrop, on_top},
    widgets::values::Change,
    within, word,
};

/// The place where the content of a [`WindowedPane`] is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowedPlace {
    Pane,
    Window,
}

/// The pane around what is drawn now, for its button.
#[derive(Clone)]
struct Around {
    place: WindowedPlace,
    open: Act,
}

/// A button that opens the [`WindowedPane`] around it, for a pane that has it in a head of its own (with
/// [`WindowedPane::own_button`]). It shows nothing outside a pane, or in the pane's window.
#[derive(IntoElement)]
pub struct WindowedPaneButton {
    size: ControlSize,
    label: Option<SharedString>,
}

impl Default for WindowedPaneButton {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowedPaneButton {
    pub fn new() -> Self {
        Self {
            size: ControlSize::Xs,
            label: None,
        }
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Its name, if "Expand" does not tell enough.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for WindowedPaneButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let around = innermost::<Around>(cx).filter(|around| around.place == WindowedPlace::Pane);
        let label = self.label.unwrap_or_else(|| word(cx, "windowedPane.expand"));
        div().flex_none().children(around.map(|around| {
            IconButton::new("expand", icons::MAXIMIZE_2, label)
                .size(self.size)
                .on_click(move |_, window, cx| (around.open)(window, cx))
        }))
    }
}

type Content = Rc<dyn Fn(WindowedPlace, &mut Window, &mut App) -> AnyElement>;

/// The pane. It fills its container. While its window is open, the pane shows a text that its content is there, unless
/// it keeps the content.
#[derive(IntoElement)]
pub struct WindowedPane {
    id: ElementId,
    title: SharedString,
    content: Content,
    aside: Option<AnyElement>,
    keep: bool,
    own_button: bool,
    fullscreen: bool,
    close: Option<SharedString>,
    away: Option<SharedString>,
    open: Option<bool>,
    change: Option<Change<bool>>,
}

impl WindowedPane {
    /// `content` draws the content of the pane, in the pane or in its window.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        content: impl Fn(WindowedPlace, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            content: Rc::new(move |place, window, cx| content(place, window, cx).into_any_element()),
            aside: None,
            keep: false,
            own_button: false,
            fullscreen: false,
            close: None,
            away: None,
            open: None,
            change: None,
        }
    }

    /// Content beside the main content, only in the window, such as a reference. In a narrow window, it is below the
    /// content.
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }

    /// The pane keeps its content while the window shows a copy. An example is two editors of one
    /// [`crate::SharedDocument`], where the content makes one editor for each place.
    pub fn keep_pane(mut self) -> Self {
        self.keep = true;
        self
    }

    /// The content draws a [`WindowedPaneButton`] itself. Without it, the pane has the button in its corner.
    pub fn own_button(mut self) -> Self {
        self.own_button = true;
        self
    }

    /// Makes the app's own window full screen while the pane's window is open. When it closes, the app's window goes
    /// back, unless it was full screen before.
    pub fn fullscreen(mut self) -> Self {
        self.fullscreen = true;
        self
    }

    /// The words of the button that closes the window.
    pub fn close_label(mut self, words: impl Into<SharedString>) -> Self {
        self.close = Some(words.into());
        self
    }

    /// The text in the pane while its content is in the window.
    pub fn away_words(mut self, words: impl Into<SharedString>) -> Self {
        self.away = Some(words.into());
        self
    }

    /// Whether the window is open, when the app controls it with [`WindowedPane::on_open_change`]. Without it, the pane
    /// controls this itself.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for WindowedPane {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| false);
        let open = self.open.unwrap_or(*own.read(cx));
        let (held, change) = (self.open.is_some(), self.change);
        let set = move |to: bool| -> Act {
            let (own, change) = (own.clone(), change.clone());
            Rc::new(move |window, cx| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = to;
                        cx.notify();
                    });
                }
                if let Some(change) = &change {
                    change(&to, window, cx);
                }
            })
        };
        let group = SharedString::from("windowed-pane");
        let pane = div()
            .id(self.id.clone())
            .group(group.clone())
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .min_h_0();
        let pane = if open && !self.keep {
            pane.child(
                row()
                    .flex_1()
                    .min_h(px(96.0))
                    .justify_center()
                    .px(px(16.0))
                    .rounded(t.radius("surface"))
                    .border_1()
                    .border_dashed()
                    .border_color(t.color("border"))
                    .text_role(&t, TextRole::Body)
                    .text_color(t.color("muted-foreground"))
                    .child(self.away.unwrap_or_else(|| word(cx, "windowedPane.away"))),
            )
        } else {
            let around = Around {
                place: WindowedPlace::Pane,
                open: set(true),
            };
            let content = (self.content)(WindowedPlace::Pane, window, cx);
            let corner = (!self.own_button).then(|| {
                div()
                    .absolute()
                    .top(px(8.0))
                    .right(px(8.0))
                    .rounded(t.radius("md"))
                    .border_1()
                    .border_color(t.color("border"))
                    .bg(t.color("background"))
                    .when(!t.phone, |corner| {
                        corner.opacity(0.0).group_hover(group, |corner| corner.opacity(1.0))
                    })
                    .child(within(around.clone(), WindowedPaneButton::new()))
            });
            pane.child(within(around, content)).children(corner)
        };
        let shown = open.then(|| {
            let state = window.use_keyed_state((self.id.clone(), "window"), cx, DialogState::new);
            let (id, title, content, aside, close) = (self.id, self.title, self.content, self.aside, set(false));
            let label = self.close.unwrap_or_else(|| word(cx, "windowedPane.close"));
            if self.fullscreen {
                window.use_keyed_state((id.clone(), "screen"), cx, Screen::take);
            }
            over_window(Layer::Dialog, move |room, window, cx| {
                shown(id, title, content, aside, (label, close), &state, room, window, cx)
            })
        });
        pane.children(shown)
    }
}

/// The whole screen, held from when a pane's window opens until it is drawn no more.
struct Screen;

impl Screen {
    fn take(window: &mut Window, cx: &mut Context<Self>) -> Self {
        if !window.is_fullscreen() {
            window.defer(cx, |window, _| window.toggle_fullscreen());
            cx.on_release_in(window, |_, window, _| {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
            })
            .detach();
        }
        Self
    }
}

/// The content in its window, a margin all round.
fn shown(
    id: ElementId,
    title: SharedString,
    content: Content,
    aside: Option<AnyElement>,
    (label, close): (SharedString, Act),
    state: &Entity<DialogState>,
    room: gpui::Size<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let focus = state.read(cx).focus.clone();
    let margin = if t.phone { px(12.0) } else { px(24.0) };
    let shut = close.clone();
    let head = row()
        .flex_none()
        .min_h(t.density("panel-head"))
        .gap(px(8.0))
        .px(t.density("panel-pad"))
        .border_b_1()
        .border_color(t.color("border"))
        .child(
            div()
                .id("title")
                .role(Role::Heading)
                .aria_level(2)
                .aria_label(title.clone())
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(&t, TextRole::SectionTitle)
                .child(title.clone()),
        )
        .child(
            IconButton::new("close", icons::X, label)
                .size(ControlSize::Sm)
                .on_click(move |_, window, cx| shut(window, cx)),
        );
    let around = Around {
        place: WindowedPlace::Window,
        open: Rc::new(|_, _| {}),
    };
    let content = col()
        .id("content")
        .size_full()
        .min_w_0()
        .min_h_0()
        .p(px(16.0))
        .child(within(around, content(WindowedPlace::Window, window, cx)));
    let body = match aside {
        Some(aside) => {
            let pad = t.density("panel-pad");
            let aside = scroll_area("aside", window, cx, |area| area.p(pad).child(aside));
            let aside = col().size_full().min_h_0().bg(t.color("panel-ground")).child(aside);
            SplitPane::new("beside", content, aside)
                .default_share(0.7)
                .narrow_below(px(720.0))
                .into_any_element()
        }
        None => content.into_any_element(),
    };
    let paint = |state: &str, piece: &str| t.paint(&format!("dialog.base.{state}.{piece}"));
    let radius = t.radius("surface");
    let name = format!("{title} dialog");
    let sheet = col()
        .id("box")
        .role(Role::Dialog)
        .aria_label(title)
        .relative()
        .occlude()
        .paint(paint("rest", "box"))
        .text_role(&t, TextRole::Body)
        .w(room.width - margin * 2.0)
        .h(room.height - margin * 2.0)
        .border_1()
        .rounded(radius)
        .overflow_hidden()
        .elevation(&t, "dialog")
        .child(probe(name))
        .child(head)
        .child(div().flex().flex_1().min_h_0().w_full().child(body))
        .when(!on_top(state, window, cx), |sheet| {
            sheet.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius - px(1.0))
                    .paint(paint("nested", "nestedShade")),
            )
        })
        .on_click(|_, _, cx| cx.stop_propagation());
    backdrop(
        id,
        &focus,
        room,
        &t,
        true,
        Some(close.clone()),
        Some(close),
        sheet.into_any_element(),
    )
}
