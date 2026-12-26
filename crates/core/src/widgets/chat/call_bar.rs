//! Call bar (sokkel-design `parts/call-bar`): the controls of a call. The bar floats on top of the picture or is docked
//! across its bottom.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, KeyDownEvent, Pixels, Role, SharedString, Stateful,
    Window, div, prelude::*, px,
};

use super::emoji_picker::{PickedEmoji, Select};
use super::walk;
use super::writing::{Hear, Press};
use crate::{
    Align, Focus, Icon, Menu, MenuItem, PaintExt, Place, ReactionBar, Shortcut, Side, TextExt, TextRole, Tokens,
    Tooltip, col, focus_outline, icons, listen, own_width, pressable, ring, row, shortcut_label, tokens, word,
};

/// The menus of the bar and its reactions. Only one is open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallBarMenu {
    Microphone,
    Camera,
    Reactions,
    More,
}

/// One list of devices, such as the microphones or the speakers, and the device in use.
#[derive(Clone)]
pub struct CallDevices {
    label: SharedString,
    devices: Vec<(SharedString, SharedString)>,
    selected: Option<SharedString>,
    select: Rc<dyn Fn(&SharedString, &mut Window, &mut App)>,
}

impl CallDevices {
    /// The devices by id and name. `select` is called with the id of the chosen device.
    pub fn new<I: Into<SharedString>, N: Into<SharedString>>(
        label: impl Into<SharedString>,
        devices: impl IntoIterator<Item = (I, N)>,
        select: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            devices: devices.into_iter().map(|(id, name)| (id.into(), name.into())).collect(),
            selected: None,
            select: Rc::new(select),
        }
    }

    pub fn selected(mut self, id: impl Into<SharedString>) -> Self {
        self.selected = Some(id.into());
        self
    }
}

type Turn = Hear<bool>;

/// The bar of controls. Each control shows only if the app gives its action.
///
/// The width of the bar's own container controls what shows. As the container becomes narrower, the share and hand
/// buttons move into More first, and then the devices.
#[derive(IntoElement)]
pub struct CallBar {
    id: ElementId,
    microphone: Option<(bool, Turn)>,
    microphones: Vec<CallDevices>,
    camera: Option<(bool, Turn)>,
    cameras: Vec<CallDevices>,
    share: Option<(bool, Turn)>,
    react: Option<Select>,
    reactions: ReactionBar,
    hand: Option<(bool, Turn)>,
    more: Vec<MenuItem>,
    leave: Option<Press>,
    open: Option<Option<CallBarMenu>>,
    default_open: Option<CallBarMenu>,
    open_change: Option<Rc<dyn Fn(&Option<CallBarMenu>, &mut Window, &mut App)>>,
    docked: bool,
    keys: [Option<SharedString>; 2],
}

impl CallBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            microphone: None,
            microphones: Vec::new(),
            camera: None,
            cameras: Vec::new(),
            share: None,
            react: None,
            reactions: ReactionBar::new((id.clone(), "reactions")),
            hand: None,
            more: Vec::new(),
            leave: None,
            open: None,
            default_open: None,
            open_change: None,
            docked: false,
            keys: [None, None],
            id,
        }
    }

    /// Whether the microphone is muted. `change` is called with the new state: true to mute.
    pub fn microphone(mut self, muted: bool, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.microphone = Some((muted, Rc::new(change)));
        self
    }

    /// The microphones and speakers, in the menu of the chevron beside the microphone.
    pub fn microphones(mut self, lists: impl IntoIterator<Item = CallDevices>) -> Self {
        self.microphones = lists.into_iter().collect();
        self
    }

    /// Whether the camera is off. `change` is called with the new state: true to turn it off.
    pub fn camera(mut self, off: bool, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.camera = Some((off, Rc::new(change)));
        self
    }

    pub fn cameras(mut self, lists: impl IntoIterator<Item = CallDevices>) -> Self {
        self.cameras = lists.into_iter().collect();
        self
    }

    pub fn share(mut self, sharing: bool, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.share = Some((sharing, Rc::new(change)));
        self
    }

    /// Adds the reactions. Called with the chosen emoji.
    pub fn on_react(mut self, react: impl Fn(&PickedEmoji, &mut Window, &mut App) + 'static) -> Self {
        self.react = Some(Rc::new(react));
        self
    }

    /// The reaction bar that the reactions button opens, with its own reactions and full list.
    pub fn reactions(mut self, bar: ReactionBar) -> Self {
        self.reactions = bar;
        self
    }

    pub fn hand(mut self, raised: bool, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.hand = Some((raised, Rc::new(change)));
        self
    }

    /// The app's own rows in the More menu.
    pub fn more(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.more = items.into_iter().collect();
        self
    }

    pub fn on_leave(mut self, leave: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.leave = Some(Rc::new(leave));
        self
    }

    /// Which menu is open, when the app controls it. Use it together with [`CallBar::on_open_menu_change`].
    pub fn open_menu(mut self, menu: Option<CallBarMenu>) -> Self {
        self.open = Some(menu);
        self
    }

    pub fn default_open_menu(mut self, menu: CallBarMenu) -> Self {
        self.default_open = Some(menu);
        self
    }

    pub fn on_open_menu_change(
        mut self,
        change: impl Fn(&Option<CallBarMenu>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }

    /// Makes the bar a strip across the bottom of the call. Without it, the bar floats on top of the call.
    pub fn docked(mut self) -> Self {
        self.docked = true;
        self
    }

    /// Binds Mod+D to the microphone and Mod+E to the camera. The keys also work in a text field.
    pub fn shortcuts(self) -> Self {
        self.shortcut_keys("mod-d", "mod-e")
    }

    /// The app's own keys for the microphone and the camera. With none for one of them, that control has no key.
    pub fn shortcut_keys<'a>(
        mut self,
        microphone: impl Into<Option<&'a str>>,
        camera: impl Into<Option<&'a str>>,
    ) -> Self {
        self.keys = [microphone.into(), camera.into()].map(|keys| keys.map(|keys| keys.to_string().into()));
        self
    }
}

/// The bar's room, below which it moves controls into More.
const MID: Pixels = px(576.0);
const NARROW: Pixels = px(416.0);
/// The bar's menus stand clear of its pad and edge.
const MENU_GAP: Pixels = px(12.0);

/// How the controls are drawn.
struct Look<'a> {
    t: &'a Tokens,
    side: Pixels,
}

impl Look<'_> {
    fn paint(&self, state: &str, piece: &str) -> crate::Paint {
        self.t.paint(&format!("call-bar.base.{state}.{piece}"))
    }

    /// A round button in the paint of its state, square on the side where another joins it.
    fn round(
        &self,
        button: Stateful<Div>,
        focus: &Focus,
        piece: &str,
        state: &str,
        joined: Option<Side>,
    ) -> Stateful<Div> {
        let hover = match state {
            "off" => "off+hover",
            "rest" => "hover",
            state => state,
        };
        let (rest, hover) = (self.paint(state, piece), self.paint(hover, piece));
        let radius = self.side / 2.0;
        fn square<E: Styled>(el: E, joined: Option<Side>) -> E {
            match joined {
                Some(Side::Left) => el.rounded_l(px(0.0)),
                Some(Side::Right) => el.rounded_r(px(0.0)),
                _ => el,
            }
        }
        square(button.rounded(radius), joined)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(self.side)
            .bg(rest.ground.unwrap_or_default())
            .text_color(rest.ink.unwrap_or_default())
            .hover(move |b| {
                b.bg(hover.ground.unwrap_or_default())
                    .text_color(hover.ink.unwrap_or_default())
            })
            .children(rest.ring.map(|(color, width)| {
                div()
                    .absolute()
                    .inset(-width)
                    .rounded(radius + width)
                    .border(width)
                    .border_color(color)
            }))
            .when(focus.visible, |b| {
                b.child(square(ring(focus_outline(self.t), radius, px(0.0)), joined))
            })
    }
}

fn rows(lists: &[CallDevices]) -> Vec<MenuItem> {
    let mut rows = Vec::new();
    for (i, list) in lists.iter().enumerate() {
        if i > 0 {
            rows.push(MenuItem::Separator);
        }
        rows.push(MenuItem::label(list.label.clone()));
        rows.extend(list.devices.iter().map(|(id, name)| {
            let (select, id) = (list.select.clone(), id.clone());
            MenuItem::radio(
                name.clone(),
                list.selected.as_ref() == Some(&id),
                move |_, window, cx| select(&id, window, cx),
            )
        }));
    }
    rows
}

/// A toggle with its two icons and names, and the devices beside it.
struct Split {
    menu: CallBarMenu,
    ids: [&'static str; 2],
    off: bool,
    turn: Turn,
    lists: Vec<CallDevices>,
    icon: Icon,
    label: SharedString,
    devices: SharedString,
    keys: Option<SharedString>,
}

impl RenderOnce for CallBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // two bars of one parent keep apart what they remember
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl CallBar {
    fn drawn(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let wide = width.is_none_or(|width| width >= MID);
        let roomy = width.is_none_or(|width| width >= NARROW);
        let size = t.density("control-lg");
        let look = Look {
            t: &t,
            side: t.target(size),
        };
        let corner = size / 2.0 + px(6.0);

        let own = window.use_keyed_state((self.id.clone(), "menu"), cx, |_, _| self.default_open);
        let listing = window.use_keyed_state((self.id.clone(), "listing"), cx, |_, _| false);
        let menu = self.open.unwrap_or(*own.read(cx));
        let set = {
            let (held, change) = (self.open.is_some(), self.open_change.clone());
            Rc::new(move |menu: Option<CallBarMenu>, window: &mut Window, cx: &mut App| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = menu;
                        cx.notify();
                    });
                }
                if let Some(change) = &change {
                    change(&menu, window, cx);
                }
            })
        };
        let opener = |name: CallBarMenu| {
            let set = set.clone();
            move |open: &bool, window: &mut Window, cx: &mut App| {
                if *open {
                    set(Some(name), window, cx);
                } else if menu == Some(name) {
                    set(None, window, cx);
                }
            }
        };

        let turns = [&self.microphone, &self.camera];
        let mut bound = Vec::new();
        for ((keys, turn), label) in self.keys.iter().zip(turns).zip(["Microphone", "Camera"]) {
            if let (Some(keys), Some((off, turn))) = (keys, turn.clone()) {
                bound.push(
                    Shortcut::new(keys, move |window, cx| turn(&!off, window, cx))
                        .label(word(cx, &format!("callBar.shortcut{label}")))
                        .group(word(cx, "callBar.shortcutGroup"))
                        .in_fields(),
                );
            }
        }
        if !bound.is_empty() {
            listen(self.id.clone(), bound, window, cx);
        }

        let mut handles: Vec<FocusHandle> = Vec::new();
        let mut controls: Vec<AnyElement> = Vec::new();
        let [microphone_keys, camera_keys] = self.keys.clone();
        let splits = [
            self.microphone.clone().map(|(off, turn)| Split {
                menu: CallBarMenu::Microphone,
                ids: ["microphone", "microphones"],
                off,
                turn,
                lists: self.microphones.clone(),
                icon: if off { icons::MIC_OFF } else { icons::MIC },
                label: word(cx, if off { "callBar.unmute" } else { "callBar.mute" }),
                devices: word(cx, "callBar.microphoneDevices"),
                keys: microphone_keys,
            }),
            self.camera.clone().map(|(off, turn)| Split {
                menu: CallBarMenu::Camera,
                ids: ["camera", "cameras"],
                off,
                turn,
                lists: self.cameras.clone(),
                icon: if off { icons::VIDEO_OFF } else { icons::VIDEO },
                label: word(cx, if off { "callBar.cameraOn" } else { "callBar.cameraOff" }),
                devices: word(cx, "callBar.cameraDevices"),
                keys: camera_keys,
            }),
        ];
        for split in splits.into_iter().flatten() {
            let joined = roomy && !split.lists.is_empty();
            let state = if split.off { "off" } else { "rest" };
            let (button, focus) = pressable(split.ids[0], split.label.clone(), window, cx);
            handles.push(focus.handle.clone());
            let (off, turn) = (split.off, split.turn);
            let toggle = look
                .round(button, &focus, "control", state, joined.then_some(Side::Right))
                .w(look.side)
                .when(joined, |b| b.pl(px(4.0)).pr(px(2.0)))
                .when_some(split.keys.clone(), |b, keys| b.aria_keyshortcuts(keys))
                .child(split.icon.size(px(16.0)))
                .on_click(move |_, window, cx| turn(&!off, window, cx));
            let toggle = Tooltip::new(split.label)
                .keys(split.keys.map(|keys| shortcut_label(&keys, cx)))
                .on(split.ids[0], focus.visible, toggle, window, cx);
            if !joined {
                controls.push(toggle.into_any_element());
                continue;
            }
            let (button, focus) = pressable(split.ids[1], split.devices.clone(), window, cx);
            handles.push(focus.handle.clone());
            let open = menu == Some(split.menu);
            let state = if open && !split.off { "open" } else { state };
            let chevron = look
                .round(button, &focus, "devices", state, Some(Side::Left))
                .w(px(if t.phone { 32.0 } else { 24.0 }))
                .aria_expanded(open)
                .child(icons::CHEVRON_UP.size(px(14.0)));
            let (name, id) = (split.devices, split.ids[1]);
            let devices = Menu::new((self.id.clone(), id), rows(&split.lists))
                .place(Place::new(Side::Top, Align::Start).gap(MENU_GAP))
                .corner(corner)
                .open(open)
                .on_open_change(opener(split.menu))
                .trigger(move |handle, window, cx| {
                    let chevron = chevron.on_click(handle.toggles());
                    Tooltip::new(name).on(id, focus.visible && !open, chevron, window, cx)
                });
            controls.push(row().flex_none().child(toggle).child(devices).into_any_element());
        }

        let mut press = |id: &'static str,
                         words: &str,
                         icon: Icon,
                         on: bool,
                         opens: bool,
                         click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
                         handles: &mut Vec<FocusHandle>,
                         window: &mut Window,
                         cx: &mut App| {
            let name = word(cx, words);
            let (button, focus) = pressable(id, name.clone(), window, cx);
            handles.push(focus.handle.clone());
            let face = look
                .round(button, &focus, "control", if on { "pressed" } else { "rest" }, None)
                .w(look.side)
                .aria_toggled(on.into())
                .when(opens, |face| face.aria_expanded(on))
                .child(icon.size(px(16.0)))
                .on_click(click);
            controls.push(
                Tooltip::new(name)
                    .on(id, focus.visible, face, window, cx)
                    .into_any_element(),
            );
        };
        if let Some((on, turn)) = self.share.clone().filter(|_| wide) {
            let click = Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| turn(&!on, window, cx));
            press(
                "share",
                "callBar.share",
                icons::SCREEN_SHARE,
                on,
                false,
                click,
                &mut handles,
                window,
                cx,
            );
        }
        let reacting = self.react.is_some() && menu == Some(CallBarMenu::Reactions);
        let mut toggle = None;
        if self.react.is_some() {
            let set = set.clone();
            let click = Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                set((!reacting).then_some(CallBarMenu::Reactions), window, cx)
            });
            press(
                "react",
                "callBar.reactions",
                icons::SMILE_PLUS,
                reacting,
                true,
                click,
                &mut handles,
                window,
                cx,
            );
            toggle = handles.last().cloned();
        }
        if let Some((on, turn)) = self.hand.clone().filter(|_| wide) {
            let click = Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| turn(&!on, window, cx));
            press(
                "hand",
                "callBar.raiseHand",
                icons::HAND,
                on,
                false,
                click,
                &mut handles,
                window,
                cx,
            );
        }

        let mut moved: Vec<MenuItem> = Vec::new();
        let lists = [
            (
                "callBar.microphone",
                icons::MIC,
                &self.microphones,
                self.microphone.is_some(),
            ),
            ("callBar.camera", icons::VIDEO, &self.cameras, self.camera.is_some()),
        ];
        for (words, icon, lists, offered) in lists {
            if !roomy && offered && !lists.is_empty() {
                moved.push(MenuItem::sub(word(cx, words), rows(lists)).icon(icon));
            }
        }
        let turns = [
            ("callBar.share", icons::SCREEN_SHARE, self.share),
            ("callBar.raiseHand", icons::HAND, self.hand),
        ];
        for (words, icon, turn) in turns {
            if let Some((on, turn)) = turn.filter(|_| !wide) {
                let check = MenuItem::check(word(cx, words), on, move |_, window, cx| turn(&!on, window, cx));
                moved.push(check.icon(icon));
            }
        }
        if !moved.is_empty() && !self.more.is_empty() {
            moved.push(MenuItem::Separator);
        }
        moved.extend(self.more);
        if !moved.is_empty() {
            let name = word(cx, "callBar.more");
            let (button, focus) = pressable("more", name.clone(), window, cx);
            handles.push(focus.handle.clone());
            let open = menu == Some(CallBarMenu::More);
            let face = look
                .round(button, &focus, "control", if open { "open" } else { "rest" }, None)
                .w(look.side)
                .aria_expanded(open)
                .child(icons::ELLIPSIS.size(px(16.0)));
            let more = Menu::new((self.id.clone(), "more"), moved)
                .place(Place::new(Side::Top, Align::Center).gap(MENU_GAP))
                .corner(corner)
                .open(open)
                .on_open_change(opener(CallBarMenu::More))
                .trigger(move |handle, window, cx| {
                    let face = face.on_click(handle.toggles());
                    Tooltip::new(name).on("more", focus.visible && !open, face, window, cx)
                });
            controls.push(more.into_any_element());
        }
        if let Some(leave) = self.leave {
            let name = word(cx, "callBar.leave");
            let (button, focus) = pressable("leave", name.clone(), window, cx);
            handles.push(focus.handle.clone());
            let face = look
                .round(button, &focus, "leave", "rest", None)
                .map(|b| {
                    if wide {
                        b.px(px(16.0)).gap(px(6.0))
                    } else {
                        b.w(look.side)
                    }
                })
                .text_role(&t, TextRole::Action)
                .child(icons::PHONE_OFF.size(px(16.0)))
                .when(wide, |b| b.child(name.clone()))
                .on_click(move |event, window, cx| leave(event, window, cx));
            let tip = Tooltip::new(name).on("leave", focus.visible, face, window, cx);
            controls.push(tip.into_any_element());
        }

        let tray = self.react.filter(|_| reacting).map(|react| {
            let (listing, set) = (listing.clone(), set.clone());
            let bar = self
                .reactions
                .unframed()
                .takes_focus()
                .label(word(cx, "callBar.reactions"))
                .picker_popup(MENU_GAP, corner)
                .on_more_open_change(move |open, _, cx| listing.update(cx, |listing, _| *listing = *open))
                .on_react(move |picked, window, cx| react(picked, window, cx));
            row()
                .id("tray")
                .max_w_full()
                .min_w_0()
                .justify_center()
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        set(None, window, cx);
                        if let Some(toggle) = &toggle {
                            window.focus(toggle, cx);
                        }
                    }
                })
                .child(bar)
        });
        let panel = col()
            .id("panel")
            .max_w_full()
            .min_w_0()
            .items_center()
            .gap(px(6.0))
            .when(!self.docked, |panel| {
                panel
                    .p(px(6.0))
                    .border_1()
                    .paint(t.paint("call-bar.base.rest.bar"))
                    .map(|panel| {
                        if reacting {
                            panel.rounded(corner)
                        } else {
                            panel.rounded_full()
                        }
                    })
                    .elevation(&t, "pop")
            })
            .when(reacting, |panel| {
                panel.on_mouse_down_out(move |_, window, cx| {
                    // a press in the full list, which stands over the bar, is its own
                    if !*listing.read(cx) {
                        set(None, window, cx);
                    }
                })
            })
            .children(tray)
            .child(
                row()
                    .id("controls")
                    .role(Role::Toolbar)
                    .aria_label(word(cx, "callBar.label"))
                    .max_w_full()
                    .min_w_0()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(8.0))
                    .on_key_down(walk(handles))
                    .children(controls),
            );
        row()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .justify_center()
            .when(self.docked, |frame| {
                let paint = t.paint("call-bar.base.rest.frame");
                frame
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(paint.rule.unwrap_or_default())
                    .bg(paint.ground.unwrap_or_default())
            })
            .child(ruler)
            .child(panel)
    }
}
