//! The frame of every field (sokkel-design `parts/text-field`): the label row, the description, the control with its
//! issue mark, and the help. A mark shows a problem, never a new line below the field. Thus a form never changes its
//! height.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, Hsla, Pixels, Role, SharedString, Window, div,
    prelude::*, px,
};

use super::columns::lined_up;
use crate::{
    Align, Button, ControlSize, PaintExt, Place, Popover, Scrub, Side, TextExt, TextRole, Tokens, Tooltip, Weight, col,
    focus, focus_outline, icons, popup_surface, probe, ring, row, spinner, tokens, word,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum IssueTone {
    /// Permitted, but the user must look at it.
    Warning,
    /// Refused. It prevents the submit.
    #[default]
    Critical,
}

impl IssueTone {
    pub(crate) fn icon(self) -> crate::Icon {
        match self {
            Self::Critical => icons::CIRCLE_ALERT,
            Self::Warning => icons::TRIANGLE_ALERT,
        }
    }
}

type Act = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One problem with a value, and its correction.
#[derive(Clone)]
pub struct Issue {
    pub tone: IssueTone,
    pub text: SharedString,
    pub detail: Option<SharedString>,
    pub actions: Vec<(SharedString, Act)>,
}

impl Issue {
    pub fn critical(text: impl Into<SharedString>) -> Self {
        Self {
            tone: IssueTone::Critical,
            text: text.into(),
            detail: None,
            actions: Vec::new(),
        }
    }

    pub fn warning(text: impl Into<SharedString>) -> Self {
        Self {
            tone: IssueTone::Warning,
            ..Self::critical(text)
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        act: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.actions.push((label.into(), Rc::new(act)));
        self
    }
}

impl<S: Into<SharedString>> From<S> for Issue {
    fn from(text: S) -> Self {
        Self::critical(text)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequiredMark {
    #[default]
    Star,
    Word,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IssuePlacement {
    /// A mark at the end of the control, which opens the issues.
    #[default]
    Mark,
    /// One line for each issue below the control, for a narrow place without space for the mark.
    Below,
    /// Only the edge of the control, in the tone of the worst issue. The content around the field must show the issues.
    Edge,
}

type Turn = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// What stands after a field's label and hint: words, or a part the app draws.
#[derive(Clone)]
pub(crate) enum Note {
    Words(SharedString),
    Part(Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>),
}

/// The settings of every field. A field part contains one and implements [`Fielded`], which gives it the builder
/// methods.
#[derive(Clone)]
pub struct Field {
    pub(crate) id: ElementId,
    pub(crate) label: SharedString,
    pub(crate) hide_label: bool,
    pub(crate) hint: Option<SharedString>,
    pub(crate) key_hint: bool,
    pub(crate) mono_label: bool,
    pub(crate) note: Option<Note>,
    pub(crate) description: Option<SharedString>,
    pub(crate) help: Option<SharedString>,
    pub(crate) fallback: Option<SharedString>,
    pub(crate) required: bool,
    pub(crate) required_mark: RequiredMark,
    pub(crate) issues: Vec<Issue>,
    pub(crate) issue_open: Option<bool>,
    pub(crate) issue_change: Option<Turn>,
    /// The mark stands by the first line of a control of many.
    pub(crate) mark_first: bool,
    pub(crate) issue_placement: IssuePlacement,
    pub(crate) disabled: bool,
    pub(crate) reason: Option<SharedString>,
    pub(crate) busy: bool,
    /// A drag on the label that changes the value.
    pub(crate) scrub: Option<Scrub>,
}

impl Field {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            hide_label: false,
            hint: None,
            key_hint: false,
            mono_label: false,
            note: None,
            description: None,
            help: None,
            fallback: None,
            required: false,
            required_mark: RequiredMark::default(),
            issues: Vec::new(),
            issue_open: None,
            issue_change: None,
            mark_first: false,
            issue_placement: IssuePlacement::default(),
            disabled: false,
            reason: None,
            busy: false,
            scrub: None,
        }
    }

    /// Whether the user cannot use the field now, for any reason.
    pub fn shut(&self) -> bool {
        self.disabled || self.reason.is_some()
    }

    pub fn tone(&self) -> Option<IssueTone> {
        self.issues.iter().map(|issue| issue.tone).max()
    }

    /// The state for the paint of the control, as in `text-field.base.<state>.control`.
    pub fn state(&self, focused: bool) -> &'static str {
        match (self.shut(), self.tone(), focused) {
            (true, ..) => "disabled",
            (_, Some(IssueTone::Critical), true) => "invalid+focus",
            (_, Some(IssueTone::Critical), false) => "invalid",
            (_, Some(IssueTone::Warning), true) => "warning+focus",
            (_, Some(IssueTone::Warning), false) => "warning",
            (_, None, true) => "focus",
            (_, None, false) => "rest",
        }
    }

    /// The name of the control for a screen reader: the label, and that the field is required, which the star alone
    /// does not tell.
    pub fn said(&self, cx: &App) -> SharedString {
        match self.required {
            true => format!("{}, {}", self.label, word(cx, "field.required")).into(),
            false => self.label.clone(),
        }
    }

    fn marks(&self) -> bool {
        !self.issues.is_empty() && self.issue_placement == IssuePlacement::Mark
    }

    /// The padding at the end of the control. It is larger while the issue mark or the spinner is there.
    pub fn end_pad(&self, pad: Pixels) -> Pixels {
        match (self.marks(), self.busy) {
            (true, true) => px(64.0),
            (true, false) | (false, true) => px(36.0),
            _ => pad,
        }
    }

    /// The painted box around a value, one control high. It has the background, edge, corner and ring for the state of
    /// the field. The ring shows on any focus, as for an input in a browser.
    pub fn control(&self, focused: bool, t: &Tokens) -> Div {
        let paint = t.paint(&format!("text-field.base.{}.control", self.state(focused)));
        let radius = t.radius("control");
        row()
            .relative()
            .w_full()
            .min_w_0()
            .h(t.target(t.density("control")))
            .pl(px(10.0))
            .pr(self.end_pad(px(10.0)))
            .border_1()
            .rounded(radius)
            .text_spec(t, t.typed(TextRole::Body))
            .paint(paint)
            .when_some(paint.ring, |c, (color, width)| c.child(halo(color, width, radius)))
    }

    /// The full field around `control`, which must be `relative()`, because the mark goes at its end. A press on the
    /// label moves the focus to `focus`.
    pub fn frame(self, control: Div, focus: Option<FocusHandle>, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let shut = self.shut();
        let faded = |ink: Hsla| {
            if shut {
                ink.opacity(t.number("disabled-opacity"))
            } else {
                ink
            }
        };
        let ink = |key: &str| {
            faded(
                t.paint(&format!("text-field.base.rest.{key}"))
                    .ink
                    .unwrap_or(t.color("foreground")),
            )
        };

        let label = row()
            .flex_wrap()
            .gap_x(px(8.0))
            .gap_y(px(2.0))
            .child(
                row()
                    .id((self.id.clone(), "label"))
                    .min_w_0()
                    .items_start()
                    .gap(px(2.0))
                    .map(|l| {
                        if self.mono_label {
                            l.code_role(&t, TextRole::Label)
                        } else {
                            l.text_role(&t, TextRole::Label)
                        }
                    })
                    .text_color(ink("label"))
                    .child(div().min_w_0().child(self.label.clone()))
                    .when(self.required && self.required_mark == RequiredMark::Star, |l| {
                        l.child(div().text_color(ink("requiredStar")).child("*"))
                    })
                    .map(|l| match (self.scrub.clone(), focus) {
                        _ if shut => l,
                        (Some(scrub), focus) => scrub.on((self.id.clone(), "label"), l, focus, window, cx),
                        (None, Some(focus)) => l.on_click(move |_, window, cx| window.focus(&focus, cx)),
                        _ => l,
                    }),
            )
            .when(self.required && self.required_mark == RequiredMark::Word, |l| {
                l.child(
                    div()
                        .text_role(&t, TextRole::Help)
                        .text_color(ink("requiredWord"))
                        .child(word(cx, "field.required")),
                )
            })
            .children(self.hint.clone().map(|hint| {
                // a long hint goes below the label, and wraps there
                div()
                    .min_w_0()
                    .map(|h| {
                        if self.key_hint {
                            h.code_role(&t, TextRole::Help)
                        } else {
                            h.text_role(&t, TextRole::Help)
                        }
                    })
                    .text_color(ink("hint"))
                    .child(hint)
            }))
            .children(self.note.clone().map(|note| {
                match note {
                    Note::Words(words) => div()
                        .min_w_0()
                        .text_role(&t, TextRole::Help)
                        .text_color(ink("hint"))
                        .child(words)
                        .into_any_element(),
                    Note::Part(draw) => draw(window, cx),
                }
            }));

        let control = self.marked(control, &t);

        let line =
            |key: &str, words: SharedString| div().text_role(&t, TextRole::Help).text_color(ink(key)).child(words);
        let below = self
            .issues
            .iter()
            .enumerate()
            .filter(|_| self.issue_placement == IssuePlacement::Below)
            .map(|(i, issue)| {
                let key = if issue.tone == IssueTone::Critical {
                    "rest"
                } else {
                    "warning"
                };
                let ink = t.paint(&format!("text-field.base.{key}.issueLine")).ink;
                let ink = faded(ink.unwrap_or(t.color("foreground")));
                row()
                    .items_start()
                    .gap(px(6.0))
                    .text_role(&t, TextRole::Help)
                    .child(
                        row()
                            .h(px(t.role(TextRole::Help).line_height))
                            .child(issue.tone.icon().size(px(14.0)).ink(ink)),
                    )
                    .child(
                        col()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .relative()
                                    .text_color(ink)
                                    .child(issue.text.clone())
                                    .child(probe(issue.text.clone())),
                            )
                            .children(issue.detail.clone().map(|words| line("help", words)))
                            .when(!issue.actions.is_empty(), |c| {
                                c.child(row().flex_wrap().gap_x(px(12.0)).gap_y(px(4.0)).children(
                                    issue.actions.iter().cloned().enumerate().map(|(a, (label, act))| {
                                        let own = crate::focus((self.id.clone(), format!("act-{i}-{a}")), window, cx);
                                        div()
                                            .id((self.id.clone(), format!("act-{i}-{a}")))
                                            .role(Role::Button)
                                            .aria_label(label.clone())
                                            .track_focus(&own.handle.clone().tab_stop(true))
                                            .relative()
                                            .cursor_pointer()
                                            .text_color(t.color("foreground"))
                                            .underline()
                                            .text_decoration_color(t.color("border-strong"))
                                            .hover(|l| l.underline().text_decoration_color(t.color("foreground")))
                                            .on_click(move |event, window, cx| act(event, window, cx))
                                            .child(label.clone())
                                            .when(own.visible, |l| {
                                                l.child(ring(focus_outline(&t), t.radius("sm"), px(0.0)))
                                            })
                                            .child(probe(label))
                                    }),
                                ))
                            }),
                    )
            });
        let below = below.collect::<Vec<_>>();
        let helps = self.help.is_some() || self.fallback.is_some();
        let label = (!self.hide_label).then_some(label);
        let description = self.description.clone().map(|words| line("description", words));
        let (head, control) = lined_up(label, description, control, cx);
        col()
            .w_full()
            .min_w_0()
            .gap(px(6.0))
            .children(head)
            .child(control)
            .children(below)
            .when(helps, |f| {
                f.child(
                    col()
                        .gap(px(2.0))
                        .children(self.help.clone().map(|words| line("help", words)))
                        .children(self.fallback.clone().map(|words| line("fallback", words))),
                )
            })
    }

    /// `control`, which must be `relative()`, with the spinner and the issue mark in its end: all of
    /// the field that a bare one draws.
    pub(crate) fn marked(&self, control: Div, t: &Tokens) -> Div {
        let marks = self.marks();
        let square = t.density("control-sm");
        let end = |place: usize| px(4.0) + square * place as f32;
        let busy = self.busy.then(|| {
            let ink = t.paint("text-field.base.rest.spinner").ink;
            let ink = ink.unwrap_or(t.color("foreground"));
            let faded = if self.shut() { t.number("disabled-opacity") } else { 1.0 };
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(end(marks as usize))
                .w(square)
                .flex()
                .items_center()
                .justify_center()
                .text_color(ink.opacity(faded))
                .child(spinner((self.id.clone(), "busy"), px(14.0)))
        });
        let mark = marks.then(|| {
            row()
                .absolute()
                .map(|m| match self.mark_first {
                    true => m.top(px(3.0)),
                    false => m.top_0().bottom_0(),
                })
                .right(end(0))
                .child(self.mark(square, t))
        });
        control.children(busy).children(mark)
    }

    /// The issue mark: a square in the worst issue's ink that opens them all.
    pub(crate) fn mark(&self, square: Pixels, t: &Tokens) -> impl IntoElement + use<> {
        let held = (self.issue_open, self.issue_change.clone());
        mark(self.id.clone(), self.issues.clone(), (square, px(16.0)), held, t)
    }

    /// Shows the reason of a disabled field in a tooltip on the full field.
    pub fn explain(&self, field: Div, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
        explain((&self.id, &self.label), self.reason.clone(), field, window, cx)
    }
}

/// `part` as it is, or with the `reason` it is shut for: a tooltip over the whole of it, and a tab
/// stop where the keyboard reads it.
pub(crate) fn explain(
    (id, label): (&ElementId, &SharedString),
    reason: Option<SharedString>,
    part: Div,
    window: &mut Window,
    cx: &mut App,
) -> gpui::AnyElement {
    let Some(reason) = reason else {
        return part.into_any_element();
    };
    let focus = focus((id.clone(), "reason"), window, cx);
    let part = part
        .id((id.clone(), "field"))
        .role(Role::Group)
        .aria_label(label.clone())
        .aria_description(reason.clone())
        .track_focus(&focus.handle.tab_stop(true));
    Tooltip::new(reason)
        .tap()
        .on((id.clone(), "why"), focus.visible, part, window, cx)
        .into_any_element()
}

/// The mark for the issues of a thing that is not a field, such as a node of a graph. The mark is `square` across, with
/// an icon of the size `glyph`. A press on it lists `issues`.
pub fn issue_mark<I: Into<ElementId>>(
    id: I,
    issues: Vec<Issue>,
    (square, glyph): (Pixels, Pixels),
    t: &Tokens,
) -> impl IntoElement + use<I> {
    mark(id.into(), issues, (square, glyph), (None, None), t)
}

/// Every issue in a line, each led by how bad it is, which the icon's color says to the eye.
fn said_issues(issues: &[Issue], cx: &App) -> SharedString {
    let said = issues.iter().map(|issue| {
        let tone = match issue.tone {
            IssueTone::Critical => word(cx, "issue.issueCritical"),
            IssueTone::Warning => word(cx, "issue.issueWarning"),
        };
        format!("{tone}{}", issue.text)
    });
    said.collect::<Vec<_>>().join(", ").into()
}

fn mark(
    id: ElementId,
    issues: Vec<Issue>,
    (square, glyph): (Pixels, Pixels),
    (open, change): (Option<bool>, Option<Turn>),
    t: &Tokens,
) -> impl IntoElement + use<> {
    let tone = issues.iter().map(|issue| issue.tone).max().unwrap_or_default();
    let paint = |state: &str| t.paint(&format!("text-field.base.{state}.issueMark"));
    let ink = if tone == IssueTone::Critical {
        paint("rest")
    } else {
        paint("warning")
    }
    .ink;
    let (hover, open_paint) = (paint("hover").ground, paint("issueOpen").ground);
    let outline = paint("focus").outline;
    let radius = ControlSize::Sm.radius(t);
    let told = issues.clone();
    // a test finds the mark by the issues' own words
    let texts: SharedString = issues
        .iter()
        .map(|issue| issue.text.as_ref())
        .collect::<Vec<_>>()
        .join(", ")
        .into();
    let press = ElementId::from((id.clone(), "mark"));
    Popover::new((id, "issues"))
        .place(Place::new(Side::Bottom, Align::End).gap(px(6.0)))
        .map(|p| match (open, change) {
            (Some(open), Some(change)) => p
                .open(open)
                .on_open_change(move |open, window, cx| change(open, window, cx)),
            (Some(open), None) => p.default_open(open).keeps_focus(),
            _ => p,
        })
        .trigger(move |handle, window, cx| {
            let focus = focus(press.clone(), window, cx);
            let open = handle.is_open(cx);
            let name = said_issues(&told, cx);
            div()
                .id(press)
                .role(Role::Button)
                .aria_label(name)
                .aria_expanded(open)
                .track_focus(&focus.handle.clone().tab_stop(true))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .square(square)
                .rounded(radius)
                .cursor_pointer()
                .when_some(ink, |m, ink| m.text_color(ink))
                .when_some(open_paint.filter(|_| open), |m, ground| m.bg(ground))
                .when_some(hover, |m, ground| m.hover(|m| m.bg(ground)))
                .on_click(handle.toggles())
                .child(tone.icon().size(glyph))
                .when_some(outline.filter(|_| focus.visible), |m, outline| {
                    m.child(ring(outline, radius, px(0.0)))
                })
                .child(probe(texts))
        })
        .content(move |handle, room, window, cx| {
            let t = tokens(window, cx);
            let width = px(320.0).min(room.window.width - px(32.0));
            popup_surface(&t)
                .w(width)
                .p(px(12.0))
                .gap(px(12.0))
                .children(issues.into_iter().enumerate().map(|(i, issue)| {
                    let tone = if issue.tone == IssueTone::Critical {
                        "critical-ink"
                    } else {
                        "warning-ink"
                    };
                    row()
                        .items_start()
                        .gap(px(8.0))
                        .child(
                            row()
                                .h(px(t.role(TextRole::Body).line_height))
                                .child(issue.tone.icon().size(px(16.0)).ink(t.color(tone))),
                        )
                        .child(
                            col()
                                .min_w_0()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_role(&t, TextRole::Body)
                                        .weight(&t, Weight::Medium)
                                        .child(issue.text),
                                )
                                .children(issue.detail.map(|detail| {
                                    div()
                                        .text_role(&t, TextRole::Help)
                                        .text_color(t.color("muted-foreground"))
                                        .child(detail)
                                }))
                                .when(!issue.actions.is_empty(), |c| {
                                    c.child(row().flex_wrap().gap(px(8.0)).pt(px(4.0)).children(
                                        issue.actions.into_iter().enumerate().map(|(a, (label, act))| {
                                            let handle = handle.clone();
                                            Button::new(("act", i * 100 + a), label)
                                                .outline()
                                                .size(ControlSize::Xs)
                                                .on_click(move |event, window, cx| {
                                                    handle.hide(window, cx);
                                                    act(event, window, cx);
                                                })
                                        }),
                                    ))
                                }),
                        )
                }))
        })
}

/// A ring drawn right outside a box with a one-pixel edge, as CSS's `ring-1` is.
pub(crate) fn halo(color: Hsla, width: Pixels, radius: Pixels) -> Div {
    div()
        .absolute()
        .inset(-(width + px(1.0)))
        .rounded(radius + width)
        .border(width)
        .border_color(color)
}

/// A field around a control that has no field of its own (sokkel-ui's `Field`), such as a [`crate::Segmented`]. It has
/// the label, the hint, the words and the issues, with the control that the app made.
#[derive(IntoElement)]
pub struct ControlField {
    field: Field,
    control: gpui::AnyElement,
}

impl ControlField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            field: Field::new(id, label),
            control: control.into_any_element(),
        }
    }
}

impl Fielded for ControlField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl RenderOnce for ControlField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let control = div().relative().w_full().child(self.control);
        self.field.frame(control, None, window, cx)
    }
}

/// The builder methods of every field part.
pub trait Fielded: Sized {
    fn field_mut(&mut self) -> &mut Field;

    /// Hides the label, for a field in a toolbar or a table. The label is still the name of the field.
    fn hide_label(mut self) -> Self {
        self.field_mut().hide_label = true;
        self
    }

    /// A hint beside the label: a unit, a format or a default. If there is no space for it there, it goes below the
    /// label and wraps.
    fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.field_mut().hint = Some(hint.into());
        self
    }

    /// The hint is the key of a setting, in the code face.
    fn key_hint(mut self, key: impl Into<SharedString>) -> Self {
        self.field_mut().hint = Some(key.into());
        self.field_mut().key_hint = true;
        self
    }

    /// A note after the label and its hint, about the field itself, such as "Set by the server".
    fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.field_mut().note = Some(Note::Words(words.into()));
        self
    }

    /// A note that the app draws: a badge, or a link to the docs.
    fn note_ui<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.field_mut().note = Some(Note::Part(Rc::new(move |window, cx| {
            draw(window, cx).into_any_element()
        })));
        self
    }

    fn mono_label(mut self) -> Self {
        self.field_mut().mono_label = true;
        self
    }

    /// Text between the label and the control: what the field asks for.
    fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.field_mut().description = Some(words.into());
        self
    }

    /// Text below the control: what a correct answer looks like.
    fn help(mut self, words: impl Into<SharedString>) -> Self {
        self.field_mut().help = Some(words.into());
        self
    }

    /// Text below the help: the value that applies if the field is empty.
    fn fallback(mut self, words: impl Into<SharedString>) -> Self {
        self.field_mut().fallback = Some(words.into());
        self
    }

    fn required(mut self, required: bool) -> Self {
        self.field_mut().required = required;
        self
    }

    fn required_mark(mut self, mark: RequiredMark) -> Self {
        self.field_mut().required_mark = mark;
        self
    }

    /// One critical issue, or no issue for `None`.
    fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.field_mut().issues.extend(error.map(|text| Issue::critical(text)));
        self
    }

    fn issues(mut self, issues: impl IntoIterator<Item = Issue>) -> Self {
        self.field_mut().issues.extend(issues);
        self
    }

    /// Whether the issues of the mark are open at the start. With [`Fielded::on_issue_open_change`], the app controls
    /// whether they are open.
    fn issue_open(mut self, open: bool) -> Self {
        self.field_mut().issue_open = Some(open);
        self
    }

    fn on_issue_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.field_mut().issue_change = Some(Rc::new(change));
        self
    }

    fn issue_placement(mut self, placement: IssuePlacement) -> Self {
        self.field_mut().issue_placement = placement;
        self
    }

    fn disabled(mut self, disabled: bool) -> Self {
        self.field_mut().disabled = disabled;
        self
    }

    /// Why the user cannot use the field now, in a tooltip.
    fn reason(mut self, reason: impl Into<Option<SharedString>>) -> Self {
        self.field_mut().reason = reason.into();
        self
    }

    fn busy(mut self, busy: bool) -> Self {
        self.field_mut().busy = busy;
        self
    }
}

impl Fielded for Field {
    fn field_mut(&mut self) -> &mut Field {
        self
    }
}
