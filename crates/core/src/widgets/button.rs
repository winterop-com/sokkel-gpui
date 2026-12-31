//! Button and icon button (sokkel-design `parts/button`). This file is the model for every other part. It is a builder
//! that renders once and keeps its state by id. Its colors come from `t.paint`, and its lengths come from the density
//! and the spec.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, Pixels, Role, SharedString, Window, accesskit::AriaCurrent, div,
    prelude::*, px,
};

use crate::within::is_round;
use crate::{
    Focus, Icon, Paint, PaintExt, Side, TextExt, TextRole, Tokens, Tooltip, Weight, dot, focus, focus_outline, icons,
    live, noted, open_link, probe, ring, spinner, tokens,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// The main action. Use only one in a group, in the last place.
    #[default]
    Default,
    Outline,
    Secondary,
    Ghost,
    Destructive,
    Link,
}

impl ButtonVariant {
    fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Outline => "outline",
            Self::Secondary => "secondary",
            Self::Ghost => "ghost",
            Self::Destructive => "destructive",
            Self::Link => "link",
        }
    }
}

/// The one size scale that all the controls use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlSize {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
}

impl ControlSize {
    /// The control's height at this density.
    pub fn height(self, t: &Tokens) -> Pixels {
        t.density(match self {
            Self::Xs => "control-xs",
            Self::Sm => "control-sm",
            Self::Md => "control",
            Self::Lg => "control-lg",
        })
    }

    /// The corner of a control of this size. It is the theme's own corner, with a limit on the small sizes.
    pub fn radius(self, t: &Tokens) -> Pixels {
        let radius = t.radius("control");
        match self {
            Self::Xs => radius.min(px(10.0)),
            Self::Sm => radius.min(px(12.0)),
            Self::Md | Self::Lg => radius,
        }
    }

    pub(crate) fn words(self) -> TextRole {
        match self {
            Self::Xs | Self::Sm => TextRole::Badge,
            Self::Md | Self::Lg => TextRole::Action,
        }
    }

    pub fn icon(self) -> Pixels {
        px(match self {
            Self::Xs => 12.0,
            Self::Sm => 14.0,
            Self::Md | Self::Lg => 16.0,
        })
    }
}

pub(crate) type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    variant: ButtonVariant,
    size: ControlSize,
    icon: Option<Icon>,
    icon_end: Option<Icon>,
    icon_ink: Option<gpui::Hsla>,
    /// Quiet words after the label.
    note: Option<SharedString>,
    chevron: bool,
    waiting: bool,
    square: bool,
    /// An icon button's own paints: `icon-button` at rest, pressed and hovered.
    look: Option<&'static str>,
    pressed: Option<bool>,
    busy: bool,
    disabled: bool,
    reason: Option<SharedString>,
    destructive_hover: bool,
    /// Its icon alone says that it is on.
    bare: bool,
    menu: Option<bool>,
    invalid: bool,
    full: bool,
    leading: bool,
    tall: bool,
    tab_stop: bool,
    grabs: bool,
    tooltip: Option<Tooltip>,
    /// Its name where its face is shorter or says something else.
    name: Option<SharedString>,
    ink: Option<gpui::Hsla>,
    joined: Vec<Side>,
    /// The number of a page, and whether it is the current one.
    page: Option<bool>,
    turning: bool,
    dot: Option<(gpui::Hsla, bool)>,
    on_picture: bool,
    focus: Option<FocusHandle>,
    href: Option<SharedString>,
    click: Option<Click>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: ButtonVariant::default(),
            size: ControlSize::default(),
            icon: None,
            icon_end: None,
            icon_ink: None,
            note: None,
            chevron: false,
            waiting: false,
            square: false,
            look: None,
            pressed: None,
            busy: false,
            disabled: false,
            reason: None,
            destructive_hover: false,
            bare: false,
            menu: None,
            invalid: false,
            full: false,
            leading: false,
            tall: false,
            tab_stop: true,
            grabs: false,
            tooltip: None,
            name: None,
            ink: None,
            joined: Vec::new(),
            page: None,
            turning: false,
            dot: None,
            on_picture: false,
            focus: None,
            href: None,
            click: None,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The name for a screen reader, where the page around the button gives the rest: "New" for "New job".
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The text color at rest, in place of the color of its look, as on a tinted strip.
    pub fn ink(mut self, ink: impl Into<Option<gpui::Hsla>>) -> Self {
        self.ink = ink.into();
        self
    }

    /// Joins the button to another button on that side: no corners there.
    pub fn joined(mut self, side: Side) -> Self {
        self.joined.push(side);
        self
    }

    /// Turns the icon while the button's work runs. The button still accepts a press, which `busy` does not.
    pub fn turning(mut self, turning: bool) -> Self {
        self.turning = turning;
        self
    }

    /// On or off, for a button that toggles.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// Adds a dot for a state before the words. The dot pulses while `live` is true.
    pub fn dot(mut self, color: gpui::Hsla, live: bool) -> Self {
        self.dot = Some((color, live));
        self
    }

    /// For a button on top of a dark picture, in any scheme of the page.
    pub fn on_picture(mut self) -> Self {
        self.on_picture = true;
        self
    }

    pub fn outline(self) -> Self {
        self.variant(ButtonVariant::Outline)
    }

    pub fn secondary(self) -> Self {
        self.variant(ButtonVariant::Secondary)
    }

    pub fn ghost(self) -> Self {
        self.variant(ButtonVariant::Ghost)
    }

    pub fn destructive(self) -> Self {
        self.variant(ButtonVariant::Destructive)
    }

    pub fn link(self) -> Self {
        self.variant(ButtonVariant::Link)
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// An icon before the words.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The color of the icon, in place of the color of the words, such as the color of a level or a state.
    pub fn icon_ink(mut self, ink: impl Into<Option<gpui::Hsla>>) -> Self {
        self.icon_ink = ink.into();
        self
    }

    /// Muted words after the label: "Changed" beside the name of a view.
    pub fn note(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.note = words.into();
        self
    }

    /// An icon after the words.
    pub fn icon_end(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon_end = icon.into();
        self
    }

    /// A muted chevron after the words. It shows that the button opens something below it.
    pub fn chevron(mut self) -> Self {
        self.icon_end = Some(icons::CHEVRON_DOWN);
        self.chevron = true;
        self
    }

    /// The work that a press started is in progress. The spinner shows, presses do nothing, and the look stays.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// The user cannot press the button, and Tab does not reach it. If possible, use [`Button::reason`] instead.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot press the button now, in its tooltip. Tab still reaches the button.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Disabled until the thing that it needs is there. That thing must be visible beside the button. Tab still reaches
    /// the button.
    pub fn waiting(mut self, waiting: bool) -> Self {
        self.waiting = waiting;
        self
    }

    /// Gets the critical tint under the pointer. Use it for a button that destroys something but must not be too
    /// strong.
    pub fn destructive_hover(mut self) -> Self {
        self.destructive_hover = true;
        self
    }

    /// The button opens a menu, and `open` tells if the menu is open now. An open button shows as open, and never as
    /// pressed down.
    pub fn menu(mut self, open: bool) -> Self {
        self.menu = Some(open);
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// The height of a touch target at every width, as on a sign-in screen.
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }

    /// As wide as its container, with its words in the center.
    pub fn full(mut self) -> Self {
        self.full = true;
        self
    }

    /// As wide as its container, with its words at the start, as for the action below the rows of a card.
    pub fn leading(mut self) -> Self {
        self.leading = true;
        self.full()
    }

    /// Whether Tab reaches the button. Set it to false for a button that the keys of its own row replace.
    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.tab_stop = stop;
        self
    }

    pub fn tooltip(mut self, tooltip: Tooltip) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Its icon alone, the label being its name.
    pub(crate) fn square(mut self, square: bool) -> Self {
        self.square = square;
        self
    }

    /// The number of a page: as wide as it is high, or wider for more digits. The current one has an edge.
    pub(crate) fn page(mut self, current: bool) -> Self {
        self.page = Some(current);
        self.variant(if current {
            ButtonVariant::Outline
        } else {
            ButtonVariant::Ghost
        })
    }

    /// The handle it is focused by, for a part that sends the focus to it.
    pub(crate) fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Makes the button a link that looks like a button. A press first does what [`Button::on_click`] does, and then
    /// follows the address. A disabled or busy button is a plain button.
    pub fn href(mut self, href: impl Into<Option<SharedString>>) -> Self {
        self.href = href.into();
        self
    }

    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(click));
        self
    }

    fn paint(&self, t: &Tokens, state: &str) -> Paint {
        let look = self
            .look
            .filter(|_| self.variant == ButtonVariant::Ghost)
            .unwrap_or(self.variant.key());
        t.try_paint(&format!("button.{look}.{state}.container"))
            .or_else(|| t.try_paint(&format!("button.{}.{state}.container", self.variant.key())))
            .unwrap_or_default()
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shut = self.disabled || self.waiting || self.reason.is_some();
        let takes = !shut && !self.busy;
        let focus = match &self.focus {
            Some(handle) => Focus::of(handle.clone(), window),
            None => focus(self.id.clone(), window, cx),
        };
        let open = self.menu == Some(true);
        let on = self.pressed == Some(true);

        let mut rest = self.paint(&t, "rest");
        let mut hover = self.paint(&t, "hover");
        // a ghost button that is on stands as an icon button does, an outlined one on muted ground
        if on && self.bare {
            hover.ink = self.ink.or(hover.ink);
        } else if on && (self.look.is_some() || self.variant == ButtonVariant::Ghost) {
            rest = t.paint("button.icon-button.pressed.container");
            hover = rest;
        } else if on && self.variant == ButtonVariant::Outline {
            rest.ground = Some(t.color("muted"));
            hover = Paint {
                ground: rest.ground,
                ink: self.ink.or(hover.ink),
                ..hover
            };
        }
        if open && let Some(paint) = t.try_paint(&format!("button.{}.open.container", self.variant.key())) {
            rest = paint;
            hover = paint;
        }
        if self.destructive_hover {
            hover = t.paint("button.destructive-hover.hover.container");
        }
        rest.ink = self.ink.or(rest.ink);
        if self.on_picture && self.variant == ButtonVariant::Default {
            let (ground, ink) = (t.color("terminal-foreground"), Some(t.color("terminal")));
            (rest.ground, rest.ink) = (Some(ground), ink);
            (hover.ground, hover.ink) = (Some(ground.opacity(0.85)), ink);
        } else if self.on_picture {
            let ink = self.ink.or(Some(t.color("terminal-foreground")));
            (rest.ground, rest.ink) = (None, ink);
            hover = Paint {
                ground: Some(t.color_at("terminal-foreground", 0.15)),
                ink,
                ..rest
            };
        }
        if self.invalid {
            rest.edge = self.paint(&t, "invalid").edge.or(rest.edge);
            hover.edge = rest.edge;
        }

        let finger = t.length("spacing-finger");
        let grows = t.phone && self.size != ControlSize::Xs;
        let drawn = if self.tall { finger } else { self.size.height(&t) };
        let height = if grows { drawn.max(finger) } else { drawn };
        let radius = if is_round(cx) {
            height / 2.0
        } else {
            self.size.radius(&t)
        };
        let border = px(1.0);
        let small = matches!(self.size, ControlSize::Xs | ControlSize::Sm);
        let (pad, pad_icon) = match self.size {
            ControlSize::Xs => (t.px(8.0), t.px(6.0)),
            ControlSize::Sm => (t.px(10.0), t.px(6.0)),
            ControlSize::Md | ControlSize::Lg => (t.px(10.0), t.px(8.0)),
        };
        // an icon alone at the small size is a step larger than beside words
        let side = if self.square && self.size == ControlSize::Sm {
            t.px(16.0)
        } else {
            self.size.icon() * t.zoom
        };
        let link = self.variant == ButtonVariant::Link;
        let name = self.name.clone().unwrap_or_else(|| self.label.clone());
        let sinks = takes && self.menu.is_none();

        let link_to = self.href.clone().filter(|_| takes);
        let click = match (self.click.clone(), link_to.clone()) {
            (click, Some(href)) => Some(Rc::new(move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(click) = &click {
                    click(event, window, cx);
                }
                open_link(&href, window, cx);
            }) as Click),
            (click, None) => click,
        };
        let click = click.filter(|_| takes);
        let reach = click.clone().filter(|_| t.phone && !grows);
        let mut outline = self.paint(&t, "focus").outline.unwrap_or_else(|| focus_outline(&t));
        if self.page.is_some() {
            // the number beside it is so near that its ground would cover the ring
            outline.offset = px(0.0);
        }

        let button = div()
            .id(self.id.clone())
            .role(if link_to.is_some() { Role::Link } else { Role::Button })
            .aria_label(name.clone())
            .when_some(self.reason.clone(), |b, reason| b.aria_description(reason))
            .when_some(self.pressed, |b, on| b.aria_toggled(on.into()))
            .when_some(self.menu, |b, open| b.aria_expanded(open))
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .when(!self.leading, |b| b.justify_center())
            .h(height)
            .when(self.square, |b| b.w(height))
            .when(!self.square, |b| {
                b.pl(if self.icon.is_some() || self.busy {
                    pad_icon
                } else {
                    pad
                })
                .pr(if self.icon_end.is_some() { pad_icon } else { pad })
            })
            .when(self.page.is_some(), |b| b.min_w(height).px(t.px(6.0)))
            .when(self.full, |b| b.w_full())
            .gap(t.px(if small { 4.0 } else { 6.0 }))
            .rounded(radius)
            .map(|b| {
                self.joined.iter().fold(b, |b, side| match side {
                    Side::Left => b.rounded_l(px(0.0)),
                    Side::Right => b.rounded_r(px(0.0)),
                    Side::Top => b.rounded_t(px(0.0)),
                    Side::Bottom => b.rounded_b(px(0.0)),
                })
            })
            .border(border)
            .border_color(gpui::transparent_black())
            .text_role(&t, self.size.words())
            .whitespace_nowrap()
            .paint(rest)
            .when(!self.disabled, |b| {
                b.track_focus(&focus.handle.clone().tab_stop(self.tab_stop))
            })
            .when(shut, |b| b.opacity(t.number("disabled-opacity")).cursor_not_allowed())
            .when(takes, |b| {
                let b = if self.grabs {
                    b.cursor_grab()
                } else {
                    b.cursor_pointer()
                };
                b.hover(|b| {
                    let b = b.paint(hover);
                    if link { b.underline() } else { b }
                })
            })
            .when(sinks, |b| b.active(|b| b.top(px(1.0))))
            .when_some(click, |b, click| {
                b.on_click(move |event, window, cx| click(event, window, cx))
            })
            .when(focus.visible, |b| b.child(ring(outline, radius, border)))
            .child(probe(name.clone()));

        let start = if self.busy {
            Some(spinner((self.id.clone(), "busy"), side).into_any_element())
        } else {
            self.icon.map(|icon| match self.turning {
                true => icon.size(side).spin((self.id.clone(), "turning")).into_any_element(),
                false => icon.size(side).ink(self.icon_ink).into_any_element(),
            })
        };
        let mark = self.dot.map(|(color, lit)| {
            let mark = dot(t.px(6.0), color);
            if lit {
                live((self.id.clone(), "dot"), mark).into_any_element()
            } else {
                mark.into_any_element()
            }
        });
        let button = button
            .children(start)
            .children(mark)
            .when(!self.square, |b| b.child(self.label))
            .children(self.note.map(|note| {
                div()
                    .weight(&t, Weight::Regular)
                    .text_color(t.color("muted-foreground"))
                    .child(note)
            }))
            .children(self.icon_end.map(|icon| {
                let quiet = self.chevron && self.variant != ButtonVariant::Default;
                let ink = quiet.then(|| t.color("muted-foreground"));
                icon.size(side).ink(ink)
            }))
            // below md a small button keeps its drawn size and takes a finger's around it
            .when_some(reach, |b, click| {
                let out = -((finger - drawn) / 2.0 + border);
                b.child(
                    div()
                        .id("finger")
                        .absolute()
                        .top(out)
                        .bottom(out)
                        .when(self.square, |f| f.left(out).right(out))
                        .when(!self.square, |f| f.left_0().right_0())
                        .on_click(move |event, window, cx| {
                            cx.stop_propagation();
                            click(event, window, cx);
                        }),
                )
            });

        let button = noted(button, move |node| {
            if shut {
                node.set_disabled();
            }
            if self.page == Some(true) {
                node.set_aria_current(AriaCurrent::Page);
            }
        });
        let tooltip = match self.reason {
            Some(reason) => Some(Tooltip::new(reason).tap()),
            None => self.tooltip.filter(|_| !open),
        };
        match tooltip {
            Some(tooltip) => tooltip
                .on(self.id, focus.visible, button, window, cx)
                .into_any_element(),
            None => button.into_any_element(),
        }
    }
}

/// A square button with only an icon. Its tooltip shows its name.
#[derive(IntoElement)]
pub struct IconButton {
    button: Button,
    tooltip: Option<SharedString>,
    side: Side,
    shortcut: Option<SharedString>,
    quiet: bool,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Self {
        let mut button = Button::new(id, label).ghost().size(ControlSize::Sm).icon(icon);
        button.square = true;
        button.look = Some("icon-button");
        Self {
            button,
            tooltip: None,
            side: Side::Top,
            shortcut: None,
            quiet: false,
        }
    }

    /// For a button on top of a dark picture, in any scheme of the page.
    pub fn on_picture(mut self) -> Self {
        self.button.on_picture = true;
        self
    }

    /// Removes the tooltip, for a button in a set where the position of each button shows what it does.
    pub fn no_tooltip(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.button.variant = variant;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.button.size = size;
        self
    }

    /// A longer sentence for the tooltip, in place of the label.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// The side where the tooltip opens, for a button at the edge of the page.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// The key that does the same, shown in the tooltip.
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// The icon color at rest, in place of the button's own, as on a tinted strip.
    pub fn ink(mut self, ink: impl Into<Option<gpui::Hsla>>) -> Self {
        self.button.ink = ink.into();
        self
    }

    /// On or off, for a button that toggles.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.button.pressed = Some(pressed);
        self
    }

    /// Gets the critical tint under the pointer.
    pub fn destructive(mut self) -> Self {
        self.button.destructive_hover = true;
        self
    }

    /// On or off as a star is: filled while on, and where it has no frame, without the ground of a
    /// button that is pressed.
    pub(crate) fn starred(mut self, on: bool, label: SharedString) -> Self {
        if on {
            self.button.icon = self.button.icon.map(Icon::filled);
        }
        self.button.label = label;
        self.button.pressed = Some(on);
        self.button.bare = self.button.variant == ButtonVariant::Ghost;
        self
    }

    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.button.tab_stop = stop;
        self
    }

    /// Joins the button to another button on that side: no corners there.
    pub fn joined(mut self, side: Side) -> Self {
        self.button = self.button.joined(side);
        self
    }

    /// Turns the icon while the button's work runs. The button still accepts a press.
    pub fn turning(mut self, turning: bool) -> Self {
        self.button.turning = turning;
        self
    }

    /// The handle it is focused by, for a part that sends the focus to it.
    pub(crate) fn focus(mut self, focus: FocusHandle) -> Self {
        self.button.focus = Some(focus);
        self
    }

    /// Something is dragged by it, as the pointer over it says.
    pub(crate) fn grabs(mut self) -> Self {
        self.button.grabs = true;
        self
    }

    pub fn menu(mut self, open: bool) -> Self {
        self.button.menu = Some(open);
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.button.busy = busy;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.button.disabled = disabled;
        self
    }

    /// Disabled until the thing that it needs is there. That thing must be visible beside the button. Tab still reaches
    /// the button.
    pub fn waiting(mut self, waiting: bool) -> Self {
        self.button.waiting = waiting;
        self
    }

    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.button.reason = reason.into();
        self
    }

    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.button.click = Some(Rc::new(click));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        if self.quiet {
            return self.button;
        }
        let words = self.tooltip.unwrap_or_else(|| self.button.label.clone());
        self.button
            .tooltip(Tooltip::new(words).side(self.side).keys(self.shortcut))
    }
}
