//! Chip (sokkel-design `parts/chip`): a value that the user can read, press, choose, remove or open. [`Chip::status`]
//! is sokkel-ui's status chip.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, ImageSource, ObjectFit, Role, SharedString, Window, div, img,
    prelude::*, px,
};

use super::pieces::follows;
use super::{KindColor, finger, press};
use crate::widgets::button::Click;
use crate::{
    Align, Icon, Menu, MenuItem, Paint, PaintExt, StatusLook, TextExt, TextRole, Tooltip, dot, focus, focus_outline,
    icons, ring, row, status_dot, status_look, tokens, word,
};

/// The tone of a chip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChipTone {
    #[default]
    Neutral,
    Good,
    Critical,
    Warning,
    Info,
    /// Only an edge.
    Outline,
    /// A value that is not there: a dashed edge and muted words.
    Absent,
}

impl ChipTone {
    fn key(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Good => "good",
            Self::Critical => "critical",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Outline => "outline",
            Self::Absent => "absent",
        }
    }
}

/// The color of a category: one of the five colors of the chart palette, or a kind color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hue {
    /// 1 to 5.
    Chart(u8),
    Kind(KindColor),
}

impl Hue {
    /// The hue's name in the paints: `1`, `blue`.
    pub(crate) fn key(self) -> String {
        match self {
            Self::Chart(nth) => nth.clamp(1, 5).to_string(),
            Self::Kind(kind) => kind.key().to_owned(),
        }
    }
}

impl From<KindColor> for Hue {
    fn from(kind: KindColor) -> Self {
        Self::Kind(kind)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChipSize {
    /// For a line of text or the cell of a table.
    #[default]
    Sm,
    /// For a place of its own, as high as a button.
    Md,
}

#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    look: String,
    dashed: bool,
    /// In the muted ink, for a chip that counts what others say.
    pub(super) quiet: bool,
    size: ChipSize,
    mono: bool,
    icon: Option<Icon>,
    dot: Option<StatusLook>,
    mark: Option<Hsla>,
    picture: Option<ImageSource>,
    title: Option<SharedString>,
    select_label: Option<SharedString>,
    selected: Option<bool>,
    click: Option<Click>,
    href: Option<(SharedString, bool)>,
    menu: Option<Vec<MenuItem>>,
    menu_align: Align,
    menu_open: bool,
    remove: Option<Click>,
    remove_label: Option<SharedString>,
}

impl Chip {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            look: ChipTone::Neutral.key().to_owned(),
            dashed: false,
            quiet: false,
            size: ChipSize::Sm,
            mono: false,
            icon: None,
            dot: None,
            mark: None,
            picture: None,
            title: None,
            select_label: None,
            selected: None,
            click: None,
            href: None,
            menu: None,
            menu_align: Align::Start,
            menu_open: false,
            remove: None,
            remove_label: None,
        }
    }

    /// A state with its color and its word: the state of a run or a health check, or one that the app set with
    /// [`crate::set_statuses`].
    pub fn status(id: impl Into<ElementId>, status: &str, cx: &App) -> Self {
        Self::look(id, status_look(status, cx))
    }

    /// A state whose look the app already knows.
    pub fn look(id: impl Into<ElementId>, look: StatusLook) -> Self {
        let mut chip = Self::new(id, look.label.clone());
        chip.look = look.color.chip().to_owned();
        chip.dashed = look.color == crate::StatusColor::Skipped;
        chip.dot = Some(look);
        chip
    }

    /// Removes the dot from the chip of a state.
    pub fn no_dot(mut self) -> Self {
        self.dot = None;
        self
    }

    /// Other words than the state's own, for one chip that gives more information.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn tone(mut self, tone: ChipTone) -> Self {
        self.look = tone.key().to_owned();
        self.dashed = tone == ChipTone::Absent;
        self
    }

    /// The color of a category, in place of the tone.
    pub fn hue(mut self, hue: impl Into<Hue>) -> Self {
        self.look = format!("hue-{}", hue.into().key());
        self.dashed = false;
        self
    }

    pub fn size(mut self, size: ChipSize) -> Self {
        self.size = size;
        self
    }

    /// Shows the words in the code face, for an id, a tag or a key.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// A dot of this color before the words. Use the color of the same thing on a map or a chart.
    pub fn dot(mut self, color: Hsla) -> Self {
        self.mark = Some(color);
        self
    }

    /// A small picture before the words, such as the picture of a file.
    pub fn picture(mut self, picture: impl Into<ImageSource>) -> Self {
        self.picture = Some(picture.into());
        self
    }

    /// The text on hover: the full value if the chip cuts it, or its meaning.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Makes the chip a button.
    pub fn on_click(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(click));
        self
    }

    /// The action of a press, if the words do not tell it: "Filter by harbor".
    pub fn select_label(mut self, label: impl Into<SharedString>) -> Self {
        self.select_label = Some(label.into());
        self
    }

    /// Makes a button chip a toggle, on or off.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Makes the chip a link.
    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.href = Some((href.into(), false));
        self
    }

    /// Makes the chip a link that leaves the app, with a mark that shows this.
    pub fn external(mut self, href: impl Into<SharedString>) -> Self {
        self.href = Some((href.into(), true));
        self
    }

    /// Makes the chip the trigger of a menu.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = Some(items.into_iter().collect());
        self
    }

    pub fn menu_align(mut self, align: Align) -> Self {
        self.menu_align = align;
        self
    }

    /// The menu is open at the start.
    pub fn default_open(mut self, open: bool) -> Self {
        self.menu_open = open;
        self
    }

    /// Adds a remove button at the end of the chip.
    pub fn on_remove(mut self, remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }

    /// The name of the remove button, "Remove harbor". The default is "Remove".
    pub fn remove_label(mut self, label: impl Into<SharedString>) -> Self {
        self.remove_label = Some(label.into());
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let on = self.selected == Some(true);
        let paint = |state: &str, piece: &str| t.try_paint(&format!("chip.{}.{state}.{piece}", self.look));
        let rest = paint("rest", "container").unwrap_or_default();
        let worn = paint("selected", "container").filter(|_| on).unwrap_or(rest);
        let (height, pad, side, role) = match self.size {
            ChipSize::Sm => (t.px(20.0), t.px(6.0), t.px(12.0), TextRole::Badge),
            ChipSize::Md => (t.target(t.density("control")), t.px(10.0), t.px(14.0), TextRole::Xs),
        };
        let radius = t.radius("chip");
        let external = self.href.as_ref().is_some_and(|(_, external)| *external);
        let after = if self.menu.is_some() {
            Some(icons::CHEVRON_DOWN)
        } else {
            external.then_some(icons::ARROW_UP_RIGHT)
        };
        let mono = self.mono;
        let outline = t
            .paint("chip.base.focus.face")
            .outline
            .unwrap_or_else(|| focus_outline(&t));
        let has_remove = self.remove.is_some();
        // the face lies over the chip's edge, so a press and its ring are as tall as the chip
        let face = |t: &crate::Tokens| {
            row()
                .relative()
                .min_w_0()
                .h(height)
                .m(px(-1.0))
                .pl(pad)
                .pr(if has_remove { px(0.0) } else { pad })
                .gap(t.px(4.0))
                .children(self.dot.map(|look| status_dot("dot", &look, t.px(8.0), t)))
                .children(self.mark.map(|color| dot(t.px(8.0), color)))
                .children(self.icon.map(|icon| icon.size(side)))
                .children(self.picture.clone().map(|picture| {
                    img(picture)
                        .flex_none()
                        .size(t.px(14.0))
                        .rounded(t.radius("mini"))
                        .object_fit(ObjectFit::Cover)
                }))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .when(mono, |words| words.code_role(t, role))
                        .child(self.label.clone()),
                )
                .children(after.map(|icon| div().opacity(0.7).child(icon.size(side))))
        };

        let click: Option<Click> = match (&self.href, &self.click) {
            (Some((href, _)), _) => Some(follows(href.clone())),
            (None, click) => click.clone(),
        };
        let name = self.select_label.clone().unwrap_or_else(|| self.label.clone());
        let mut tip = self.title.clone().or(self.select_label);
        let id = self.id;
        let mut focused = false;
        let face: AnyElement = match (self.menu, click) {
            (Some(items), _) => {
                let place = self.menu_align;
                let face_focus = focus((id.clone(), "face"), window, cx);
                let face = face(&t);
                let t = t.clone();
                Menu::new((id.clone(), "menu"), items)
                    .align(place)
                    .default_open(self.menu_open)
                    .trigger(move |menu, _, cx| {
                        let open = menu.is_open(cx);
                        let toggle: Click = Rc::new(menu.toggles());
                        pressable(
                            face,
                            Role::Button,
                            name,
                            &face_focus,
                            toggle,
                            height,
                            outline,
                            radius,
                            &t,
                        )
                        .aria_expanded(open)
                    })
                    .into_any_element()
            }
            (None, Some(click)) => {
                let role = if self.href.is_some() { Role::Link } else { Role::Button };
                let name = if external {
                    format!("{name}, {}", word(cx, "chip.newTab")).into()
                } else {
                    name
                };
                let focus = focus((id.clone(), "face"), window, cx);
                focused = focus.visible;
                pressable(face(&t), role, name, &focus, click, height, outline, radius, &t)
                    .when_some(self.selected, |face, on| face.aria_toggled(on.into()))
                    .into_any_element()
            }
            (None, None) => {
                if tip.is_some() {
                    tip = self.title;
                }
                face(&t).into_any_element()
            }
        };

        let remove = self.remove.map(|remove| {
            let state = |hover: bool| match (on, hover) {
                (true, true) => "selected+hover",
                (true, false) => "selected",
                (false, true) => "hover",
                (false, false) => "rest",
            };
            let quiet: Paint = paint(state(false), "remove").unwrap_or_default();
            let lit = paint(state(true), "remove").unwrap_or_default();
            let name = self.remove_label.unwrap_or_else(|| word(cx, "chip.remove"));
            let focus = focus((id.clone(), "remove"), window, cx);
            let radius = t.radius("mini");
            let x = row()
                .relative()
                .flex_none()
                .p(px(2.0))
                .rounded(radius)
                .paint(quiet)
                .hover(|x| x.paint(lit))
                .child(icons::X.size(side))
                .children(finger(&t, side + px(4.0), px(2.0), &remove));
            let x = press(x, "remove", Role::Button, name.clone(), &focus, remove)
                .when(focus.visible, |x| x.child(ring(outline, radius, px(0.0))));
            let x = Tooltip::new(name).on((id.clone(), "remove"), focus.visible, x, window, cx);
            div().mx(px(2.0)).child(x)
        });

        let chip: Div = row()
            .max_w_full()
            .min_w_0()
            .h(height)
            .border_1()
            .border_color(gpui::transparent_black())
            .when(self.dashed, |chip| chip.border_dashed())
            .rounded(radius)
            .text_role(&t, role)
            .whitespace_nowrap()
            .paint(worn)
            .when(self.quiet, |chip| chip.text_color(t.color("muted-foreground")));
        let chip = chip.id(id.clone()).child(face).children(remove);
        match tip {
            Some(tip) => Tooltip::new(tip).on(id, focused, chip, window, cx).into_any_element(),
            None => chip.into_any_element(),
        }
    }
}

fn pressable(
    face: Div,
    role: Role,
    name: SharedString,
    focus: &crate::Focus,
    click: Click,
    height: gpui::Pixels,
    outline: crate::Outline,
    radius: gpui::Pixels,
    t: &crate::Tokens,
) -> gpui::Stateful<Div> {
    let area = finger(t, height, px(0.0), &click);
    press(face, "face", role, name, focus, click)
        .hover(|face| face.underline())
        .children(area)
        .when(focus.visible, |face| face.child(ring(outline, radius, px(0.0))))
}
