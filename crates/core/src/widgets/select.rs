//! Select (sokkel-design `parts/select`): a control that shows the chosen option, and the list that it opens.
//! [`Select`] is only the control, and [`SelectField`] is the control in a field. The list is [`OptionList`], which
//! other parts that pick from a list also use.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ClickEvent, Div, ElementId, FocusHandle, KeyDownEvent, Pixels, Role,
    ScrollHandle, SharedString, Stateful, Task, Window, div, point, prelude::*, px, size,
};

use super::field::halo;
use super::menu::Highlight;
use super::search_list::Make;
use crate::within::is_round;
use crate::{
    Align, ControlSize, Field, Fielded, Icon, PaintExt, Place, Popover, Room, RowHeights, SearchList, SearchSource,
    Side, TextExt, TextRole, Tokens, Tooltip, col, focus, icons, popover_state, popup_surface, probe, row,
    rows_in_view, scroll_area, scroll_state, swatch, tokens,
};

/// The element at the start of an option.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Lead {
    #[default]
    None,
    Icon(Icon),
    /// A dot in the color of a state or a kind.
    Dot(gpui::Hsla),
    /// The colors of a theme, by the name of the theme.
    Theme(SharedString),
    /// The option without a theme, among options that have one.
    NoTheme,
    /// A small picture of the thing that the option represents.
    Picture(LeadPicture),
}

impl Lead {
    pub fn picture<E: IntoElement>(draw: impl Fn() -> E + 'static) -> Self {
        Self::Picture(LeadPicture(Rc::new(move || draw().into_any_element())))
    }
}

/// The function that draws a [`Lead::Picture`] or a [`SelectOption::row`].
#[derive(Clone)]
pub struct LeadPicture(pub(super) Rc<dyn Fn() -> AnyElement>);

impl PartialEq for LeadPicture {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for LeadPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LeadPicture")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SelectOption {
    pub value: SharedString,
    pub label: SharedString,
    pub lead: Lead,
    pub row: Option<LeadPicture>,
    pub detail: Option<SharedString>,
    pub disabled: bool,
    pub group: Option<SharedString>,
    pub rule: bool,
}

impl SelectOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            lead: Lead::None,
            row: None,
            detail: None,
            disabled: false,
            group: None,
            rule: false,
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.lead = icon.into().map_or(Lead::None, Lead::Icon);
        self
    }

    pub fn dot(mut self, color: gpui::Hsla) -> Self {
        self.lead = Lead::Dot(color);
        self
    }

    pub fn theme(mut self, name: impl Into<SharedString>) -> Self {
        self.lead = Lead::Theme(name.into());
        self
    }

    pub fn no_theme(mut self) -> Self {
        self.lead = Lead::NoTheme;
        self
    }

    /// The element that a list shows in place of the label, such as the chip of a state. The label is still the name of
    /// the option. The search uses it, and the control shows it after the choice.
    pub fn row<E: IntoElement>(mut self, draw: impl Fn() -> E + 'static) -> Self {
        self.row = Some(LeadPicture(Rc::new(move || draw().into_any_element())));
        self
    }

    /// A muted fact beside or below the label.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The label above the group of the option. Options of one group must follow each other.
    pub fn group(mut self, label: impl Into<SharedString>) -> Self {
        self.group = Some(label.into());
        self
    }

    /// Separates the option from those above it with a line, without the name of a group.
    pub fn apart(mut self) -> Self {
        self.rule = true;
        self
    }
}

/// An option whose value is its label.
impl<S: Into<SharedString>> From<S> for SelectOption {
    fn from(label: S) -> Self {
        let label = label.into();
        Self::new(label.clone(), label)
    }
}

/// A sample of a theme: its background, text color, primary color and third chart color, for any theme of the page.
/// `None` draws the empty box with a dashed edge.
#[derive(IntoElement)]
pub struct ThemeSwatch(pub Option<SharedString>);

impl RenderOnce for ThemeSwatch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let base = row()
            .flex_none()
            .w(px(28.0))
            .h(px(16.0))
            .justify_center()
            .gap(px(2.0))
            .border_1()
            .rounded(t.length("radius-sm"));
        match self.0.and_then(|name| swatch(&name, t.dark)) {
            Some(sample) => base
                .bg(sample.ground)
                .border_color(sample.edge)
                .children(sample.dots.map(|color| crate::dot(px(6.0), color))),
            None => base.border_dashed().border_color(t.color("border-strong")),
        }
    }
}

pub(crate) fn draw_lead(lead: &Lead, ink: Option<gpui::Hsla>) -> Option<AnyElement> {
    Some(match lead {
        Lead::None => return None,
        Lead::Icon(icon) => icon.size(px(16.0)).ink(ink).into_any_element(),
        Lead::Dot(color) => crate::dot(px(8.0), *color).into_any_element(),
        Lead::Theme(name) => ThemeSwatch(Some(name.clone())).into_any_element(),
        Lead::NoTheme => ThemeSwatch(None).into_any_element(),
        Lead::Picture(LeadPicture(draw)) => draw(),
    })
}

/// How a list writes its options.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RowLook {
    pub below: bool,
    pub codes: bool,
    pub mono: bool,
    /// A box to tick before each, for a list several are chosen from.
    pub ticks: bool,
    /// The labels as small as the control they are chosen in.
    pub small: bool,
}

/// The option at `at` as a row of a list, without what a press or the pointer does.
pub(crate) fn option_row(
    at: usize,
    option: &SelectOption,
    lit: bool,
    chosen: bool,
    look: RowLook,
    t: &Tokens,
) -> Stateful<Div> {
    let paint = |state: &str, piece: &str| t.paint(&format!("select.base.{state}.{piece}"));
    let state = if lit { "highlighted" } else { "rest" };
    let detail = option.detail.clone().map(|words| {
        div()
            .flex_none()
            .text_role(t, TextRole::Help)
            .when(look.codes, |d| d.code_role(t, TextRole::Help))
            .paint(paint(state, "detail"))
            .child(words)
    });
    let (under, beside) = if look.below { (detail, None) } else { (None, detail) };
    row()
        .id(("option", at))
        .role(Role::ListBoxOption)
        .aria_label(option.label.clone())
        .aria_selected(chosen)
        .relative()
        .flex_none()
        .min_h(t.target(t.density("control")))
        .gap(px(8.0))
        .pl(px(if look.ticks { 8.0 } else { 6.0 }))
        .pr(px(if look.ticks { 8.0 } else { 32.0 }))
        .py(px(2.0))
        .rounded(t.length("radius-md"))
        .text_role(t, if look.small { TextRole::Help } else { TextRole::Body })
        .when(look.mono, |r| r.code_role(t, TextRole::Body))
        .paint(paint(if option.disabled { "disabled" } else { state }, "row"))
        .when(!option.disabled, |r| r.cursor_pointer())
        .when(look.ticks, |r| r.child(tick(chosen, t)))
        .children(draw_lead(&option.lead, paint(state, "lead").ink))
        .child(
            col()
                .when(!look.codes, |l| l.flex_1())
                .min_w_0()
                .child(match &option.row {
                    Some(LeadPicture(draw)) => row().child(draw()),
                    None => div().truncate().child(option.label.clone()),
                })
                .children(under),
        )
        .children(beside)
        .when(chosen && !look.ticks, |r| {
            r.child(
                row()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(8.0))
                    .child(icons::CHECK.size(px(16.0))),
            )
        })
        .child(probe(option.label.clone()))
}

/// A checkbox as a picture: the row around it is what is pressed.
fn tick(on: bool, t: &Tokens) -> Div {
    let state = if on { "checked" } else { "rest" };
    row()
        .flex_none()
        .justify_center()
        .size(px(16.0))
        .border_1()
        .rounded(t.radius("sm"))
        .paint(t.paint(&format!("checkbox-field.base.{state}.box")))
        .when(on, |el| el.child(icons::CHECK.size(px(14.0))))
}

type Pick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// A list longer than this draws only the rows in view.
const LONG: usize = 200;

/// How many letters an option's words take, by which the widest is found.
pub(crate) fn letters(option: &SelectOption) -> usize {
    let detail = option.detail.as_ref().map_or(0, |detail| detail.chars().count());
    option.label.chars().count() + detail
}

/// The `count` rows of a list, each drawn by `draw`: all of a short one, which is as wide as its
/// widest row, and of a long one those in view, as wide as `widest`'s words. `reveal` is scrolled
/// into view.
pub(crate) fn list_rows(
    id: &ElementId,
    count: usize,
    widest: Option<&SelectOption>,
    reveal: Option<usize>,
    scroll: &ScrollHandle,
    draw: impl Fn(usize) -> AnyElement + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    if count <= LONG {
        if let Some(at) = reveal {
            scroll.scroll_to_item(at);
        }
        return (0..count).map(draw).collect();
    }
    let t = tokens(window, cx);
    let tall = t.target(t.density("control"));
    let heights = window.use_keyed_state((id.clone(), "heights"), cx, |_, _| vec![tall; count]);
    if heights.read(cx).len() != count {
        heights.update(cx, |heights, _| *heights = vec![tall; count]);
    }
    let known = RowHeights::each(heights.read(cx).iter().copied());
    let words = widest.map(|option| {
        div()
            .flex_none()
            .h_0()
            .overflow_hidden()
            .invisible()
            .whitespace_nowrap()
            .px(px(32.0))
            .text_role(&t, TextRole::Body)
            .child(format!(
                "{} {}",
                option.label,
                option.detail.clone().unwrap_or_default()
            ))
            .into_any_element()
    });
    let rows = rows_in_view(known, move |range, _, _, _| range.map(draw).collect())
        .reveal(reveal, scroll)
        .measured(move |at, tall, _, cx| {
            heights.update(cx, |heights, cx| {
                heights[at] = tall;
                cx.notify();
            })
        });
    words.into_iter().chain([rows.into_any_element()]).collect()
}

/// A row of an open list.
enum Line {
    Rule,
    Group(SharedString),
    Option(usize),
}

impl Line {
    /// The rows a list is drawn in, group labels and rules between the options.
    fn all(options: &[SelectOption]) -> Vec<Self> {
        let mut lines = Vec::with_capacity(options.len());
        let mut last: Option<&SharedString> = None;
        for (i, option) in options.iter().enumerate() {
            let new = option.group.as_ref() != last;
            if (new && i > 0) || (!new && option.rule) {
                lines.push(Self::Rule);
            }
            if new {
                last = option.group.as_ref();
                lines.extend(last.cloned().map(Self::Group));
            }
            lines.push(Self::Option(i));
        }
        lines
    }

    fn rule(t: &Tokens) -> Div {
        let rule = div()
            .h(px(1.0))
            .mx(px(-4.0))
            .paint(t.paint("select.base.rest.separator"));
        div().flex_none().py(px(4.0)).child(rule)
    }

    fn group(label: &SharedString, t: &Tokens) -> Div {
        div()
            .flex_none()
            .px(px(6.0))
            .py(px(4.0))
            .text_role(t, TextRole::Help)
            .paint(t.paint("select.base.rest.groupLabel"))
            .child(label.clone())
    }
}

/// How a list lies over its trigger: as tall as the window lets it be there, scrolled so far, and
/// the middle of the chosen row so far down it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    height: Pixels,
    scrolled: Pixels,
    level: Pixels,
}

impl Laid {
    /// `whole` is the list's height with nothing cut, and `level` the middle of the chosen row in
    /// it. `None` where it would be a sliver, or the trigger stands at the window's very edge.
    fn new(whole: Pixels, level: Pixels, trigger: Bounds<Pixels>, window: Pixels) -> Option<Self> {
        let (margin, edge) = (px(5.0), px(20.0));
        if trigger.top() < edge || trigger.bottom() > window - edge {
            return None;
        }
        let start = trigger.center().y - level;
        let top = start.max(margin);
        let height = (start + whole).min(window - margin) - top;
        let scrolled = top - start;
        (height >= whole.min(px(100.0))).then_some(Self {
            height,
            scrolled,
            level: level - scrolled,
        })
    }

    /// Measured from the rows as they are drawn.
    fn measure(
        options: &[SelectOption],
        chosen: usize,
        look: RowLook,
        room: &Room,
        width: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        let t = tokens(window, cx);
        let lines = Line::all(options);
        if lines.len() > LONG {
            return None;
        }
        let (mut whole, mut level) = (px(5.0), px(5.0));
        for line in &lines {
            let mut row = match line {
                Line::Rule => Line::rule(&t).into_any_element(),
                Line::Group(label) => Line::group(label, &t).into_any_element(),
                Line::Option(i) => option_row(*i, &options[*i], false, false, look, &t).into_any_element(),
            };
            let space = size(AvailableSpace::Definite(width), AvailableSpace::MaxContent);
            let height = row.layout_as_root(space, window, cx).height;
            if matches!(line, Line::Option(i) if *i == chosen) {
                level = whole + height / 2.0;
            }
            whole += height;
        }
        Self::new(whole + px(5.0), level, room.trigger, room.window.height)
    }
}

/// The rows of a select, and of other parts that pick from a list. The arrows, Home, End and typed text move the
/// highlight. Enter, Space or a press picks.
#[derive(IntoElement)]
pub struct OptionList {
    id: ElementId,
    options: Rc<Vec<SelectOption>>,
    chosen: Vec<SharedString>,
    below: bool,
    codes: bool,
    mono: bool,
    small: bool,
    height: Pixels,
    scrolled: Pixels,
    focus: Option<FocusHandle>,
    pick: Pick,
}

impl OptionList {
    pub fn new(
        id: impl Into<ElementId>,
        options: impl IntoIterator<Item = SelectOption>,
        pick: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            options: Rc::new(options.into_iter().collect()),
            chosen: Vec::new(),
            below: false,
            codes: false,
            mono: false,
            small: false,
            height: px(320.0),
            scrolled: px(0.0),
            focus: None,
            pick: Rc::new(pick),
        }
    }

    pub fn chosen(mut self, values: impl IntoIterator<Item = SharedString>) -> Self {
        self.chosen = values.into_iter().collect();
        self
    }

    /// Puts the details below the labels.
    pub fn detail_below(mut self, below: bool) -> Self {
        self.below = below;
        self
    }

    /// The details are ids, so they show in the code face, directly after the labels.
    pub fn codes(mut self, codes: bool) -> Self {
        self.codes = codes;
        self
    }

    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// Makes the options as small as the text of the control.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// The maximum height. A longer list scrolls.
    pub fn max_height(mut self, height: Pixels) -> Self {
        self.height = height;
        self
    }

    /// Scrolled so far as it opens.
    fn scrolled(mut self, scrolled: Pixels) -> Self {
        self.scrolled = scrolled;
        self
    }

    /// The focus handle for the keys of the list. Use the handle of the popover.
    pub fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }
}

impl RenderOnce for OptionList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id;
        let scroll = scroll_state((id.clone(), "rows"), window, cx);
        let lines = Line::all(&self.options);

        let start = self.options.iter().position(|o| self.chosen.contains(&o.value));
        let highlight = window.use_keyed_state((id.clone(), "highlight"), cx, |_, _| {
            scroll.set_offset(point(px(0.0), -self.scrolled));
            Highlight::standing(start)
        });
        // options taken away since: a highlight past the last stands nowhere
        let count = self.options.len();
        if highlight.read(cx).at.is_some_and(|at| at >= count) {
            highlight.update(cx, |h, _| h.at = None);
        }
        let (at, moved) = highlight.update(cx, |h, _| (h.at, std::mem::take(&mut h.moved)));
        let drawn = lines.len();
        let reveal = at.filter(|_| moved);
        let reveal = reveal.and_then(|at| {
            lines
                .iter()
                .position(|line| matches!(line, Line::Option(i) if *i == at))
        });

        let keys = {
            let (options, pick, highlight) = (self.options.clone(), self.pick.clone(), highlight.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let takes: Vec<bool> = options.iter().map(|o| !o.disabled).collect();
                let key = event.keystroke.key.as_str();
                let now = cx.background_executor().now();
                match key {
                    "enter" | "space" => {
                        let option = highlight.read(cx).at.and_then(|at| options.get(at));
                        if let Some(option) = option.filter(|option| !option.disabled) {
                            let value = option.value.clone();
                            pick(&value, window, cx);
                        }
                    }
                    "down" | "up" => highlight.update(cx, |h, _| h.step(key == "down", &takes)),
                    "home" | "end" => highlight.update(cx, |h, _| {
                        h.at = None;
                        h.step(key == "home", &takes);
                    }),
                    _ => match event.keystroke.key_char.as_deref().filter(|c| !c.trim().is_empty()) {
                        Some(typed) if !event.keystroke.modifiers.modified() => highlight.update(cx, |h, _| {
                            let words: Vec<Option<&str>> = options
                                .iter()
                                .map(|o| (!o.disabled).then_some(o.label.as_ref()))
                                .collect();
                            h.type_ahead(typed, &words, now);
                        }),
                        _ => return,
                    },
                }
                cx.stop_propagation();
                highlight.update(cx, |_, cx| cx.notify());
            }
        };

        let look = RowLook {
            below: self.below,
            codes: self.codes,
            mono: self.mono,
            small: self.small,
            ..Default::default()
        };
        let widest = self.options.iter().max_by_key(|option| letters(option)).cloned();
        let (options, picked, pick, t) = (self.options, self.chosen, self.pick, t.clone());
        let draw = move |place: usize| {
            let i = match &lines[place] {
                Line::Rule => return Line::rule(&t).into_any_element(),
                Line::Group(label) => return Line::group(label, &t).into_any_element(),
                Line::Option(i) => *i,
            };
            let option = &options[i];
            let lit = at == Some(i) && !option.disabled;
            let over = highlight.clone();
            let (pick, value) = (pick.clone(), option.value.clone());
            option_row(i, option, lit, picked.contains(&option.value), look, &t)
                .when(!option.disabled, |r| {
                    r.on_hover(move |on, _, cx| {
                        over.update(cx, |h, cx| {
                            if *on && h.at != Some(i) {
                                h.at = Some(i);
                                cx.notify();
                            }
                        })
                    })
                    .on_click(move |_, window, cx| pick(&value, window, cx))
                })
                .into_any_element()
        };
        let rows = list_rows(&id, drawn, widest.as_ref(), reveal, &scroll, draw, window, cx);
        col()
            .id(id.clone())
            .role(Role::ListBox)
            .min_h_0()
            .when_some(self.focus, |l, focus| l.track_focus(&focus))
            .on_key_down(keys)
            .child(scroll_area((id, "rows"), window, cx, |area| area.p(px(4.0)).children(rows)).max_h(self.height))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectVariant {
    #[default]
    Field,
    /// A ghost button that shows the chosen value, for a bar or a place beside a heading.
    Quiet,
}

/// Only the control and its list, with `label` as the name. Use it in a toolbar, a cell or a sentence. In a form, use
/// [`SelectField`], which has the label, help and issues around it, and can be busy or required.
#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    label: SharedString,
    options: Vec<SelectOption>,
    value: Option<SharedString>,
    placeholder: SharedString,
    variant: SelectVariant,
    size: ControlSize,
    fine: bool,
    width: Option<Pixels>,
    full: bool,
    below: bool,
    chosen_detail: bool,
    codes: bool,
    mono: bool,
    read_only: bool,
    disabled: bool,
    busy: bool,
    reason: Option<SharedString>,
    invalid: Option<&'static str>,
    end: Option<Pixels>,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<OpenChange>,
    under: bool,
    focus: Option<FocusHandle>,
    change: Option<Pick>,
    search: Option<(SearchSource<SelectOption>, OptionPick)>,
    make: Option<Make<SelectOption>>,
}

type OpenChange = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
type OptionPick = Rc<dyn Fn(&SelectOption, &mut Window, &mut App)>;

impl Select {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = impl Into<SelectOption>>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options: options.into_iter().map(Into::into).collect(),
            value: None,
            placeholder: SharedString::default(),
            variant: SelectVariant::default(),
            size: ControlSize::Md,
            fine: false,
            width: None,
            full: false,
            below: false,
            chosen_detail: false,
            codes: false,
            mono: false,
            read_only: false,
            disabled: false,
            busy: false,
            reason: None,
            invalid: None,
            end: None,
            open: None,
            default_open: false,
            open_change: None,
            under: false,
            focus: None,
            change: None,
            search: None,
            make: None,
        }
    }

    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.value = value.into();
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = words.into();
        self
    }

    pub fn quiet(mut self) -> Self {
        self.variant = SelectVariant::Quiet;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Shows the value in the small text of an inspector's rows.
    pub fn fine(mut self) -> Self {
        self.fine = true;
        self
    }

    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// As wide as its container.
    pub fn full(mut self) -> Self {
        self.full = true;
        self
    }

    /// Always opens the list below the control. Without it, a list that opens with the pointer covers the control if
    /// there is space. The chosen row is then at the height of the value.
    pub fn under(mut self) -> Self {
        self.under = true;
        self
    }

    /// Puts the details below the labels in the list.
    pub fn detail_below(mut self) -> Self {
        self.below = true;
        self
    }

    /// Also shows the detail of the chosen option in the control.
    pub fn chosen_detail(mut self) -> Self {
        self.chosen_detail = true;
        self
    }

    /// The details are ids, so they show in the code face, directly after the labels. This also applies to the control.
    pub fn codes(mut self) -> Self {
        self.codes = true;
        self.chosen_detail = true;
        self
    }

    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// The user can open the list to read it, but cannot choose anything in it.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the user cannot use the control now, in its tooltip. Tab still reaches the control.
    pub fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.reason = reason.into();
        self
    }

    /// Whether the list is open, when the app controls it. Use it together with [`Select::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Adds a search to the list. The options are all here, or the app gives them while the user types. `change` is
    /// called with the picked option, in place of [`Select::on_change`].
    pub fn search(
        mut self,
        source: SearchSource<SelectOption>,
        change: impl Fn(&SelectOption, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.search = Some((source, Rc::new(change)));
        self
    }

    /// Adds a row to a list with a search that creates an option from the typed text, if no option has that name. The
    /// `change` of [`Select::search`] is called with the new option. If the user closes the list first, the option is
    /// not chosen.
    pub fn on_create(
        mut self,
        make: impl Fn(&SharedString, &mut App) -> Task<gpui::Result<SelectOption>> + 'static,
    ) -> Self {
        self.make = Some(Rc::new(make));
        self
    }

    /// The chosen option itself, for a list with a search that possibly does not contain it.
    pub fn chosen(mut self, option: impl Into<Option<SelectOption>>) -> Self {
        let option = option.into();
        self.value = option.as_ref().map(|option| option.value.clone());
        self.options.extend(option);
        self
    }

    /// Shut and colored as `field` is, with room for its issue mark after the chevron.
    pub(crate) fn held_by(mut self, field: &Field, focus: FocusHandle) -> Self {
        self.disabled = field.disabled;
        self.busy = field.busy;
        self.reason = field.reason.clone();
        self.invalid = field.tone().map(|tone| match tone {
            crate::IssueTone::Critical => "critical",
            crate::IssueTone::Warning => "warning",
        });
        self.end = Some(field.end_pad(px(8.0)));
        self.focus = Some(focus);
        self
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let kind = match self.variant {
            SelectVariant::Field => "field",
            SelectVariant::Quiet => "quiet",
        };
        let field = self.variant == SelectVariant::Field;
        let shut = self.disabled || self.busy || self.reason.is_some();
        let chosen = self
            .value
            .as_ref()
            .and_then(|value| self.options.iter().find(|o| o.value == *value))
            .cloned();
        let own = focus(self.id.clone(), window, cx);
        let handle = self.focus.unwrap_or(own.handle);
        let visible = handle.is_focused(window) && window.last_input_was_keyboard();
        let list = popover_state(self.id.clone(), window, cx);
        let open = self.open.unwrap_or(list.is_open(cx)) && !shut;

        let paint = |state: &str| t.paint(&format!("select.{kind}.{state}.container"));
        let state = match (self.invalid.is_some(), visible, open) {
            (true, true, _) => "invalid+focus",
            (true, false, _) => "invalid",
            (_, _, true) => "open",
            (_, true, _) => "focus",
            _ if chosen.is_none() => "placeholder",
            _ => "rest",
        };
        let mut look = paint(state);
        if chosen.is_none() {
            look.ink = paint("placeholder").ink;
        }
        if self.invalid == Some("warning") {
            let warning = t.paint(if visible {
                "text-field.base.warning+focus.control"
            } else {
                "text-field.base.warning.control"
            });
            look.edge = warning.edge;
            look.ring = warning.ring;
        }
        let hover = paint("hover");
        let height = t.target(self.size.height(&t));
        let radius = if is_round(cx) {
            height / 2.0
        } else {
            self.size.radius(&t)
        };
        let (pad, pad_end) = if field { (px(10.0), px(8.0)) } else { (px(8.0), px(6.0)) };
        let chevron = t.paint("select.base.rest.chevron").ink;
        let name: SharedString = match &chosen {
            Some(option) => format!("{}, {}", self.label, option.label).into(),
            None => self.label.clone(),
        };

        let value = match &chosen {
            Some(option) => row()
                .flex_1()
                .min_w_0()
                .gap(px(8.0))
                .children(draw_lead(&option.lead, t.paint("select.base.rest.lead").ink))
                .child(div().min_w_0().truncate().child(option.label.clone()))
                .children(option.detail.clone().filter(|_| self.chosen_detail).map(|words| {
                    div()
                        .flex_none()
                        .text_role(&t, TextRole::Help)
                        .when(self.codes, |d| d.code_role(&t, TextRole::Help))
                        .paint(t.paint("select.base.rest.detail"))
                        .child(words)
                })),
            None => row()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(self.placeholder.clone())),
        };
        let trigger = row()
            .id(self.id.clone())
            .role(Role::ComboBox)
            .aria_label(name)
            .aria_expanded(open)
            .relative()
            .h(height)
            .when(self.full, |c| c.w_full())
            .when_some(self.width, |c, width| c.w(width))
            .when(!self.full, |c| c.flex_none().max_w_full())
            .pl(pad)
            .pr(self.end.unwrap_or(pad_end))
            .gap(px(6.0))
            .border_1()
            .rounded(radius)
            .text_role(
                &t,
                match field {
                    true if self.fine && !t.phone => TextRole::Xs,
                    true => TextRole::Body,
                    false => TextRole::Action,
                },
            )
            .when(self.mono, |c| c.code_role(&t, TextRole::Body))
            .paint(look)
            .child(value)
            .child(icons::CHEVRON_DOWN.size(px(16.0)).ink(chevron))
            .when_some(look.ring, |c, (color, width)| c.child(halo(color, width, radius)))
            .when(!self.disabled, |c| c.track_focus(&handle.tab_stop(true)))
            .when(shut, |c| c.opacity(t.number("disabled-opacity")).cursor_not_allowed())
            .when(!shut, |c| {
                c.cursor_pointer().hover(|c| if open { c } else { c.paint(hover) })
            })
            .child(probe(self.label.clone()));

        if let Some(reason) = self.reason {
            return Tooltip::new(reason)
                .tap()
                .on((self.id, "why"), visible, trigger, window, cx)
                .into_any_element();
        }
        // busy, it keeps the focus and takes no choice
        if self.disabled || self.busy {
            return trigger.into_any_element();
        }

        let place = Place::new(Side::Bottom, Align::Start);
        let pressed = window.use_keyed_state((self.id.clone(), "pressed"), cx, |_, _| false);
        let over = !self.under && *pressed.read(cx);
        if !open && over {
            pressed.update(cx, |pressed, _| *pressed = false);
        }
        let options = Rc::new(self.options);
        let (value, change) = (self.value, self.change);
        let takes = !self.read_only;
        let (search, make) = (self.search, self.make);
        let searched = search.is_some();
        let (below, codes, mono, full) = (self.below, self.codes, self.mono, self.full);
        let typing = window.use_keyed_state((self.id.clone(), "typing"), cx, |_, _| Highlight::default());
        let typed = {
            let (options, value, change) = (options.clone(), value.clone(), change.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| -> bool {
                let Some(letter) = event.keystroke.key_char.as_deref().filter(|c| !c.trim().is_empty()) else {
                    return false;
                };
                if event.keystroke.modifiers.modified() || !takes || searched {
                    return false;
                }
                let words: Vec<Option<&str>> = options
                    .iter()
                    .map(|o| (!o.disabled).then_some(o.label.as_ref()))
                    .collect();
                let now = cx.background_executor().now();
                let at = typing.update(cx, |typing, _| {
                    typing.at = value.as_ref().and_then(|v| options.iter().position(|o| o.value == *v));
                    typing.type_ahead(letter, &words, now);
                    typing.at
                });
                if let (Some(at), Some(change)) = (at, &change)
                    && Some(&options[at].value) != value.as_ref()
                {
                    change(&options[at].value.clone(), window, cx);
                }
                true
            }
        };
        let part = self.id.clone();
        let popover = Popover::new(self.id)
            .held_by(&list)
            .place(place)
            .default_open(self.default_open)
            .when_some(self.open, Popover::open)
            .when_some(self.open_change, |list, change| {
                list.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .trigger(move |list, _, _| {
                let (keys, toggles) = (list.clone(), list.toggles());
                let opens = move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                    pressed.update(cx, |pressed, _| *pressed = matches!(event, ClickEvent::Mouse(_)));
                    toggles(event, window, cx);
                };
                div()
                    .when(full, |d| d.w_full())
                    .min_w_0()
                    .child(trigger.on_click(opens))
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if keys.is_open(cx) {
                            return;
                        }
                        if matches!(event.keystroke.key.as_str(), "down" | "up") {
                            cx.stop_propagation();
                            keys.show(window, cx);
                        } else if typed(event, window, cx) {
                            cx.stop_propagation();
                        }
                    })
            })
            .content(move |list, room: &Room, window, cx| {
                let t = tokens(window, cx);
                let shut = list.clone();
                let look = RowLook {
                    below,
                    codes,
                    mono,
                    ..Default::default()
                };
                let height = room.height(&place).min(px(384.0));
                let popup = popup_surface(&t).max_w(room.window.width - px(32.0));
                if let Some((source, change)) = search {
                    let held = value.clone();
                    let pick = move |option: &SelectOption, window: &mut Window, cx: &mut App| {
                        shut.hide(window, cx);
                        if takes && held.as_ref() != Some(&option.value) {
                            change(option, window, cx);
                        }
                    };
                    return popup.min_w(room.trigger.size.width.max(px(288.0))).child(
                        SearchList::new((part, "search"), source, pick)
                            .chosen(value)
                            .look(look)
                            .max_height(height)
                            .when_some(make, |list, make| list.on_create(move |text, cx| make(text, cx))),
                    );
                }
                let held = value.clone();
                let pick = move |picked: &SharedString, window: &mut Window, cx: &mut App| {
                    shut.hide(window, cx);
                    if let Some(change) = change.as_ref().filter(|_| takes && held.as_ref() != Some(picked)) {
                        change(picked, window, cx);
                    }
                };
                let least = room.trigger.size.width.max(px(144.0));
                let chosen = value.as_ref().and_then(|v| options.iter().position(|o| o.value == *v));
                let chosen = chosen.or((!options.is_empty()).then_some(0)).filter(|_| over);
                let laid = chosen.and_then(|at| Laid::measure(&options, at, look, room, least, window, cx));
                if let Some(laid) = laid {
                    list.lay_over(laid.level, cx);
                }
                let (height, scrolled) = laid.map_or((height, px(0.0)), |laid| (laid.height - px(2.0), laid.scrolled));
                popup.min_w(least).child(
                    OptionList::new((part, "options"), options.iter().cloned(), pick)
                        .chosen(value)
                        .detail_below(below)
                        .codes(codes)
                        .mono(mono)
                        .max_height(height)
                        .scrolled(scrolled)
                        .focus(list.focus_handle(cx)),
                )
            });
        if full {
            div().w_full().min_w_0().child(popover).into_any_element()
        } else {
            popover.into_any_element()
        }
    }
}

/// A [`Select`] in a field, with its label, help and issues around it. It is as wide as the field.
#[derive(IntoElement)]
pub struct SelectField {
    field: Field,
    select: Select,
}

impl Fielded for SelectField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl SelectField {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = impl Into<SelectOption>>,
    ) -> Self {
        let (id, label) = (id.into(), label.into());
        Self {
            select: Select::new((id.clone(), "select"), label.clone(), options).full(),
            field: Field::new(id, label),
        }
    }

    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.select = self.select.value(value);
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.select = self.select.placeholder(words);
        self
    }

    pub fn detail_below(mut self) -> Self {
        self.select = self.select.detail_below();
        self
    }

    pub fn chosen_detail(mut self) -> Self {
        self.select = self.select.chosen_detail();
        self
    }

    pub fn codes(mut self) -> Self {
        self.select = self.select.codes();
        self
    }

    pub fn mono(mut self) -> Self {
        self.select = self.select.mono();
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.select = self.select.read_only(read_only);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.select = self.select.default_open(open);
        self
    }

    /// The same as [`Select::open`].
    pub fn open(mut self, open: bool) -> Self {
        self.select = self.select.open(open);
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.select = self.select.on_open_change(change);
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = self.select.on_change(change);
        self
    }

    /// The focus handle, for a part that moves the focus here, as the issue count of a form does.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.select.focus = Some(handle);
        self
    }

    /// The same as [`Select::search`].
    pub fn search(
        mut self,
        source: SearchSource<SelectOption>,
        change: impl Fn(&SelectOption, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.select = self.select.search(source, change);
        self
    }

    /// The same as [`Select::on_create`].
    pub fn on_create(
        mut self,
        make: impl Fn(&SharedString, &mut App) -> Task<gpui::Result<SelectOption>> + 'static,
    ) -> Self {
        self.select = self.select.on_create(make);
        self
    }

    /// The same as [`Select::chosen`].
    pub fn chosen(mut self, option: impl Into<Option<SelectOption>>) -> Self {
        self.select = self.select.chosen(option);
        self
    }
}

impl RenderOnce for SelectField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { field, select } = self;
        let own = select.focus.clone();
        let focus = own.unwrap_or_else(|| focus((field.id.clone(), "control"), window, cx).handle);
        let control = div().relative().w_full().child(select.held_by(&field, focus.clone()));
        field.frame(control, Some(focus), window, cx)
    }
}
