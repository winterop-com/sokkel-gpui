//! Variables bar (sokkel-design `parts/variables-bar`): the filters for all panels of a dashboard,
//! as dropdowns and switches with labels. The controls of the page are at its end.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, IntoElement, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Align, OptionList, PaintExt, Place, Popover, SelectOption, Side, Switch, TextExt, TextRole, Tokens, Weight, icons,
    popover_state, popup_surface, ring, row, tokens,
};

type Picks = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
type Turns = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

enum Kind {
    Select {
        options: Vec<SelectOption>,
        value: SharedString,
        change: Picks,
    },
    Toggle {
        checked: bool,
        change: Turns,
    },
}

/// One filter of a dashboard.
pub struct Variable {
    id: SharedString,
    label: SharedString,
    kind: Kind,
}

impl Variable {
    /// A filter with one choice from a list.
    pub fn select(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = impl Into<SelectOption>>,
        value: impl Into<SharedString>,
        change: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: Kind::Select {
                options: options.into_iter().map(Into::into).collect(),
                value: value.into(),
                change: Rc::new(change),
            },
        }
    }

    pub fn toggle(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        checked: bool,
        change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: Kind::Toggle {
                checked,
                change: Rc::new(change),
            },
        }
    }

    fn draw(self, bar: &ElementId, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let paint = |state: &str, piece: &str| t.paint(&format!("variables-bar.base.{state}.{piece}"));
        let id = ElementId::from((bar.clone(), self.id));
        let radius = t.radius("control");
        let label = paint("rest", "label");
        let control = match self.kind {
            Kind::Toggle { checked, change } => row()
                .px(px(8.0))
                .child(
                    Switch::new(id, self.label.clone())
                        .small()
                        .checked(checked)
                        .on_change(move |on, window, cx| change(on, window, cx)),
                )
                .into_any_element(),
            Kind::Select { options, value, change } => {
                let chosen = options.iter().find(|option| option.value == value).cloned();
                let written = chosen.map_or_else(|| value.clone(), |option| option.label);
                let name = self.label.clone();
                let list = popover_state(id.clone(), window, cx);
                let (trigger, focus) = pressable((id.clone(), "trigger"), name, window, cx);
                let outline = paint("focus", "select").ring.filter(|_| focus.visible);
                let trigger = trigger
                    .role(Role::ComboBox)
                    .aria_value(written.clone())
                    .aria_expanded(list.is_open(cx))
                    .flex()
                    .items_center()
                    .h_full()
                    .min_w(px(96.0))
                    .pl(px(8.0))
                    .pr(px(6.0))
                    .gap(px(6.0))
                    .child(div().flex_1().min_w_0().truncate().child(written))
                    .child(
                        icons::CHEVRON_DOWN
                            .size(px(16.0))
                            .ink(t.paint("select.base.rest.chevron").ink),
                    )
                    .when_some(outline, |el, (color, width)| {
                        // inside the chip, whose own corners it takes at the end
                        let outline = sokkel_gpui::Outline {
                            color,
                            width,
                            offset: -width,
                        };
                        el.child(ring(outline, px(0.0), px(0.0)).rounded_r(radius))
                    });
                let place = Place::new(Side::Bottom, Align::Start);
                Popover::new(id.clone())
                    .held_by(&list)
                    .place(place)
                    .trigger(move |list, _, _| {
                        let keys = list.clone();
                        div().h_full().child(trigger.on_click(list.toggles())).on_key_down(
                            move |event: &gpui::KeyDownEvent, window, cx| {
                                if !keys.is_open(cx) && matches!(event.keystroke.key.as_str(), "down" | "up") {
                                    cx.stop_propagation();
                                    keys.show(window, cx);
                                }
                            },
                        )
                    })
                    .content(move |list, room, window, cx| {
                        let shut = list.clone();
                        popup_surface(&tokens(window, cx))
                            .min_w(room.trigger.size.width.max(px(144.0)))
                            .max_w(room.window.width - px(32.0))
                            .child(
                                OptionList::new((id, "options"), options, move |value, window, cx| {
                                    shut.hide(window, cx);
                                    change(value, window, cx);
                                })
                                .chosen([value])
                                .small()
                                .max_height(room.height(&place).min(px(384.0)))
                                .focus(list.focus_handle(cx)),
                            )
                    })
                    .into_any_element()
            }
        };
        row()
            .flex_none()
            .max_w_full()
            .h(t.target(t.density("control-sm")))
            .items_stretch()
            .border_1()
            .rounded(radius)
            .paint(paint("rest", "variable"))
            .child(
                row()
                    .flex_none()
                    .px(px(8.0))
                    .rounded_l(radius - px(1.0))
                    .border_r_1()
                    .weight(t, Weight::Medium)
                    .paint(label)
                    .when_some(label.rule, |el, rule| el.border_color(rule))
                    .child(self.label),
            )
            .child(control)
            .into_any_element()
    }
}

/// The bar at the top of a dashboard: its variables, then the controls at its end. The controls are
/// on their own line when they do not fit.
#[derive(IntoElement)]
pub struct VariablesBar {
    id: ElementId,
    variables: Vec<Variable>,
    end: Vec<AnyElement>,
}

impl VariablesBar {
    pub fn new(id: impl Into<ElementId>, variables: impl IntoIterator<Item = Variable>) -> Self {
        Self {
            id: id.into(),
            variables: variables.into_iter().collect(),
            end: Vec::new(),
        }
    }

    /// A control at the end of the bar, such as the time range.
    pub fn end(mut self, control: impl IntoElement) -> Self {
        self.end.push(control.into_any_element());
        self
    }
}

impl RenderOnce for VariablesBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let Self { id, variables, end } = self;
        let variables: Vec<_> = variables
            .into_iter()
            .map(|variable| variable.draw(&id, &t, window, cx))
            .collect();
        row()
            .id(id)
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(6.0))
            .text_role(&t, TextRole::Help)
            .children(variables)
            .when(!end.is_empty(), |el| {
                el.child(row().ml_auto().flex_wrap().gap(px(6.0)).children(end))
            })
    }
}
