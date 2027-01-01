//! Shell (sokkel-design `patterns/shell` and `parts/shell-panel`): the frame of every app. It has the rail, the top bar
//! above the page, the panel beside the page, and the foot. On a phone, the rail is a drawer and the panel is a sheet.
//!
//! The page gets its layout before the frame around it. A page can thus set parts of the frame while it is built: its
//! trail, its own panel and its head. The shell shows them in the same frame.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, FocusHandle, Global, GlobalElementId, Hsla, InspectorElementId,
    KeyDownEvent, LayoutId, Pixels, Role, SharedString, Size, Subscription, Window, div, prelude::*, px,
};
use gpui_base::FocusTrapElement as _;

use super::{
    Breakpoint, CommandPalette, Crumb, PaletteGroup, PanelHandle, Rail, Shortcut, ShortcutGroup, ShortcutsDialog,
    SidePanel, Toaster, TopBar, TrailEnds, listen, own_width, place_tabs, pressable, side_panel::Stands, tab_reached,
};
use crate::{
    ChannelList, Layer, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, col, eased, focus_outline, icons,
    over_window, ring, scroll_area, tokens,
    widgets::{
        dialog::{Act, DialogState, first_stop},
        values::Change,
    },
    word,
};

/// How the shell shows its rail, for any state in the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RailMode {
    /// As the rail itself is set.
    #[default]
    App,
    /// Only the icons, until the user makes the rail wide.
    Collapsed,
    /// Hidden behind the menu button of the top bar, at every width.
    Hidden,
    /// No rail, no drawer and no menu button.
    None,
}

/// What a page says of the frame around it while it is laid out.
#[derive(Default)]
struct Stated {
    trail: Option<Vec<Crumb>>,
    top: Option<TopBar>,
    head: Option<(AnyElement, bool)>,
    foot: Option<AnyElement>,
    panel: Option<ShellPanel>,
    mode: Option<RailMode>,
    heading: Option<FocusHandle>,
    commands: Vec<PaletteGroup>,
}

/// The shells whose pages are being laid out, innermost last.
#[derive(Default)]
struct Stage(RefCell<Vec<Stated>>);

impl Global for Stage {}

fn state<R>(cx: &App, say: impl FnOnce(&mut Stated) -> R) -> Option<R> {
    cx.try_global::<Stage>()?.0.borrow_mut().last_mut().map(say)
}

/// A page header's trail goes to the shell's top bar; false where there is none.
pub(super) fn state_trail(trail: &[Crumb], cx: &App) -> bool {
    state(cx, |stated| {
        if !trail.is_empty() {
            stated.trail = Some(trail.to_vec());
        }
    })
    .is_some()
}

/// The page's heading, which takes the focus when the route changes.
pub(super) fn state_heading(heading: &FocusHandle, cx: &App) {
    state(cx, |stated| stated.heading = Some(heading.clone()));
}

/// Takes the bar a page has at its foot, to stand under what scrolls; leaves it where there is no
/// shell.
pub(super) fn state_foot(bar: &mut Option<AnyElement>, cx: &App) {
    state(cx, |stated| stated.foot = bar.take());
}

/// Asks the shell to make its rail narrow or to hide it, while the caller is drawn. An example is a page that has lists
/// and panes of its own. Call it from the render of a page.
pub fn ask_rail_mode(mode: RailMode, cx: &App) {
    state(cx, |stated| stated.mode = Some(mode));
}

/// Adds `groups` to the palette of the shell while the caller is drawn. They come before the app's own groups of the
/// same rank. Call it from the render of an element on the page.
pub fn page_commands(groups: impl IntoIterator<Item = PaletteGroup>, cx: &App) {
    state(cx, |stated| stated.commands.extend(groups));
}

/// A page's own commands, as an element among its children. Use it for a page that is built before the shell is drawn,
/// because [`page_commands`] finds no shell then.
#[derive(IntoElement)]
pub struct ShellCommands(pub Vec<PaletteGroup>);

impl RenderOnce for ShellCommands {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        page_commands(self.0, cx);
        div().absolute()
    }
}

/// A page's own top bar, in place of the shell's while the page shows.
#[derive(IntoElement)]
pub struct ShellTop(pub TopBar);

impl RenderOnce for ShellTop {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        state(cx, |stated| stated.top = Some(self.0));
        div().absolute()
    }
}

/// Keeps the header of a page and its tabs above the content that scrolls. Outside a shell, it draws them in its own
/// place.
#[derive(IntoElement, Default)]
pub struct ShellHead {
    bare: bool,
    children: Vec<AnyElement>,
}

impl ShellHead {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes the head fill the width, without a line below it, for a head that draws its own edges.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
}

impl ParentElement for ShellHead {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for ShellHead {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let head = if self.bare {
            col().children(self.children)
        } else {
            let (inset, ruler) = page_inset("shell-head", &t, window, cx);
            let gap = t.density("page-gap");
            col()
                .relative()
                .gap(gap)
                .px(inset)
                .pt(t.density("page-top"))
                .pb(gap)
                .child(ruler)
                .children(self.children)
        };
        let mut head = Some(head.into_any_element());
        let ruled = !self.bare;
        state(cx, |stated| stated.head = head.take().map(|head| (head, ruled)));
        match head {
            Some(head) => div()
                .flex_none()
                .when(ruled, |h| h.border_b_1().border_color(t.color("border")))
                .child(head),
            None => div().absolute(),
        }
    }
}

/// The page's own inset, wide from 640 of its own box.
fn page_inset(id: &'static str, t: &Tokens, window: &mut Window, cx: &mut App) -> (Pixels, impl IntoElement + use<>) {
    let (width, ruler) = own_width(id, window, cx);
    let wide = width.unwrap_or(window.viewport_size().width) >= Breakpoint::Sm.width(t);
    let inset = t.density(if wide { "page-inset-wide" } else { "page-inset-narrow" });
    (inset, ruler)
}

/// The content of a page inside the padding of the page, with the page gap between its sections.
#[derive(IntoElement, Default)]
pub struct ShellPage {
    fill: bool,
    stretch: bool,
    children: Vec<AnyElement>,
}

impl ShellPage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Gives the page exactly the available height, for a page whose table scrolls by itself.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Gives the page the available height or more, for a page whose last child fills the rest.
    pub(crate) fn stretch(mut self) -> Self {
        self.stretch = true;
        self
    }
}

impl ParentElement for ShellPage {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for ShellPage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (inset, ruler) = page_inset("page", &t, window, cx);
        col()
            .relative()
            .flex_none()
            .w_full()
            .when(self.fill, |page| page.h_full())
            .when(self.stretch, |page| page.min_h_full())
            .min_w_0()
            .gap(t.density("page-gap"))
            .px(inset)
            .pt(t.density("page-top"))
            .pb(px(40.0))
            .child(ruler)
            .children(self.children)
    }
}

/// A page's own side panel. The page gives it to the shell, which shows it in place of the app's panel while the page
/// shows. If the id of the panel changes, the new panel starts again with its first state, open or closed. Outside a
/// shell, it shows nothing.
#[derive(IntoElement)]
pub struct ShellPanel {
    panel: SidePanel,
    open: Option<bool>,
    default_open: Option<bool>,
    opens: Option<Change<bool>>,
    show: Option<SharedString>,
    hide: Option<SharedString>,
}

impl ShellPanel {
    pub fn new(panel: SidePanel) -> Self {
        Self {
            panel,
            open: None,
            default_open: None,
            opens: None,
            show: None,
            hide: None,
        }
    }

    /// Whether the panel shows, when the page controls it.
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    /// Whether the panel is open at the start. The default is open on a wide window and closed on a narrow one.
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = Some(open);
        self
    }

    pub fn on_open_change(mut self, opens: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.opens = Some(Rc::new(opens));
        self
    }

    /// The names of the toggle while the panel is closed and while it is open. They must tell what the panel contains.
    pub fn words(mut self, show: impl Into<SharedString>, hide: impl Into<SharedString>) -> Self {
        self.show = Some(show.into());
        self.hide = Some(hide.into());
        self
    }
}

impl RenderOnce for ShellPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        state(cx, |stated| stated.panel = Some(self));
        div().absolute()
    }
}

#[derive(IntoElement)]
pub struct Shell {
    id: ElementId,
    rail: Option<Rail>,
    channels: Option<ChannelList>,
    mode: RailMode,
    top: Option<TopBar>,
    banner: Option<AnyElement>,
    panel: Option<SidePanel>,
    panel_open: Option<bool>,
    panel_held: Option<PanelHandle>,
    opens_panel: Option<Change<bool>>,
    panel_strip: bool,
    phone_tabs: usize,
    bottom: Option<AnyElement>,
    foot: Option<AnyElement>,
    drawer: Option<bool>,
    opens_drawer: Option<Change<bool>>,
    route: Option<SharedString>,
    lights: bool,
    commands: Vec<PaletteGroup>,
    palette: Option<Dress>,
    keys: Vec<ShortcutGroup>,
    shortcuts: bool,
    shortcuts_open: Option<bool>,
    opens_shortcuts: Option<Change<bool>>,
    toaster: Toaster,
    children: Vec<AnyElement>,
}

/// How an app's palette differs from the shell's own.
type Dress = Box<dyn FnOnce(CommandPalette) -> CommandPalette>;

impl Shell {
    /// The children are the page.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            rail: None,
            channels: None,
            mode: RailMode::App,
            top: None,
            banner: None,
            panel: None,
            panel_open: None,
            panel_held: None,
            opens_panel: None,
            panel_strip: false,
            phone_tabs: 0,
            bottom: None,
            foot: None,
            drawer: None,
            opens_drawer: None,
            route: None,
            lights: false,
            commands: Vec::new(),
            palette: None,
            keys: Vec::new(),
            shortcuts: true,
            shortcuts_open: None,
            opens_shortcuts: None,
            toaster: Toaster::new(),
            children: Vec::new(),
        }
    }

    pub fn rail(mut self, rail: Rail) -> Self {
        self.rail = Some(rail);
        self
    }

    /// The channels and conversations of a team chat, in a column beside the rail. They are with the rail in the
    /// drawer.
    pub fn channels(mut self, channels: ChannelList) -> Self {
        self.channels = Some(channels);
        self
    }

    pub fn rail_mode(mut self, mode: RailMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn top(mut self, top: TopBar) -> Self {
        self.top = Some(top);
        self
    }

    /// A state that continues, between the top bar and the page, such as a `Banner`.
    pub fn banner(mut self, banner: impl IntoElement) -> Self {
        self.banner = Some(banner.into_any_element());
        self
    }

    pub fn panel(mut self, panel: SidePanel) -> Self {
        self.panel = Some(panel);
        self
    }

    /// Whether the panel shows, when the app controls it. Without it, the shell controls this itself.
    pub fn panel_open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.panel_open = open.into();
        self
    }

    /// Lets `handle` control the panel, in place of `panel_open`. The column stays as the user left it while the sheet
    /// opens and closes. The app's own command then opens or closes the one that shows. The handle does not control a
    /// page's own panel ([`ShellPanel`]).
    pub fn panel_held_by(mut self, handle: &PanelHandle) -> Self {
        self.panel_held = Some(handle.clone());
        self
    }

    pub fn on_panel_open_change(mut self, opens: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.opens_panel = Some(Rc::new(opens));
        self
    }

    /// On a phone, shows the tabs of the panel in a strip at the bottom. Each tab opens the panel as a sheet.
    pub fn panel_strip(mut self) -> Self {
        self.panel_strip = true;
        self
    }

    /// On a phone, also shows the first `count` places of the rail as a tab bar at the bottom.
    pub fn phone_tabs(mut self, count: usize) -> Self {
        self.phone_tabs = count;
        self
    }

    /// A strip across the full window above the foot, such as a player.
    pub fn bottom(mut self, bottom: impl IntoElement) -> Self {
        self.bottom = Some(bottom.into_any_element());
        self
    }

    /// The status line. Do not set it if the app has no live state to report.
    pub fn foot(mut self, foot: impl IntoElement) -> Self {
        self.foot = Some(foot.into_any_element());
        self
    }

    /// Whether the drawer of the rail is open, when the app controls it. Without it, the shell controls this itself.
    pub fn drawer_open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.drawer = open.into();
        self
    }

    pub fn on_drawer_open_change(mut self, opens: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.opens_drawer = Some(Rc::new(opens));
        self
    }

    /// The current place in the app. When it changes, the shell closes the drawer, starts the page at its top, and
    /// moves the focus to its heading.
    pub fn route(mut self, route: impl Into<SharedString>) -> Self {
        self.route = Some(route.into());
        self
    }

    /// The commands in the palette, in addition to those of the page. Mod+K and the top bar open the palette. Add the
    /// places of the rail with `place_commands`. Without any commands, there is no palette.
    pub fn commands(mut self, groups: impl IntoIterator<Item = PaletteGroup>) -> Self {
        self.commands = groups.into_iter().collect();
        self
    }

    /// Changes the width, foot or filter of the palette.
    pub fn palette(mut self, dress: impl FnOnce(CommandPalette) -> CommandPalette + 'static) -> Self {
        self.palette = Some(Box::new(dress));
        self
    }

    /// Whether `?` opens the shortcuts dialog. Use false if the app shows its keys itself, or has none.
    pub fn shortcuts(mut self, shortcuts: bool) -> Self {
        self.shortcuts = shortcuts;
        self
    }

    /// Whether the shortcuts dialog is open, when the app controls it because a menu also opens it. Without it, the
    /// shell controls this itself.
    pub fn shortcuts_open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.shortcuts_open = open.into();
        self
    }

    pub fn on_shortcuts_open_change(mut self, opens: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.opens_shortcuts = Some(Rc::new(opens));
        self
    }

    /// Keys that another part handles, such as those of a canvas, for the list in the shortcuts dialog.
    pub fn shortcut_groups(mut self, groups: impl IntoIterator<Item = ShortcutGroup>) -> Self {
        self.keys = groups.into_iter().collect();
        self
    }

    /// The toasts of the window, with the app's own limit. Without it, the shell draws them with the default limit.
    pub fn toaster(mut self, toaster: Toaster) -> Self {
        self.toaster = toaster;
        self
    }
}

impl ParentElement for Shell {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

/// What the shell keeps itself.
#[derive(Default)]
struct ShellState {
    drawer: bool,
    /// The panel as the reader left it, forgotten as the window crosses the column's width.
    open: Option<bool>,
    wide: bool,
    panel: Option<ElementId>,
    route: Option<SharedString>,
    over: Over,
    /// Draws it again as the app's handle turns the panel.
    held: Option<(gpui::EntityId, Subscription)>,
}

/// Where the focus goes when what held it is drawn no more and nothing nearer takes it: the page's
/// start, so that the shell's keys are heard and Tab goes on from there.
pub(super) struct Home {
    pub(super) at: FocusHandle,
    _lost: Subscription,
}

impl Home {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let lost = cx.on_focus_lost(window, |_, window, cx| {
            // first of those that take it, so that a nearer one has its way
            cx.defer_in(window, |home, window, cx| {
                if !window.focused(cx).is_some_and(|now| now.is_rendered(window)) {
                    window.focus(&home.at, cx);
                }
            });
        });
        Self {
            at: cx.focus_handle(),
            _lost: lost,
        }
    }
}

/// The dialog the shell's own keys open.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Over {
    #[default]
    None,
    Palette,
    Keys,
}

impl RenderOnce for Shell {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        self.lights = crate::desktop::buttons_over(window, cx);
        let kept = window.use_keyed_state((self.id.clone(), "shell"), cx, |_, _| ShellState::default());
        let moved = kept.update(cx, |kept, _| {
            let moved = kept.route.is_some() && kept.route != self.route;
            kept.route.clone_from(&self.route);
            if moved {
                kept.drawer = false;
            }
            moved
        });
        if let Some(handle) = &self.panel_held {
            let state = handle.state().clone();
            kept.update(cx, |kept, cx| {
                if kept.held.as_ref().is_none_or(|(id, _)| *id != state.entity_id()) {
                    kept.held = Some((state.entity_id(), cx.observe(&state, |_, _, cx| cx.notify())));
                }
            });
            if moved {
                state.update(cx, |state, _| state.drop_sheet());
            }
        }
        let paint = t.paint("shell.base.rest.page");
        let page = std::mem::take(&mut self.children);
        let area = ElementId::from((self.id.clone(), self.route.clone().unwrap_or_default()));
        let page = scroll_area(area, window, cx, |area| area.role(Role::Main).children(page))
            .flex_1()
            .w_full()
            .paint(paint)
            .text_role(&t, TextRole::Body);
        Framed {
            // the window's buttons stand over the shell's head, never over its page
            page: Some(crate::desktop::buttons(false, page).into_any_element()),
            build: Some(Box::new(move |stated, page, (head, bar), window, cx| {
                if let Some(heading) = stated.heading.clone().filter(|_| moved) {
                    window.defer(cx, move |window, cx| window.focus(&heading, cx));
                }
                self.frame(stated, page, (head, bar), kept, &t, window, cx)
            })),
            frame: None,
        }
    }
}

impl Shell {
    #[allow(clippy::too_many_arguments)]
    fn frame(
        mut self,
        mut stated: Stated,
        page: Laid,
        (head, bar): Beside,
        kept: gpui::Entity<ShellState>,
        t: &Rc<Tokens>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let width = window.viewport_size().width;
        let (wide, roomy) = (width >= Breakpoint::Lg.width(t), width >= Breakpoint::Xl.width(t));
        let mode = stated.mode.unwrap_or(self.mode);

        if let Some(handle) = &self.panel_held {
            handle.state().update(cx, |state, _| state.stand(!wide));
        }
        // the page's panel stands in place of the app's
        let own = stated.panel.as_ref().map(|own| own.panel.id.clone());
        let holder = self.panel_held.take().filter(|_| own.is_none());
        let (panel, held, start, opens, show, hide) = match stated.panel.take() {
            Some(own) => (
                Some(own.panel),
                own.open,
                own.default_open,
                own.opens,
                own.show.unwrap_or_else(|| word(cx, "shellPanel.show")),
                own.hide.unwrap_or_else(|| word(cx, "shellPanel.hide")),
            ),
            None => (
                self.panel.take(),
                holder.as_ref().map(|handle| handle.is_open(cx)).or(self.panel_open),
                None,
                self.opens_panel.take(),
                word(cx, "shell.showPanel"),
                word(cx, "shell.hidePanel"),
            ),
        };
        let panel = panel.map(|mut panel| {
            panel.hold(window, cx);
            panel
        });
        kept.update(cx, |kept, _| {
            if kept.wide != wide || kept.panel != own {
                (kept.wide, kept.panel, kept.open) = (wide, own, None);
            }
        });
        let open = panel.is_some() && held.or(kept.read(cx).open).or(start).unwrap_or(wide);
        let turn: Change<bool> = {
            let (kept, held) = (kept.clone(), held.is_some());
            Rc::new(move |to, window, cx| {
                if !held {
                    kept.update(cx, |kept, cx| {
                        kept.open = Some(*to);
                        cx.notify();
                    });
                }
                if let Some(handle) = &holder {
                    handle.set(*to, cx);
                }
                if let Some(opens) = &opens {
                    opens(to, window, cx);
                }
            })
        };
        let shut: Act = {
            let turn = turn.clone();
            Rc::new(move |window, cx| turn(&false, window, cx))
        };

        let mut rail = self.rail.take().filter(|_| mode != RailMode::None);
        if let Some(rail) = &mut rail {
            rail.windowed = crate::desktop::has_buttons(window, cx);
        }
        let mut channels = self.channels.take().filter(|_| rail.is_some());
        let across = channels.as_mut().map_or(px(0.0), |list| list.hold(window, cx));
        let hidden = mode == RailMode::Hidden || t.phone;
        let drawer = rail.is_some() && hidden && self.drawer.unwrap_or(kept.read(cx).drawer);
        let turn_drawer: Change<bool> = {
            let (kept, held, opens) = (kept.clone(), self.drawer.is_some(), self.opens_drawer.take());
            Rc::new(move |to, window, cx| {
                if !held {
                    kept.update(cx, |kept, cx| {
                        kept.drawer = *to;
                        cx.notify();
                    });
                }
                if let Some(opens) = &opens {
                    opens(to, window, cx);
                }
            })
        };
        let place_tabs = rail
            .as_ref()
            .filter(|_| t.phone && self.phone_tabs > 0)
            .and_then(|rail| place_tabs(rail, self.phone_tabs, window, cx));

        let stripping = self.panel_strip && t.phone && panel.is_some();
        let strip = panel
            .as_ref()
            .filter(|_| stripping)
            .map(|panel| panel_strip(panel, open, turn.clone(), t, window, cx));
        let toggled = panel.is_some() && !stripping;
        let toggle = |window: &mut Window, cx: &mut App| {
            let turn = turn.clone();
            let name = if open { hide.clone() } else { show.clone() };
            let side = t.density("control");
            let radius = t.length("radius-md");
            let paint = |state: &str| t.paint(&format!("shell.base.{state}.panelToggle"));
            let (face, focus) = pressable("panel-toggle", name.clone(), window, cx);
            let face = face
                .aria_toggled(open.into())
                .flex()
                .items_center()
                .justify_center()
                .size(side)
                .rounded(radius)
                .paint(paint(if open { "panelOpen" } else { "rest" }))
                .hover(|b| b.paint(paint("hover")))
                .child(icons::PANEL_RIGHT.size(px(16.0)))
                .when(focus.visible, |b| b.child(ring(focus_outline(t), radius, px(0.0))))
                .on_click(move |_, window, cx| turn(&!open, window, cx));
            div()
                .absolute()
                .top((t.length("spacing-shell-top") - side) / 2.0)
                .right(px(8.0))
                .child(
                    Tooltip::new(name)
                        .side(crate::Side::Bottom)
                        .on("panel-toggle", focus.visible, face, window, cx),
                )
        };

        // the rail narrows while the panel leaves the page little room
        let crowded = open && wide && !roomy;
        let mut foot_cell = None;
        // the room the window's buttons take past a rail narrower than they are
        let mut beside = t.length("spacing-traffic-lights");
        // how much of the bar beside the rail is under the sidebar button
        let mut reach = px(0.0);
        let topped = stated.top.is_some() || self.top.is_some();
        let mut list_cell = None;
        let rail_cell = if hidden {
            // what it keeps is there when it stands again
            if let Some(rail) = &rail {
                rail.keep(window, cx);
            }
            None
        } else {
            rail.take().map(|mut rail| {
                rail.narrowed = mode == RailMode::Collapsed || crowded;
                rail.docked = self.foot.is_some();
                rail.lights = self.lights;
                let width = rail.width(window, cx);
                let bar = t.paint("top-bar.base.rest.bar");
                rail.beside = match &channels {
                    Some(list) => list.has_head().then(|| (t.color("sidebar"), t.color("border-strong"))),
                    None => topped.then(|| (bar.ground.unwrap_or_default(), bar.rule.unwrap_or_default())),
                };
                reach = rail.reach(width, t);
                beside = beside.max(width + reach) - width;
                list_cell = channels.take().map(|mut list| {
                    list.lights = self.lights.then_some(beside);
                    list.reach = std::mem::take(&mut reach);
                    beside -= across;
                    list
                });
                if self.foot.is_some() {
                    foot_cell = rail.take_foot(width, window, cx);
                }
                rail.standing(width, window, cx)
            })
        };

        let mut commands = std::mem::take(&mut stated.commands);
        commands.append(&mut self.commands);
        let show = |over: Over| -> Act {
            let kept = kept.clone();
            Rc::new(move |_, cx| {
                kept.update(cx, |kept, cx| {
                    kept.over = over;
                    cx.notify();
                })
            })
        };
        let mut heard = Vec::new();
        let has_palette = !commands.is_empty();
        if has_palette {
            let open = show(Over::Palette);
            let keys = Shortcut::new("mod-k", move |window, cx| open(window, cx));
            heard.push(keys.label(word(cx, "shell.openPalette")).in_fields().also_control());
        }
        let turn_keys: Change<bool> = {
            let (own, held, opens) = (kept.clone(), self.shortcuts_open.is_some(), self.opens_shortcuts.take());
            Rc::new(move |to, window, cx| {
                if !held {
                    own.update(cx, |kept, cx| {
                        kept.over = if *to { Over::Keys } else { Over::None };
                        cx.notify();
                    });
                }
                if let Some(opens) = &opens {
                    opens(to, window, cx);
                }
            })
        };
        if self.shortcuts {
            let open = turn_keys.clone();
            let keys = Shortcut::new("?", move |window, cx| open(&true, window, cx));
            heard.push(keys.label(word(cx, "shell.openShortcuts")));
        }
        listen((self.id.clone(), "keys"), heard, window, cx);
        let over_page = match (self.shortcuts_open, kept.read(cx).over) {
            (Some(true), _) => Over::Keys,
            (Some(false), Over::Keys) => Over::None,
            (_, own) => own,
        };
        let dialog = match over_page {
            Over::Palette if has_palette => {
                let close = show(Over::None);
                let id = (self.id.clone(), "palette");
                let palette = CommandPalette::new(id, commands).on_close(move |_, window, cx| close(window, cx));
                let dress = self.palette.take().unwrap_or_else(|| Box::new(|palette| palette));
                Some(dress(palette).into_any_element())
            }
            Over::Keys => {
                let id = (self.id.clone(), "shortcuts");
                let dialog = ShortcutsDialog::new(id).on_close(move |_, window, cx| turn_keys(&false, window, cx));
                Some(dialog.groups(self.keys).into_any_element())
            }
            _ => None,
        };
        let top = stated.top.take().or(self.top.take()).map(|mut top| {
            if let Some(trail) = stated.trail.take() {
                top.trail = trail;
                top.ends = TrailEnds::Current;
            }
            if rail.is_some() {
                let turn = turn_drawer.clone();
                top.menu = Some(Rc::new(move |_, window, cx| turn(&true, window, cx)));
            }
            if has_palette {
                let open = show(Over::Palette);
                top.shell_palette = Some(Rc::new(move |_, window, cx| open(window, cx)));
            }
            top.toggled = toggled && !(open && wide);
            top.drags = self.lights;
            if self.lights {
                top.start = top.start.max(beside) - reach;
            }
            // the rail draws the part of the bar below its button
            div()
                .flex()
                .flex_none()
                .w_full()
                .pl(reach)
                .child(div().flex_1().min_w_0().child(top))
        });

        let drawer = rail.filter(|_| drawer).map(|mut rail| {
            let close: Act = Rc::new(move |window, cx| turn_drawer(&false, window, cx));
            rail.drawer = Some(close.clone());
            let chosen = close.clone();
            rail.lights = self.lights;
            over(
                (self.id.clone(), "drawer").into(),
                Edge::Left,
                t.color("scrim"),
                None,
                close,
                window,
                cx,
                move |_, window, cx| {
                    let width = rail.width(window, cx);
                    let rail = rail.standing(width, window, cx);
                    match channels {
                        Some(mut list) => {
                            list.drawer = Some(chosen);
                            let both = div().flex().h_full().items_stretch().child(rail).child(list);
                            (both.into_any_element(), width + across)
                        }
                        None => (rail, width),
                    }
                },
            )
            .into_any_element()
        });

        let (column, sheet) = match panel {
            Some(mut panel) if wide => {
                panel.stands = Stands::Column;
                let (full, _) = panel.width(window, cx);
                let share = eased(
                    ElementId::from((self.id.clone(), "panel")),
                    if open { 1.0 } else { 0.0 },
                    window,
                    cx,
                );
                let inside = crate::focus((self.id.clone(), "panel"), window, cx).handle;
                if !open && inside.contains_focused(window, cx) {
                    let toggle = crate::focus("panel-toggle", window, cx).handle;
                    window.focus(&toggle, cx);
                }
                // shut it is laid out unseen, so its content is found as it was left
                let column = div()
                    .track_focus(&inside)
                    .flex()
                    .flex_none()
                    .h_full()
                    .w(full * share)
                    .when(share < 1.0, |c| c.overflow_hidden())
                    .when(share == 0.0, |c| c.invisible())
                    .child(panel);
                (Some(column), None)
            }
            Some(mut panel) => {
                let sheet = open.then(|| {
                    panel.stands = if stripping { Stands::Strip } else { Stands::Sheet };
                    // the strip stays in reach under what it raises
                    let below = stripping.then(|| {
                        let tabs = t.length("spacing-shell-tabs");
                        tabs + place_tabs.as_ref().map_or(px(0.0), |_| tabs + px(1.0))
                    });
                    let toggle = toggled.then(|| toggle(window, cx).into_any_element());
                    let top = t.length("spacing-shell-top");
                    over(
                        (self.id.clone(), "sheet").into(),
                        if stripping { Edge::Bottom } else { Edge::Right },
                        t.color("scrim"),
                        below,
                        shut,
                        window,
                        cx,
                        move |room, window, cx| {
                            if let Some(below) = below {
                                return (panel.into_any_element(), room.height - below - top);
                            }
                            let width = panel.width(window, cx).0.min(room.width - px(48.0));
                            let sheet = div()
                                .relative()
                                .size_full()
                                .child(panel)
                                .children(toggle)
                                .into_any_element();
                            (sheet, width)
                        },
                    )
                    .into_any_element()
                });
                (None, sheet)
            }
            None => (None, None),
        };
        let corner = (toggled && sheet.is_none()).then(|| toggle(window, cx));

        let home = window.use_keyed_state((self.id.clone(), "home"), cx, Home::new);
        let content = col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .children(top)
            .children(self.banner.map(|banner| div().flex_none().child(banner)))
            .children(head.map(|(head, ruled)| {
                div()
                    .flex_none()
                    .when(ruled, |h| h.border_b_1().border_color(t.color("border")))
                    .child(head)
            }))
            .child(div().absolute().size_0().track_focus(&home.read(cx).at))
            .child(page)
            .children(bar);
        let foot = self.foot.map(|foot| {
            div()
                .flex()
                .flex_none()
                .items_stretch()
                .w_full()
                .children(foot_cell)
                .child(foot)
        });
        col()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(t.color("background"))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .children(rail_cell)
                    .children(list_cell)
                    .child(content)
                    .children(column),
            )
            .children(self.bottom.map(|bottom| div().flex_none().w_full().child(bottom)))
            .children(foot)
            .children(strip)
            .children(place_tabs)
            .children(corner)
            .children(drawer)
            .children(sheet)
            .children(dialog)
            .child(self.toaster)
            .into_any_element()
    }
}

fn strip_id(tab: &SharedString) -> ElementId {
    ElementId::from((ElementId::from("strip"), tab.clone()))
}

/// The panel's tabs at a phone's foot: one raises the panel on it, the one shown lowers it.
fn panel_strip(
    panel: &SidePanel,
    open: bool,
    turn: Change<bool>,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let (shown, choose) = panel.shown(window, cx);
    let paint = |state: &str, piece: &str| t.paint(&format!("side-panel.base.{state}.{piece}"));
    let radius = t.length("radius-md");
    let count = panel.tabs.len();
    let handles: Rc<[FocusHandle]> = panel
        .tabs
        .iter()
        .map(|tab| crate::focus(strip_id(&tab.id), window, cx).handle)
        .collect();
    let tabs: Vec<AnyElement> = panel
        .tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let on = open && i == shown;
            let (face, focus) = pressable(strip_id(&tab.id), tab.label.clone(), window, cx);
            let (choose, turn, id) = (choose.clone(), turn.clone(), tab.id.clone());
            let handles = handles.clone();
            face.role(Role::Tab)
                .aria_selected(on)
                .aria_expanded(on)
                .track_focus(&focus.handle.clone().tab_stop(i == shown))
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(2.0))
                .px(px(4.0))
                .min_h(t.length("spacing-finger"))
                .rounded(radius)
                .text_role(t, if tab.icon.is_some() { TextRole::Xs } else { TextRole::Sm })
                .paint(paint(if on { "selected" } else { "rest" }, "tab"))
                .when(on, |f| f.weight(t, Weight::Medium).bg(t.color("secondary")))
                .when(!on, |f| f.hover(|f| f.paint(paint("hover", "tab"))))
                .children(tab.icon.map(|icon| icon.size(px(20.0))))
                .child(div().max_w_full().truncate().child(tab.label.clone()))
                .when(focus.visible, |f| f.child(ring(focus_outline(t), radius, px(0.0))))
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if let Some(to) = tab_reached(&event.keystroke.key, i, count) {
                        cx.stop_propagation();
                        window.focus(&handles[to], cx);
                    }
                })
                .on_click(move |_, window, cx| {
                    if on {
                        return turn(&false, window, cx);
                    }
                    if i != shown {
                        choose(&id, window, cx);
                    }
                    if !open {
                        turn(&true, window, cx);
                    }
                })
                .into_any_element()
        })
        .collect();
    let frame = paint("rest", "panel");
    div()
        .id("panel-strip")
        .role(Role::TabList)
        .aria_label(word(cx, "shell.panelTabs"))
        .flex()
        .flex_none()
        .items_stretch()
        .h(t.length("spacing-shell-tabs"))
        .gap(px(4.0))
        .px(px(8.0))
        .py(px(6.0))
        .border_t_1()
        .paint(frame)
        .children(tabs)
}

/// The window's edge a drawer or a sheet comes in from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Edge {
    Left,
    Right,
    Bottom,
}

/// A drawer or a sheet over `shade`, which a press beside it and Escape close. `build` gives it
/// and how far it reaches in from its edge; `below` is what it leaves uncovered at the foot.
pub(super) fn over(
    id: ElementId,
    edge: Edge,
    shade: Hsla,
    below: Option<Pixels>,
    close: Act,
    window: &mut Window,
    cx: &mut App,
    build: impl FnOnce(Size<Pixels>, &mut Window, &mut App) -> (AnyElement, Pixels) + 'static,
) -> impl IntoElement {
    let held = window.use_keyed_state((id.clone(), "over"), cx, DialogState::new);
    over_window(Layer::Drawer, move |room, window, cx| {
        let t = tokens(window, cx);
        let (focus, settled) = {
            let held = held.read(cx);
            (held.focus.clone(), held.settled)
        };
        if !settled {
            held.update(cx, |held, _| held.settled = true);
            let focus = focus.clone();
            window.defer(cx, move |window, cx| first_stop(&focus, window, cx));
        }
        let (child, reach) = build(room, window, cx);
        let beside = close.clone();
        let sheet = div()
            .id("over")
            .occlude()
            .absolute()
            .bg(t.color("sidebar"))
            .text_color(t.color("sidebar-foreground"))
            .elevation(&t, "pop")
            .on_click(|_, _, cx| cx.stop_propagation())
            .map(|s| match edge {
                Edge::Bottom => s
                    .left_0()
                    .right_0()
                    .h(reach)
                    .rounded_t(t.radius("surface"))
                    .overflow_hidden(),
                _ => s.top_0().bottom_0().w(reach),
            })
            .child(child);
        let slide = gpui::Animation::new(t.duration("motion-base")).with_easing(gpui::ease_out_quint());
        let sheet = gpui::AnimationExt::with_animation(
            sheet,
            ElementId::from((id.clone(), "slide")),
            slide,
            move |sheet, share| {
                let out = -reach * (1.0 - share);
                match edge {
                    Edge::Left => sheet.left(out),
                    Edge::Right => sheet.right(out),
                    Edge::Bottom => sheet.bottom(out),
                }
            },
        );
        div()
            .id("beside")
            .occlude()
            .relative()
            .w(room.width)
            .h(room.height - below.unwrap_or_default())
            .overflow_hidden()
            .bg(shade)
            .on_click(move |_, window, cx| beside(window, cx))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    close(window, cx);
                }
            })
            .child(sheet)
            .focus_trap(ElementId::from((id, "trap")), &focus)
    })
}

/// A page's head, ruled or not, and the bar at its foot.
type Beside = (Option<(Laid, bool)>, Option<Laid>);
type Build = Box<dyn FnOnce(Stated, Laid, Beside, &mut Window, &mut App) -> AnyElement>;

/// Lays its page out first and then the frame around it. No box between the two may have an id:
/// the page is asked for its layout outside them.
struct Framed {
    page: Option<AnyElement>,
    build: Option<Build>,
    frame: Option<AnyElement>,
}

impl Framed {
    /// `child` laid out with what it says of the frame heard.
    fn hear(child: &mut AnyElement, stated: Stated, window: &mut Window, cx: &mut App) -> (LayoutId, Stated) {
        if !cx.has_global::<Stage>() {
            cx.set_global(Stage::default());
        }
        cx.global::<Stage>().0.borrow_mut().push(stated);
        let layout = child.request_layout(window, cx);
        let stated = cx.global::<Stage>().0.borrow_mut().pop().unwrap_or_default();
        (layout, stated)
    }
}

impl Element for Framed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let frame = self.frame.get_or_insert_with(|| {
            let mut page = self.page.take().expect("laid out once a frame");
            let (layout, mut stated) = Self::hear(&mut page, Stated::default(), window, cx);
            let page = Laid { child: page, layout };
            // a page header held above the scroller states its trail as it is laid out itself
            let head = stated.head.take().map(|(mut head, ruled)| {
                let (layout, heard) = Self::hear(&mut head, std::mem::take(&mut stated), window, cx);
                stated = heard;
                (Laid { child: head, layout }, ruled)
            });
            let bar = stated.foot.take().map(|mut child| {
                let (layout, heard) = Self::hear(&mut child, std::mem::take(&mut stated), window, cx);
                stated = heard;
                Laid { child, layout }
            });
            let build = self.build.take().expect("built once a frame");
            build(stated, page, (head, bar), window, cx)
        });
        (frame.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(frame) = &mut self.frame {
            frame.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(frame) = &mut self.frame {
            frame.paint(window, cx);
        }
    }
}

/// An element whose layout has been asked for already.
struct Laid {
    child: AnyElement,
    layout: LayoutId,
}

impl Element for Laid {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        (self.layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
