//! Camera control (sokkel-design `parts/camera-control`): a pad with eight directions around a home
//! button, a zoom beside it, and the presets of the camera below them. A direction or a zoom works
//! while the user holds it.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Div, ElementId, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, Role, SharedString, Window,
    prelude::*, px,
};
use sokkel_gpui::{
    ButtonVariant, ControlSize, DragAt, DragPhase, Icon, IconButton, PaintExt, col, drag_area, focus, focus_outline,
    icons, probe, ring, row, tokens, word,
};

/// A direction in which a camera turns. Each value is -1, 0 or 1, where right and up are positive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraMove {
    pub pan: i8,
    pub tilt: i8,
}

/// A saved position of the camera.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraPreset {
    pub id: SharedString,
    pub name: SharedString,
}

impl CameraPreset {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }
}

type Told<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct CameraControl {
    id: ElementId,
    presets: Vec<CameraPreset>,
    preset: Option<SharedString>,
    disabled: bool,
    reason: Option<SharedString>,
    moved: Option<Told<Option<CameraMove>>>,
    zoomed: Option<Told<i8>>,
    homed: Option<Told<ClickEvent>>,
    sent: Option<Told<SharedString>>,
}

impl CameraControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            presets: Vec::new(),
            preset: None,
            disabled: false,
            reason: None,
            moved: None,
            zoomed: None,
            homed: None,
            sent: None,
        }
    }

    pub fn presets(mut self, presets: impl IntoIterator<Item = CameraPreset>) -> Self {
        self.presets = presets.into_iter().collect();
        self
    }

    /// The current preset of the camera.
    pub fn preset(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.preset = id.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The reason why the camera cannot turn now, for example because it is offline. Each of its
    /// buttons shows it.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Called with the direction while the user holds it, and with `None` when that ends. It ends
    /// when the user releases it, or when the control is disabled, loses the focus or is removed.
    /// When a window closes, there are no more calls, so the app must stop the camera itself.
    pub fn on_move(mut self, moved: impl Fn(&Option<CameraMove>, &mut Window, &mut App) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    /// Called with 1 or -1 while the user holds a zoom, and with 0 when that ends, as with
    /// [`CameraControl::on_move`].
    pub fn on_zoom(mut self, zoomed: impl Fn(&i8, &mut Window, &mut App) + 'static) -> Self {
        self.zoomed = Some(Rc::new(zoomed));
        self
    }

    /// Called on a press of the home button. Send the camera to its home position, with the zoom at
    /// the start.
    pub fn on_home(mut self, homed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.homed = Some(Rc::new(homed));
        self
    }

    pub fn on_preset(mut self, sent: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.sent = Some(Rc::new(sent));
        self
    }

    fn shut(&self) -> bool {
        self.disabled || self.reason.is_some()
    }
}

/// What a button held asks of the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asks {
    Move(CameraMove),
    Zoom(i8),
}

/// The button the pointer or a key holds.
struct Button {
    name: &'static str,
    asks: Asks,
    /// What has the focus while a key holds it.
    key: Option<FocusHandle>,
}

/// What is held now.
#[derive(Default)]
struct Held {
    /// The arrows wait for it.
    button: Option<Button>,
    /// The arrows held on the pad.
    arrows: Vec<CameraMove>,
    /// The move they add up to, as the camera was told.
    told: Option<CameraMove>,
    /// Whether the window was the active one when it was pressed: a stage's may never be.
    active: bool,
    /// Who is told when what is held ends without a release.
    moved: Option<Told<Option<CameraMove>>>,
    zoomed: Option<Told<i8>>,
}

type Stop = Rc<dyn Fn(&mut Window, &mut App)>;

impl Held {
    /// Whether what is held will hear no release: the window or the focus has gone elsewhere.
    fn left(&self, pad: &FocusHandle, window: &Window) -> bool {
        let key = self.button.as_ref().and_then(|button| button.key.as_ref());
        let away = |focus: &FocusHandle| !focus.is_focused(window);
        self.active && !window.is_window_active() || key.is_some_and(away) || !self.arrows.is_empty() && away(pad)
    }

    /// Lets go of everything, and says how the camera is told to stop when it was asked anything.
    fn stop(&mut self) -> Option<Stop> {
        self.arrows.clear();
        let button = self.button.take().map(|button| button.asks);
        let turning = self.told.take().is_some() || matches!(button, Some(Asks::Move(_)));
        let moved = self.moved.clone().filter(|_| turning);
        let zoomed = self.zoomed.clone().filter(|_| matches!(button, Some(Asks::Zoom(_))));
        (moved.is_some() || zoomed.is_some()).then(|| -> Stop {
            Rc::new(move |window, cx| {
                if let Some(moved) = &moved {
                    moved(&None, window, cx);
                }
                if let Some(zoomed) = &zoomed {
                    zoomed(&0, window, cx);
                }
            })
        })
    }

    /// Tells the camera what a button asks, or that it asks no more.
    fn told(&self, asks: Asks, on: bool) -> Stop {
        let (moved, zoomed) = (self.moved.clone(), self.zoomed.clone());
        Rc::new(move |window, cx| match asks {
            Asks::Move(way) => {
                if let Some(moved) = &moved {
                    moved(&on.then_some(way), window, cx);
                }
            }
            Asks::Zoom(by) => {
                if let Some(zoomed) = &zoomed {
                    zoomed(if on { &by } else { &0 }, window, cx);
                }
            }
        })
    }

    fn holds(&self, name: &str) -> bool {
        self.button.as_ref().is_some_and(|button| button.name == name)
    }

    /// The move the arrows add up to, opposite ones cancelling, where it is not what was told.
    fn news(&mut self) -> Option<Option<CameraMove>> {
        let sum = |way: fn(&CameraMove) -> i8| self.arrows.iter().map(way).sum::<i8>().signum();
        let now = CameraMove {
            pan: sum(|way| way.pan),
            tilt: sum(|way| way.tilt),
        };
        let now = (now != CameraMove::default()).then_some(now);
        (now != self.told).then(|| {
            self.told = now;
            now
        })
    }
}

fn way(pan: i8, tilt: i8) -> CameraMove {
    CameraMove { pan, tilt }
}

fn arrow(key: &str) -> Option<CameraMove> {
    Some(match key {
        "left" => way(-1, 0),
        "right" => way(1, 0),
        "up" => way(0, 1),
        "down" => way(0, -1),
        _ => return None,
    })
}

const PAD: [[(&str, Icon, i8, i8); 3]; 3] = [
    [
        ("upLeft", icons::ARROW_UP_LEFT, -1, 1),
        ("up", icons::ARROW_UP, 0, 1),
        ("upRight", icons::ARROW_UP_RIGHT, 1, 1),
    ],
    [
        ("left", icons::ARROW_LEFT, -1, 0),
        ("home", icons::HOUSE, 0, 0),
        ("right", icons::ARROW_RIGHT, 1, 0),
    ],
    [
        ("downLeft", icons::ARROW_DOWN_LEFT, -1, -1),
        ("down", icons::ARROW_DOWN, 0, -1),
        ("downRight", icons::ARROW_DOWN_RIGHT, 1, -1),
    ],
];

/// Presses a button of the control, when none is.
fn press(held: &Entity<Held>, button: Button, window: &mut Window, cx: &mut App) {
    let active = window.is_window_active();
    let tell = held.update(cx, |held, _| {
        if held.button.is_some() {
            return None;
        }
        let tell = held.told(button.asks, true);
        held.active = active;
        held.button = Some(button);
        Some(tell)
    });
    if let Some(tell) = tell {
        tell(window, cx);
    }
}

/// Lets go of the button, when it is the one held.
fn release(held: &Entity<Held>, name: &str, window: &mut Window, cx: &mut App) {
    let tell = held.update(cx, |held, _| {
        let button = held.button.take_if(|button| button.name == name)?;
        Some(held.told(button.asks, false))
    });
    if let Some(tell) = tell {
        tell(window, cx);
    }
}

impl CameraControl {
    /// A button that acts from its press to its release.
    fn holding(
        &self,
        name: &'static str,
        button: IconButton,
        asks: Asks,
        held: &Entity<Held>,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let held = held.clone();
        let area = (!self.shut()).then(|| {
            drag_area(
                (self.id.clone(), name),
                window,
                cx,
                move |at: &DragAt, window, cx| match at.phase {
                    DragPhase::Start => {
                        let key = None;
                        press(&held, Button { name, asks, key }, window, cx);
                    }
                    DragPhase::Move => {}
                    DragPhase::End => release(&held, name, window, cx),
                },
            )
        });
        row().relative().child(button).children(area)
    }

    fn zoom_button(
        &self,
        name: &'static str,
        icon: Icon,
        by: i8,
        held: &Entity<Held>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let label = word(cx, &format!("cameraControl.{name}"));
        let button = IconButton::new((self.id.clone(), name), icon, label)
            .map(|button| self.told_why(button))
            .variant(ButtonVariant::Secondary)
            .size(ControlSize::Md);
        let (down, up) = (held.clone(), held.clone());
        let takes = |key: &str| key == "enter" || key == "space";
        let asks = Asks::Zoom(by);
        self.holding(name, button, asks, held, window, cx)
            .when(!self.shut(), |zoom| {
                zoom.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if takes(&event.keystroke.key) && !event.is_held {
                        let key = window.focused(cx);
                        press(&down, Button { name, asks, key }, window, cx);
                    }
                })
                .on_key_up(move |event: &KeyUpEvent, window, cx| {
                    if takes(&event.keystroke.key) {
                        release(&up, name, window, cx);
                    }
                })
            })
    }

    /// A button of the control says nothing on hover but why it is shut.
    fn told_why(&self, button: IconButton) -> IconButton {
        match self.reason.clone() {
            Some(reason) => button.reason(reason),
            None => button.no_tooltip().disabled(self.disabled),
        }
    }
}

impl RenderOnce for CameraControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shut = self.shut();
        let held = window.use_keyed_state((self.id.clone(), "held"), cx, |window, cx| {
            cx.on_release_in(window, |held: &mut Held, window, cx| {
                if let Some(stop) = held.stop() {
                    stop(window, cx);
                }
            })
            .detach();
            Held::default()
        });
        let own = focus((self.id.clone(), "pad"), window, cx);
        // a camera goes on turning until it is told to stop
        let stop = held.update(cx, |held, _| {
            let zoomless = self.zoomed.is_none() && (held.holds("zoomIn") || held.holds("zoomOut"));
            let stop = match shut || zoomless || held.left(&own.handle, window) {
                true => held.stop(),
                false => None,
            };
            (held.moved, held.zoomed) = (self.moved.clone(), self.zoomed.clone());
            stop
        });
        if let Some(stop) = stop {
            window.defer(cx, move |window, cx| stop(window, cx));
        }
        let moved: Told<Option<CameraMove>> = self.moved.clone().unwrap_or_else(|| Rc::new(|_, _, _| {}));

        let mut rows = Vec::new();
        for line in PAD {
            let mut buttons = Vec::new();
            for (name, icon, pan, tilt) in line {
                let label = word(cx, &format!("cameraControl.{name}"));
                let button = IconButton::new((self.id.clone(), name), icon, label).size(ControlSize::Md);
                let button = self.told_why(button);
                buttons.push(if name == "home" {
                    let homed = self.homed.clone();
                    let button = button
                        .variant(ButtonVariant::Ghost)
                        .ink(t.color("foreground"))
                        .disabled(self.disabled || homed.is_none())
                        .on_click(move |event, window, cx| {
                            if let Some(homed) = &homed {
                                homed(event, window, cx);
                            }
                        });
                    row().child(button)
                } else {
                    let button = button.variant(ButtonVariant::Secondary).tab_stop(false);
                    self.holding(name, button, Asks::Move(way(pan, tilt)), &held, window, cx)
                });
            }
            rows.push(row().gap(px(4.0)).children(buttons));
        }

        let name = word(cx, "cameraControl.pad");
        let paint = |state: &str| t.paint(&format!("camera-control.base.{state}.pad"));
        let radius = t.radius("surface");
        let (pressed, told, homed) = (held.clone(), moved.clone(), self.homed.clone());
        let let_go = held.clone();
        let pad = col()
            .id((self.id.clone(), "pad"))
            .role(Role::Group)
            .aria_label(name.clone())
            .relative()
            .flex_none()
            .gap(px(4.0))
            .p(px(6.0))
            .rounded(radius)
            .paint(paint("rest"))
            .when(!shut, |pad| {
                pad.track_focus(&own.handle.clone().tab_stop(true))
                    .on_key_down(move |event, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if key == "home" {
                            if let Some(homed) = homed.as_ref().filter(|_| !event.is_held) {
                                homed(&ClickEvent::default(), window, cx);
                            }
                            cx.stop_propagation();
                        }
                        let Some(way) = arrow(key) else { return };
                        cx.stop_propagation();
                        let active = window.is_window_active();
                        let news = pressed.update(cx, |held, _| {
                            if held.button.is_some() || held.arrows.contains(&way) {
                                return None;
                            }
                            held.active = active;
                            held.arrows.push(way);
                            held.news()
                        });
                        if let Some(news) = news {
                            told(&news, window, cx);
                        }
                    })
                    .on_key_up(move |event, window, cx| {
                        let Some(way) = arrow(&event.keystroke.key) else { return };
                        let news = let_go.update(cx, |held, _| {
                            held.arrows.retain(|one| *one != way);
                            held.news()
                        });
                        if let Some(news) = news {
                            moved(&news, window, cx);
                        }
                    })
            })
            .children(rows)
            .when(own.visible, |pad| {
                let line = paint("focus").outline.unwrap_or_else(|| focus_outline(&t));
                pad.child(ring(line, radius, px(0.0)))
            })
            .child(probe(name));

        let zoom = self.zoomed.is_some().then(|| {
            let near = self.zoom_button("zoomIn", icons::ZOOM_IN, 1, &held, window, cx);
            let far = self.zoom_button("zoomOut", icons::ZOOM_OUT, -1, &held, window, cx);
            col().gap(px(4.0)).child(near).child(far)
        });
        let presets = (!self.presets.is_empty()).then(|| {
            let buttons = self.presets.iter().map(|preset| {
                let stands = self.preset.as_ref() == Some(&preset.id);
                let (sent, id) = (self.sent.clone(), preset.id.clone());
                sokkel_gpui::Button::new((self.id.clone(), preset.id.clone()), preset.name.clone())
                    .variant(if stands {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Outline
                    })
                    .size(ControlSize::Sm)
                    .pressed(stands)
                    .disabled(self.disabled || sent.is_none())
                    .reason(self.reason.clone())
                    .on_click(move |_, window, cx| {
                        if let Some(sent) = &sent {
                            sent(&id, window, cx);
                        }
                    })
            });
            row()
                .id((self.id.clone(), "presets"))
                .role(Role::Group)
                .aria_label(word(cx, "cameraControl.presets"))
                .flex_wrap()
                .gap(px(4.0))
                .children(buttons)
        });
        col()
            .gap(px(12.0))
            .child(row().gap(px(12.0)).child(pad).children(zoom))
            .children(presets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_add_up_and_opposites_cancel() {
        let mut held = Held::default();
        held.arrows.push(arrow("up").unwrap());
        assert_eq!(held.news(), Some(Some(way(0, 1))));
        assert_eq!(held.news(), None);
        held.arrows.push(arrow("left").unwrap());
        assert_eq!(held.news(), Some(Some(way(-1, 1))));
        held.arrows.push(arrow("down").unwrap());
        assert_eq!(held.news(), Some(Some(way(-1, 0))));
        held.arrows.clear();
        assert_eq!(held.news(), Some(None));
    }
}
