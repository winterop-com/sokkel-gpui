//! Account menu (sokkel-ui `AccountMenu`): who is signed in, at the foot of the rail. It opens a menu with the
//! settings, the appearance, the keyboard shortcuts and sign-out.

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, ImageSource, ObjectFit, SharedString, Window, div, img, prelude::*, px};

use crate::{
    Align, Icon, Menu, MenuItem, PaintExt, Place, RailFoot, Side, TextExt, TextRole, Tokens, Tooltip, Weight, col,
    focus_outline, icons, own_width, pressable, ring, row, tokens, word,
};

/// Narrower than this, the row leaves the detail to the menu's head.
const DETAIL: f32 = 208.0;

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
struct Who {
    name: SharedString,
    detail: Option<SharedString>,
    location: Option<SharedString>,
    image: Option<ImageSource>,
    local: bool,
}

impl Who {
    fn avatar(&self, side: f32, t: &Tokens) -> impl IntoElement + use<> {
        let (ground, ink) = if self.local {
            ("muted", "muted-foreground")
        } else {
            ("primary", "primary-foreground")
        };
        let initial: String = self
            .name
            .chars()
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .collect();
        row()
            .relative()
            .flex_none()
            .justify_center()
            .size(px(side))
            .rounded_full()
            .bg(t.color(ground))
            .text_color(t.color(ink))
            .text_role(t, TextRole::Help)
            .weight(t, Weight::Semibold)
            .map(|face| {
                if self.local {
                    face.child(icons::USER.size(px((side * 0.62).round())))
                } else {
                    face.child(initial)
                }
            })
            .children(self.image.clone().filter(|_| !self.local).map(|image| {
                img(image)
                    .absolute()
                    .inset_0()
                    .size(px(side))
                    .rounded_full()
                    .object_fit(ObjectFit::Cover)
            }))
    }

    /// The name, and the detail beside it where there is room.
    fn words(&self, detailed: bool, t: &Tokens) -> gpui::Div {
        div()
            .flex()
            .items_baseline()
            .min_w_0()
            .gap(px(6.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .weight(t, Weight::Medium)
                    .child(self.name.clone()),
            )
            .children(self.detail.clone().filter(|_| detailed).map(|detail| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child(detail)
            }))
    }
}

/// Its place is [`crate::Rail::foot`], which gives the `room` for it.
#[derive(IntoElement)]
pub struct AccountMenu {
    id: ElementId,
    room: RailFoot,
    who: Who,
    settings: Option<Act>,
    appearance: Option<Act>,
    shortcuts: Option<Act>,
    sign_out: Option<Act>,
    sign_in: Option<Act>,
    items: Vec<MenuItem>,
    default_open: bool,
}

impl AccountMenu {
    pub fn new(id: impl Into<ElementId>, room: RailFoot, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            room,
            who: Who {
                name: name.into(),
                detail: None,
                location: None,
                image: None,
                local: false,
            },
            settings: None,
            appearance: None,
            shortcuts: None,
            sign_out: None,
            sign_in: None,
            items: Vec::new(),
            default_open: false,
        }
    }

    /// A short word about the account beside the name, such as its role.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.who.detail = Some(detail.into());
        self
    }

    /// Where the person is signed in, such as a host. It shows in the head of the menu.
    pub fn location(mut self, location: impl Into<SharedString>) -> Self {
        self.who.location = Some(location.into());
        self
    }

    /// The person's picture. It replaces the initial after it loads.
    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.who.image = image.into();
        self
    }

    /// No one is signed in. A neutral figure replaces the initial, and there is no sign-out.
    pub fn local(mut self) -> Self {
        self.who.local = true;
        self
    }

    pub fn on_settings(mut self, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.settings = Some(Rc::new(act));
        self
    }

    pub fn on_appearance(mut self, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.appearance = Some(Rc::new(act));
        self
    }

    /// Opens the keyboard shortcuts. The `?` key does the same.
    pub fn on_shortcuts(mut self, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.shortcuts = Some(Rc::new(act));
        self
    }

    pub fn on_sign_out(mut self, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.sign_out = Some(Rc::new(act));
        self
    }

    /// Adds sign-in in the place of sign-out, where no one is signed in.
    pub fn on_sign_in(mut self, act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.sign_in = Some(Rc::new(act));
        self
    }

    /// The app's own rows, above sign-out.
    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    fn rows(&mut self, phone: bool, cx: &App) -> Vec<MenuItem> {
        let who = self.who.clone();
        let mut rows = vec![
            MenuItem::drawn(move |window, cx| {
                let t = tokens(window, cx);
                let location = who.location.clone().map(|location| {
                    div()
                        .truncate()
                        .code_role(&t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .child(location)
                });
                row()
                    .gap(px(10.0))
                    .p(px(8.0))
                    .text_role(&t, TextRole::Body)
                    .child(who.avatar(32.0, &t))
                    .child(col().flex_1().min_w_0().child(who.words(true, &t)).children(location))
            }),
            MenuItem::Separator,
        ];
        let action = |icon: Icon, name: &str, act: Act| {
            MenuItem::action(word(cx, name), move |_, window, cx| act(window, cx)).icon(icon)
        };
        let settings = self.settings.take();
        rows.extend(settings.map(|act| action(icons::SETTINGS, "accountMenu.settings", act).into()));
        let appearance = self.appearance.take();
        rows.extend(appearance.map(|act| action(icons::PALETTE, "accountMenu.appearance", act).into()));
        let shortcuts = self.shortcuts.take().filter(|_| !phone);
        rows.extend(shortcuts.map(|act| {
            let row = action(icons::KEYBOARD, "accountMenu.shortcuts", act);
            row.shortcut("?").into()
        }));
        rows.append(&mut self.items);
        let leave = match (self.sign_out.take().filter(|_| !self.who.local), self.sign_in.take()) {
            (Some(act), _) => Some(action(icons::LOG_OUT, "accountMenu.signOut", act)),
            (None, Some(act)) => Some(action(icons::LOG_IN, "accountMenu.signIn", act)),
            (None, None) => None,
        };
        if let Some(leave) = leave {
            rows.push(MenuItem::Separator);
            rows.push(leave.into());
        }
        rows
    }
}

impl RenderOnce for AccountMenu {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let rows = self.rows(t.phone, cx);
        let place = match self.room {
            RailFoot::Strip { .. } => Place::new(Side::Right, Align::End).gap(px(8.0)),
            _ => Place::new(Side::Top, Align::Start).gap(px(4.0)).shift(px(4.0)),
        };
        let (who, room) = (self.who, self.room);
        let menu = Menu::new("menu", rows)
            .place(place)
            .min_width(px(256.0))
            .max_width(px(256.0))
            .default_open(self.default_open)
            .trigger(move |menu, _, cx| Face {
                who,
                room,
                open: menu.is_open(cx),
                press: Rc::new(menu.toggles()),
            });
        div()
            .id(self.id)
            .min_w_0()
            .when(!matches!(room, RailFoot::Strip { .. }), |cell| cell.flex_1())
            .child(menu)
    }
}

#[derive(IntoElement)]
struct Face {
    who: Who,
    room: RailFoot,
    open: bool,
    press: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
}

impl RenderOnce for Face {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let Self { who, room, open, press } = self;
        let (face, focus) = pressable("account", word(cx, "accountMenu.account"), window, cx);
        let radius = t.length("radius-md");
        let hover = t.color("hover");
        let face = face
            .flex()
            .items_center()
            .rounded(radius)
            .text_role(&t, TextRole::Body)
            .aria_expanded(open)
            .when(open, |face| face.bg(hover))
            .hover(|face| face.bg(hover))
            .on_click(move |event, window, cx| press(event, window, cx))
            .when(focus.visible, |face| {
                face.child(ring(focus_outline(&t), radius, px(0.0)))
            });
        if let RailFoot::Strip { labels } = room {
            let (tile, side) = if labels {
                ("control-lg", 32.0)
            } else {
                ("control", 24.0)
            };
            let face = face
                .justify_center()
                .square(t.target(t.density(tile)))
                .child(who.avatar(side, &t));
            return Tooltip::new(who.name)
                .beside()
                .on("account", focus.visible && !open, face, window, cx)
                .into_any_element();
        }
        let (width, ruler) = own_width("account", window, cx);
        let detailed = width.is_none_or(|width| width >= px(DETAIL));
        face.mx(px(6.0))
            .my(px(4.0))
            .h(t.length("spacing-shell-foot") - px(9.0))
            .gap(px(10.0))
            .pl(px(10.0))
            .pr(px(6.0))
            .child(ruler)
            .child(who.avatar(24.0, &t))
            .when(room == RailFoot::Full, |face| {
                face.child(who.words(detailed, &t).flex_1())
                    .child(icons::CHEVRONS_UP_DOWN.size(px(16.0)).ink(t.color("muted-foreground")))
            })
            .into_any_element()
    }
}
