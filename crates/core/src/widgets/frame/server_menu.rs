//! Server menu (sokkel-design `parts/server-menu`): the server of an app, in the top bar. It has a dot in the color of
//! the state, the name and version, and a menu with the facts about the server.

use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};

use super::pressable;
use crate::{
    Align, ControlSize, Icon, Menu, MenuItem, PaintExt, Side, StatusColor, StatusLook, TextExt, TextRole, Tokens,
    Tooltip, Weight, col, focus_outline, freshness_text, icons, now, phrase, ring, row, status_dot, tokens,
    widgets::{button::Click, dialog::Act, values::Change},
    word,
};

#[derive(Clone, Default)]
pub enum ServerState {
    #[default]
    Up,
    Down,
    /// The app asks the server now.
    Checking,
    /// One of the app's own states, such as degraded.
    Own(StatusLook),
}

impl ServerState {
    pub(super) fn look(&self, cx: &App) -> StatusLook {
        match self {
            Self::Up => StatusLook::new(word(cx, "serverMenu.up"), StatusColor::Succeeded),
            Self::Down => StatusLook::new(word(cx, "serverMenu.down"), StatusColor::Failed),
            Self::Checking => StatusLook::new(word(cx, "serverMenu.checking"), StatusColor::Skipped).live(true),
            Self::Own(look) => look.clone(),
        }
    }

    pub(super) fn well(look: &StatusLook) -> bool {
        matches!(look.color, StatusColor::Good | StatusColor::Succeeded)
    }

    fn icon(&self, look: &StatusLook) -> Icon {
        match self {
            Self::Checking => icons::REFRESH_CW,
            Self::Down => icons::SERVER_CRASH,
            _ if Self::well(look) => icons::PLUG_ZAP,
            _ => icons::CIRCLE_ALERT,
        }
    }
}

/// One check behind the state: the database or the queue.
#[derive(Clone)]
pub struct ServerCheck {
    name: SharedString,
    state: ServerState,
    detail: Option<SharedString>,
}

impl ServerCheck {
    pub fn new(name: impl Into<SharedString>, state: ServerState) -> Self {
        Self {
            name: name.into(),
            state,
            detail: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// What its face, its tooltip and its menu all say.
#[derive(Clone)]
struct Said {
    name: SharedString,
    version: Option<SharedString>,
    environment: Option<SharedString>,
    checks: Vec<ServerCheck>,
    checked: Option<i64>,
    quiet: bool,
}

#[derive(IntoElement)]
pub struct ServerMenu {
    id: ElementId,
    said: Said,
    state: ServerState,
    facts: Vec<SharedString>,
    items: Vec<MenuItem>,
    check: Option<Change<ServerState>>,
    recheck: Option<Change<ServerState>>,
    press: Option<Click>,
    default_open: bool,
    words: Option<(SharedString, SharedString)>,
}

impl ServerMenu {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, state: ServerState) -> Self {
        Self {
            id: id.into(),
            said: Said {
                name: name.into(),
                version: None,
                environment: None,
                checks: Vec::new(),
                checked: None,
                quiet: false,
            },
            state,
            facts: Vec::new(),
            items: Vec::new(),
            check: None,
            recheck: None,
            press: None,
            default_open: false,
            words: None,
        }
    }

    /// The name if it is not a server, such as Runner, and the words for its state: Running, Stopped.
    pub fn words(mut self, label: impl Into<SharedString>, state: impl Into<SharedString>) -> Self {
        self.words = Some((label.into(), state.into()));
        self
    }

    pub fn version(mut self, version: impl Into<SharedString>) -> Self {
        self.said.version = Some(version.into());
        self
    }

    /// The deployment of the server, shown beside the name in the tooltip and the menu.
    pub fn environment(mut self, environment: impl Into<SharedString>) -> Self {
        self.said.environment = Some(environment.into());
        self
    }

    /// Shows only the dot until there is a problem.
    pub fn quiet(mut self) -> Self {
        self.said.quiet = true;
        self
    }

    /// Adds one of the checks behind the state, shown in the tooltip and the menu.
    pub fn check(mut self, check: ServerCheck) -> Self {
        self.said.checks.push(check);
        self
    }

    /// The time of the last check, in milliseconds since the epoch.
    pub fn checked_at(mut self, at: i64) -> Self {
        self.said.checked = Some(at);
        self
    }

    /// Called with the current state when the pointer or the focus comes to the control. The tooltip can then show the
    /// latest state.
    pub fn on_recheck(mut self, recheck: impl Fn(&ServerState, &mut Window, &mut App) + 'static) -> Self {
        self.recheck = Some(Rc::new(recheck));
        self
    }

    /// Adds Check again to the menu. Called with the current state.
    pub fn on_check(mut self, check: impl Fn(&ServerState, &mut Window, &mut App) + 'static) -> Self {
        self.check = Some(Rc::new(check));
        self
    }

    /// A line below the name in the menu: its address, or how it stores data.
    pub fn fact(mut self, fact: impl Into<SharedString>) -> Self {
        self.facts.push(fact.into());
        self
    }

    /// Adds one of the app's own rows after Check again.
    pub fn item(mut self, item: impl Into<MenuItem>) -> Self {
        self.items.push(item.into());
        self
    }

    /// Replaces the menu, for an app that has its own pane for the server.
    pub fn on_press(mut self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }
}

impl RenderOnce for ServerMenu {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut look = self.state.look(cx);
        let mut label = word(cx, "serverMenu.label");
        if let Some((called, state)) = self.words {
            (label, look.label) = (called, state);
        }
        let checking = matches!(self.state, ServerState::Checking);
        let state = self.state.clone();
        let asks = self.recheck.filter(|_| !checking).map(|ask| -> Act {
            let state = state.clone();
            Rc::new(move |window, cx| ask(&state, window, cx))
        });
        let said = self.said;
        let part = div().id(self.id).flex_none().min_w_0();
        if let Some(press) = self.press {
            let open = None;
            return part.child(Face {
                label,
                said,
                look,
                open,
                asks,
                press,
            });
        }
        let icon = self.state.icon(&look);
        let mut items = vec![heading(icon, checking, &look, &said, self.facts)];
        if !said.checks.is_empty() {
            let checks = said.checks.clone();
            items.push(MenuItem::Separator);
            items.push(MenuItem::drawn(move |window, cx| {
                let t = tokens(window, cx);
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_role(&t, TextRole::Help)
                    .child(list(&checks, &t, cx))
            }));
        }
        if self.check.is_some() || !self.items.is_empty() {
            items.push(MenuItem::Separator);
        }
        items.extend(self.check.map(|check| {
            let words = word(
                cx,
                if checking {
                    "serverMenu.checking"
                } else {
                    "serverMenu.check"
                },
            );
            MenuItem::action(words, move |_, window, cx| check(&state, window, cx))
                .icon(icons::REFRESH_CW)
                .turning(checking)
                .disabled(checking)
                .stays_open()
                .into()
        }));
        items.extend(self.items);
        let menu = Menu::new("menu", items)
            .align(Align::End)
            .min_width(px(288.0))
            .default_open(self.default_open)
            .trigger(move |handle, _, cx| Face {
                label,
                said,
                look,
                open: Some(handle.is_open(cx)),
                asks,
                press: Rc::new(handle.toggles()),
            });
        part.child(menu)
    }
}

#[derive(IntoElement)]
struct Face {
    label: SharedString,
    said: Said,
    look: StatusLook,
    /// The menu's; a face with no menu has no chevron.
    open: Option<bool>,
    asks: Option<Act>,
    press: Click,
}

impl RenderOnce for Face {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            label,
            said,
            look,
            open,
            asks,
            press,
        } = self;
        let t = tokens(window, cx);
        let paint = |state: &str| t.paint(&format!("button.ghost.{state}.container"));
        let wrong = !ServerState::well(&look) && !look.live;
        let version = said.version.as_ref().map(|v| format!(" {v}")).unwrap_or_default();
        let name = format!("{label}: {}{version}, {}", said.name, look.label);
        let (face, focus) = pressable("face", name, window, cx);

        let asked = window.use_keyed_state("asked", cx, |_, _| false);
        if *asked.read(cx) != focus.visible {
            asked.update(cx, |asked, _| *asked = focus.visible);
            if let Some(ask) = asks.clone().filter(|_| focus.visible) {
                window.defer(cx, move |window, cx| ask(window, cx));
            }
        }

        let radius = ControlSize::Sm.radius(&t);
        let chip = t.paint("server-menu.base.rest.version");
        let words = !said.quiet;
        let face = face
            .flex()
            .items_center()
            .min_w_0()
            .h(t.target(ControlSize::Sm.height(&t)))
            .gap(px(8.0))
            .px(px(8.0))
            .rounded(radius)
            .text_role(&t, TextRole::Badge)
            .whitespace_nowrap()
            .paint(paint(if open == Some(true) { "open" } else { "rest" }))
            .hover(|f| f.paint(paint("hover")))
            .when_some(open, |f, open| f.aria_expanded(open))
            .when_some(asks, |f, ask| {
                f.on_hover(move |over, window, cx| {
                    if *over {
                        ask(window, cx)
                    }
                })
            })
            .on_click(move |event, window, cx| press(event, window, cx))
            .child(status_dot("dot", &look, px(8.0), &t))
            .when(said.quiet && wrong, |f| f.child(look.label.clone()))
            .when(words && !t.phone, |f| {
                f.child(div().min_w_0().max_w(px(240.0)).truncate().child(said.name.clone()))
            })
            .children(said.version.clone().filter(|_| words).map(|version| {
                row()
                    .flex_none()
                    .h(px(20.0))
                    .px(px(6.0))
                    .rounded(t.radius("chip"))
                    .code_role(&t, TextRole::Badge)
                    .paint(chip)
                    .child(version)
            }))
            .when(words && open.is_some(), |f| {
                let ink = t.paint("server-menu.base.rest.chevron").ink;
                f.child(icons::CHEVRON_DOWN.size(px(16.0)).ink(ink))
            })
            .when(focus.visible, |f| f.child(ring(focus_outline(&t), radius, px(0.0))));

        if open == Some(true) || (said.checks.is_empty() && said.checked.is_none()) {
            return face.into_any_element();
        }
        Tooltip::new(said.name.clone())
            .side(Side::Bottom)
            .align(Align::End)
            .drawn(move |window, cx| tip(&said, window, cx))
            .on("face", focus.visible, face, window, cx)
            .into_any_element()
    }
}

/// The state in words over what is known about the server.
fn heading(icon: Icon, checking: bool, look: &StatusLook, said: &Said, facts: Vec<SharedString>) -> MenuItem {
    let (label, said) = (look.label.clone(), said.clone());
    MenuItem::drawn(move |window, cx| {
        let t = tokens(window, cx);
        let icon = icon.size(px(16.0));
        let icon: AnyElement = match checking {
            true => icon.spin("checking").into_any_element(),
            false => icon.into_any_element(),
        };
        let muted = t.color("muted-foreground");
        col()
            .child(
                row()
                    .gap(px(8.0))
                    .px(px(6.0))
                    .py(px(4.0))
                    .text_role(&t, TextRole::Badge)
                    .paint(t.paint("dropdown-menu.base.rest.label"))
                    .child(icon)
                    .child(label.clone()),
            )
            .child(
                col()
                    .gap(px(4.0))
                    .px(px(8.0))
                    .pb(px(6.0))
                    .text_role(&t, TextRole::Help)
                    .paint(t.paint("server-menu.base.rest.info"))
                    .child(
                        row()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .weight(&t, Weight::Medium)
                                    .text_color(t.color("foreground"))
                                    .child(said.name.clone()),
                            )
                            .children(said.environment.clone())
                            .children(
                                said.version.clone().filter(|_| said.quiet).map(|version| {
                                    div().code_role(&t, TextRole::Help).text_color(muted).child(version)
                                }),
                            ),
                    )
                    .children(facts.iter().map(|fact| div().child(fact.clone()))),
            )
    })
}

fn tip(said: &Said, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let when = said.checked.map(|at| {
        let ago = freshness_text(Some(now(cx) - at), Duration::ZERO, cx);
        phrase(cx, "serverMenu.checkedAt", &[("ago", ago.into())])
    });
    col()
        .gap(px(6.0))
        .child(
            col()
                .child(
                    row()
                        .gap(px(6.0))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .weight(&t, Weight::Medium)
                                .child(said.name.clone()),
                        )
                        .children(
                            said.environment
                                .clone()
                                .map(|e| div().flex_none().opacity(0.8).child(e)),
                        )
                        .children(
                            said.version
                                .clone()
                                .map(|v| div().flex_none().code_role(&t, TextRole::Help).opacity(0.8).child(v)),
                        ),
                )
                .children(when.map(|when| div().opacity(0.8).child(when))),
        )
        .when(!said.checks.is_empty(), |c| c.child(list(&said.checks, &t, cx)))
}

fn list(checks: &[ServerCheck], t: &Tokens, cx: &App) -> impl IntoElement + use<> {
    let rows = checks.iter().enumerate().map(|(i, check)| {
        let look = check.state.look(cx);
        row()
            .min_w_0()
            .gap(px(8.0))
            .child(status_dot(("check", i), &look, px(8.0), t))
            .child(div().flex_none().weight(t, Weight::Medium).child(check.name.clone()))
            .child(div().flex_none().opacity(0.8).child(look.label))
            .children(
                check
                    .detail
                    .clone()
                    .map(|detail| div().min_w_0().truncate().opacity(0.8).child(detail)),
            )
    });
    col().gap(px(4.0)).children(rows.collect::<Vec<_>>())
}
