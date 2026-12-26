//! Segmented (sokkel-design `parts/segmented`): a choice from a small fixed set, with every option visible.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, Div, ElementId, Hsla, Pixels, Role, SharedString, Window, canvas, div, prelude::*, px,
    quad,
};

use super::entry::Change;
use crate::{
    Icon, IssueTone, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, dot, focus, focus_outline, probe, ring, row,
    tokens,
};

/// The look of a segmented control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentedVariant {
    /// A recessed track, with the chosen option raised on it.
    #[default]
    Track,
    /// No frame, with the chosen option on an accent tint.
    Tint,
    /// A group with a border and dividers, with the chosen option on a neutral light tint.
    Outline,
    /// A group with a border, with the chosen option filled in the accent color.
    Solid,
}

impl SegmentedVariant {
    fn key(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Tint => "tint",
            Self::Outline => "outline",
            Self::Solid => "solid",
        }
    }
}

/// One option: its value and its label.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub value: SharedString,
    pub label: SharedString,
    pub disabled: bool,
    pub hint: Option<SharedString>,
    pub count: Option<usize>,
    pub dot: Option<Hsla>,
    pub icon: Option<Icon>,
    /// Shows only its icon or its dot, without the label.
    pub icon_only: bool,
}

impl Segment {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
            hint: None,
            count: None,
            dot: None,
            icon: None,
            icon_only: false,
        }
    }

    /// Only an icon, with its label in a tooltip.
    pub fn icon_alone(value: impl Into<SharedString>, icon: Icon, label: impl Into<SharedString>) -> Self {
        Self {
            icon: Some(icon),
            icon_only: true,
            ..Self::new(value, label)
        }
    }

    /// Only a color, with its label in a tooltip.
    pub fn dot_alone(value: impl Into<SharedString>, color: Hsla, label: impl Into<SharedString>) -> Self {
        Self {
            dot: Some(color),
            icon_only: true,
            ..Self::new(value, label)
        }
    }

    /// Shows the option, but the user cannot choose it. The option can still get the focus, so its hint can tell why.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A tooltip on hover and focus.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The number of things in the option, after its label.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// A dot before the label, in the color of the state that the option filters by.
    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot = Some(color);
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }
}

/// An option whose value is its label.
impl<S: Into<SharedString>> From<S> for Segment {
    fn from(label: S) -> Self {
        let label = label.into();
        Self::new(label.clone(), label)
    }
}

#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    label: SharedString,
    options: Rc<Vec<Segment>>,
    value: Option<SharedString>,
    variant: SegmentedVariant,
    field: bool,
    content: bool,
    fill: bool,
    disabled: bool,
    tone: Option<IssueTone>,
    change: Option<Change<SharedString>>,
}

impl Segmented {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = impl Into<Segment>>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options: Rc::new(options.into_iter().map(Into::into).collect()),
            value: None,
            variant: SegmentedVariant::default(),
            field: false,
            content: false,
            fill: false,
            disabled: false,
            tone: None,
            change: None,
        }
    }

    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.value = value.into();
        self
    }

    pub fn variant(mut self, variant: SegmentedVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Makes the control as high as a form field, to put it beside one. On a phone, it is a grid with two columns.
    /// Without it, the control has the size for a toolbar or a settings row.
    pub fn field_size(mut self) -> Self {
        self.field = true;
        self
    }

    /// Makes each option as wide as its own label, for labels of very different lengths.
    pub fn content_width(mut self) -> Self {
        self.content = true;
        self
    }

    /// Makes the control as wide as its container.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Gives the edge the color of an issue with the value.
    pub fn tone(mut self, tone: Option<IssueTone>) -> Self {
        self.tone = tone;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// An option's dot, icon, label and count.
fn face(option: &Segment, count: Option<Hsla>, t: &Tokens) -> Div {
    let icon = option.icon.map(|icon| icon.size(px(14.0)));
    if option.icon_only {
        let mark = row().min_w(px(14.0)).justify_center();
        return mark
            .children(option.dot.map(|color| dot(px(10.0), color)))
            .children(icon);
    }
    row()
        .justify_center()
        .gap(px(6.0))
        .whitespace_nowrap()
        .children(option.dot.map(|color| dot(px(6.0), color)))
        .children(icon)
        .child(option.label.clone())
        .children(option.count.map(|many| {
            div()
                .font_family(t.mono(400.0))
                .tabular()
                .opacity(0.7)
                .when_some(count, |c, ink| c.text_color(ink))
                .child(many.to_string())
        }))
}

/// The focus ring of the option standing at `at`, painted over its neighbors and the frame's edge.
fn focus_over(at: Rc<Cell<Option<Bounds<Pixels>>>>, radius: Pixels, t: &Tokens) -> impl IntoElement + use<> {
    let outline = focus_outline(t);
    let out = outline.width + px(1.0);
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            if let Some(bounds) = at.get() {
                let clear = gpui::transparent_black();
                let style = BorderStyle::Solid;
                window.paint_quad(quad(
                    bounds.dilate(out),
                    radius + out,
                    clear,
                    outline.width,
                    outline.color,
                    style,
                ));
            }
        },
    )
    .absolute()
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (variant, field) = (self.variant, self.field);
        let paint = |state: &str| t.paint(&format!("segmented.{}.{state}.container", variant.key()));
        let grid = field && t.phone;
        let control = t.radius("control");
        // what the frame's edge and inset take from the control's height
        let (edge, inset) = match variant {
            SegmentedVariant::Track => (px(1.0), px(1.0)),
            SegmentedVariant::Tint => (px(0.0), px(0.0)),
            SegmentedVariant::Outline | SegmentedVariant::Solid => (px(1.0), px(0.0)),
        };
        let finger = t.length("spacing-finger");
        let small = t.density("control-sm");
        let height = match (t.phone, field) {
            (true, _) => finger,
            (false, true) => small.max(t.density("control") - (edge + inset) * 2.0),
            (false, false) => small - (edge + inset) * 2.0,
        };
        let radius = match variant {
            SegmentedVariant::Track => t.radius("mini"),
            SegmentedVariant::Tint => control,
            SegmentedVariant::Outline | SegmentedVariant::Solid => px(0.0),
        };
        let joined = matches!(variant, SegmentedVariant::Outline | SegmentedVariant::Solid);
        let count = self.options.len();
        let role = if field { TextRole::Body } else { TextRole::Xs };
        let pad = px(if field { 12.0 } else { 10.0 });

        let at = Rc::new(Cell::new(None));
        let mut cells = Vec::with_capacity(count);
        for (i, option) in self.options.iter().enumerate() {
            let chosen = self.value.as_ref() == Some(&option.value);
            let off = option.disabled;
            let state = match (chosen, off) {
                (true, _) => "chosen",
                (_, true) => "off",
                _ => "rest",
            };
            let look = paint(state);
            let hover = paint("hover");
            let counted = |state: &str| t.paint(&format!("segmented.{}.{state}.count", variant.key())).ink;
            let own = focus((self.id.clone(), option.value.clone()), window, cx);
            let inner = control - edge;
            let (first, last) = (i == 0, i + 1 == count);
            let corners = |cell: Div| {
                if !joined || grid {
                    return cell.rounded(radius);
                }
                cell.when(first, |c| c.rounded_l(inner))
                    .when(last, |c| c.rounded_r(inner))
            };
            // every option's words lie in the one cell, so each is as wide as the widest
            let words = if self.content || option.icon_only {
                div().child(face(option, counted(state), &t))
            } else {
                div()
                    .grid()
                    .children(self.options.iter().filter(|other| !other.icon_only).map(|other| {
                        let own = other.value == option.value;
                        face(other, counted(state), &t)
                            .col_start(1)
                            .row_start(1)
                            .when(!own, |f| f.invisible())
                    }))
            };
            let words = if chosen {
                words.weight(&t, Weight::Medium)
            } else {
                words
            };
            let press = self.change.clone().filter(|_| !off && !self.disabled);
            let value = option.value.clone();
            let cell = corners(row())
                .id((self.id.clone(), option.value.clone()))
                .role(Role::Button)
                .aria_label(option.label.clone())
                .aria_toggled(chosen.into())
                .relative()
                .justify_center()
                .min_h(height)
                .text_role(&t, role)
                .map(|c| match (option.icon_only, grid, self.content) {
                    (true, ..) => c.flex_none().px(px(6.0)).when(t.phone, |c| c.min_w(finger)),
                    (_, true, _) => c.px(pad).when(last && count % 2 == 1, |c| c.col_span_full()),
                    _ => c.flex_auto().px(pad),
                })
                .when(joined && !first && !grid && variant == SegmentedVariant::Outline, |c| {
                    c.border_l_1().border_color(t.color("border-strong"))
                })
                .paint(look)
                .when(chosen && variant == SegmentedVariant::Track && !t.dark, |c| {
                    c.elevation(&t, "node")
                })
                .when_some(look.ring_outline(), |c, line| c.child(ring(line, radius, px(0.0))))
                .when(!self.disabled, |c| c.track_focus(&own.handle.clone().tab_stop(true)))
                .map(|c| {
                    if off || self.disabled {
                        c.cursor_not_allowed()
                    } else {
                        c.cursor_pointer()
                    }
                })
                .when(!chosen && !off && !self.disabled, |c| c.hover(|c| c.paint(hover)))
                .when_some(press, |c, press| {
                    c.on_click(move |_, window, cx| press(&value, window, cx))
                })
                .child(words)
                .when(own.visible, |c| {
                    let at = at.clone();
                    let mark = canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {});
                    c.child(mark.absolute().inset_0())
                })
                .child(probe(option.label.clone()));
            let hint = option
                .hint
                .clone()
                .or_else(|| option.icon_only.then(|| option.label.clone()));
            let cell = match hint {
                Some(hint) => Tooltip::new(hint)
                    .on((self.id.clone(), format!("hint-{i}")), own.visible, cell, window, cx)
                    .into_any_element(),
                None => cell.into_any_element(),
            };
            cells.push(cell);
        }

        let frame = t.paint(if self.disabled {
            "segmented.base.disabled.frame"
        } else {
            "segmented.base.rest.frame"
        });
        let line = match (self.tone, variant) {
            (Some(IssueTone::Critical), _) => Some(t.color_at("critical", 0.8)),
            (Some(IssueTone::Warning), _) => Some(t.color_at("warning", 0.8)),
            (None, SegmentedVariant::Track) => frame.edge,
            (None, SegmentedVariant::Outline) => Some(t.color("border-strong")),
            (None, _) => Some(t.color("border")),
        };
        let full = self.fill || grid;
        let group = div()
            .id(self.id.clone())
            .role(Role::Group)
            .aria_label(self.label.clone())
            .max_w_full()
            .map(|g| {
                if grid {
                    g.grid().grid_cols(2)
                } else {
                    g.flex().flex_wrap()
                }
            })
            .when(full, |g| g.w_full())
            .when(variant == SegmentedVariant::Tint, |g| g.gap(px(2.0)))
            .when(edge > px(0.0), |g| g.rounded(control).border(edge).p(inset))
            .when_some(line.filter(|_| edge > px(0.0)), |g, line| g.border_color(line))
            .when_some(
                frame.ground.filter(|_| variant == SegmentedVariant::Track),
                |g, ground| g.bg(ground),
            )
            .when(self.disabled, |g| g.opacity(t.number("disabled-opacity")))
            .children(cells);
        // a row of its own keeps the group from being stretched by the column it stands in
        div()
            .flex()
            .min_w_0()
            .map(|o| if full { o.w_full() } else { o.max_w_full() })
            .child(group)
            .child(focus_over(at, radius, &t))
    }
}
