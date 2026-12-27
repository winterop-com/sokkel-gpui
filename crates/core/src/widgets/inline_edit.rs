//! Inline edit (sokkel-ui `InlineEdit`): a value that shows as text. A press replaces it with its editor, and a save
//! shows the text again.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, FocusHandle, Focusable as _, KeyDownEvent, Role, SharedString, Styled,
    Subscription, Window, div, prelude::*, px,
};
use gpui_base::input::{Enter, Input};

use super::field::{Field, halo};
use crate::{
    Button, CellSave, ControlSize, DateField, Day, Fielded, InputEvent, InputState, Issue, NumberField, Select,
    SelectOption, TextExt, TextField, TextRole, TextareaState, TimeField, Tokens, Typed, col, focus, icons, locale,
    name_input, numbers, pressable, row, spinner, style_input, tokens, word, write_number,
};

/// A value of a kind that an editor edits. It is a text if the editor has no type of its own.
#[derive(Clone, Debug, PartialEq)]
pub enum EditValue {
    Text(SharedString),
    Number(Option<f64>),
    Date(Option<Day>),
    Time(Option<SharedString>),
}

/// The type of a value in an [`InlineEdit`].
pub trait Edited: Clone + PartialEq + 'static {
    fn hold(&self) -> EditValue;
    fn of(value: &EditValue) -> Self;
}

macro_rules! edited {
    ($held:ty, $kind:ident) => {
        impl Edited for $held {
            fn hold(&self) -> EditValue {
                EditValue::$kind(self.clone())
            }

            fn of(value: &EditValue) -> Self {
                match value {
                    EditValue::$kind(value) => value.clone(),
                    _ => Self::default(),
                }
            }
        }
    };
}

edited!(SharedString, Text);
edited!(Option<f64>, Number);
edited!(Option<Day>, Date);
edited!(Option<SharedString>, Time);

#[derive(Clone)]
enum Kind {
    Line,
    Lines,
    Number,
    Date,
    Time,
    Choice(Vec<(SharedString, SharedString)>),
}

/// What is typed into while the editor is open.
#[derive(Clone)]
enum Draft {
    Line(Entity<InputState>),
    Lines(Entity<TextareaState>),
    /// The number's, the date's and the time's own field holds the text.
    Typed,
    Choice,
}

struct Editing {
    draft: Option<Draft>,
    value: Option<EditValue>,
    /// What the field itself finds wrong with what is typed.
    unreadable: Option<SharedString>,
    refusal: Option<SharedString>,
    /// It opened by itself once.
    begun: bool,
    within: FocusHandle,
    _heard: Option<Subscription>,
    _left: Option<Subscription>,
}

type Save<V> = Rc<dyn Fn(&V, &mut Window, &mut App)>;
type Check<V> = Rc<dyn Fn(&V) -> Option<SharedString>>;
type Leave = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The value and its editor. It is as wide as its container, so the editor opens at the place of the value. A title is
/// as wide as its words.
#[derive(IntoElement)]
pub struct InlineEdit<V: Edited> {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    value: V,
    title: bool,
    read_only: bool,
    drops: bool,
    opens: bool,
    placeholder: Option<SharedString>,
    state: CellSave,
    display: Option<Box<dyn Fn(&V) -> SharedString>>,
    check: Option<Check<V>>,
    save: Option<Save<V>>,
}

impl InlineEdit<SharedString> {
    /// A line of text.
    pub fn text(id: impl Into<ElementId>, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::Line, value.into())
    }

    /// Text of more than one line, where Enter starts a new line.
    pub fn lines(id: impl Into<ElementId>, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self::of(id, label, Kind::Lines, value.into())
    }

    /// One of `options`, each a value and its label.
    pub fn choice<A: Into<SharedString>, B: Into<SharedString>>(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        options: impl IntoIterator<Item = (A, B)>,
    ) -> Self {
        let options = options.into_iter().map(|(value, label)| (value.into(), label.into()));
        Self::of(id, label, Kind::Choice(options.collect()), value.into())
    }
}

impl InlineEdit<Option<f64>> {
    pub fn number(id: impl Into<ElementId>, label: impl Into<SharedString>, value: Option<f64>) -> Self {
        Self::of(id, label, Kind::Number, value)
    }
}

impl InlineEdit<Option<Day>> {
    pub fn date(id: impl Into<ElementId>, label: impl Into<SharedString>, value: Option<Day>) -> Self {
        Self::of(id, label, Kind::Date, value)
    }
}

impl InlineEdit<Option<SharedString>> {
    /// A time on the wall clock, `HH:mm`.
    pub fn time(id: impl Into<ElementId>, label: impl Into<SharedString>, value: Option<SharedString>) -> Self {
        Self::of(id, label, Kind::Time, value)
    }
}

impl<V: Edited> InlineEdit<V> {
    fn of(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: Kind, value: V) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            value,
            title: false,
            read_only: false,
            drops: false,
            opens: false,
            placeholder: None,
            state: CellSave::Saved,
            display: None,
            check: None,
            save: None,
        }
    }

    /// Shows the value in the type of a page title, for [`crate::PageHeader::title_element`].
    pub fn title(mut self) -> Self {
        self.title = true;
        self
    }

    /// Shows only the value, with no way to edit it.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Drops the typed value when the user leaves the editor. Without it, the value is saved.
    pub fn drops_on_leave(mut self) -> Self {
        self.drops = true;
        self
    }

    /// Starts in the editor, for a new thing that needs a name.
    pub fn editing(mut self, editing: bool) -> Self {
        self.opens = editing;
        self
    }

    /// The text when there is no value, and in an empty editor.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The state of the app's save: in progress, or refused with the reason.
    pub fn state(mut self, state: CellSave) -> Self {
        self.state = state;
        self
    }

    /// The text for the value at rest.
    pub fn display(mut self, say: impl Fn(&V) -> SharedString + 'static) -> Self {
        self.display = Some(Box::new(say));
        self
    }

    /// Why a value is refused, before the save.
    pub fn check<W: Into<SharedString>>(mut self, check: impl Fn(&V) -> Option<W> + 'static) -> Self {
        self.check = Some(Rc::new(move |value| check(value).map(Into::into)));
        self
    }

    /// Called with the value when the user saves it: with Enter, with a choice, or when they leave the editor.
    pub fn on_save(mut self, save: impl Fn(&V, &mut Window, &mut App) + 'static) -> Self {
        self.save = Some(Rc::new(save));
        self
    }

    fn said(&self, cx: &App) -> Option<SharedString> {
        let held = self.value.hold();
        let given = match &held {
            EditValue::Text(text) => !text.is_empty(),
            EditValue::Number(number) => number.is_some(),
            EditValue::Date(day) => day.is_some(),
            EditValue::Time(time) => time.is_some(),
        };
        if !given {
            return None;
        }
        if let Some(say) = &self.display {
            return Some(say(&self.value));
        }
        match (held, &self.kind) {
            (EditValue::Text(text), Kind::Choice(options)) => {
                let label = options.iter().find(|(value, _)| *value == text);
                Some(label.map_or(text, |(_, label)| label.clone()))
            }
            (EditValue::Text(text), _) => Some(text),
            (EditValue::Number(number), _) => number.map(|number| numbers::number(number, cx).into()),
            (EditValue::Date(day), _) => day.map(|day| day.to_string().into()),
            (EditValue::Time(time), _) => time,
        }
    }

    /// The padding and the corners of a field, in either form.
    fn boxed<E: Styled>(&self, el: E, t: &Tokens) -> E {
        if self.title {
            return el
                .flex()
                .items_center()
                .max_w_full()
                .gap(px(8.0))
                .py(px(2.0))
                .border_b_2()
                .text_role(t, TextRole::PageTitle)
                .text_color(t.color("page-title-ink"));
        }
        // the face and the weight are those around it, such as a pane's title
        let body = t.role(TextRole::Body);
        el.flex()
            .items_center()
            .w_full()
            .min_w_0()
            .min_h(t.target(t.density("control")))
            .gap(px(8.0))
            .px(px(10.0))
            .py(px(4.0))
            .border_1()
            .rounded(t.radius("control"))
            .text_size(px(body.size))
            .line_height(px(body.line_height))
    }

    fn words(&self, t: &Tokens, cx: &App) -> Div {
        let lines = matches!(self.kind, Kind::Lines);
        let figures = matches!(self.kind, Kind::Number | Kind::Time);
        let base = div()
            .min_w_0()
            .when(!self.title, |words| words.flex_1())
            .when(!self.title && !lines, |words| words.truncate())
            .when(figures, |words| words.tabular());
        match self.said(cx) {
            Some(said) => base.child(said),
            None => base
                .text_color(t.color("muted-foreground"))
                .child(self.placeholder.clone().unwrap_or_else(|| word(cx, "inlineEdit.empty"))),
        }
    }
}

impl<V: Edited> RenderOnce for InlineEdit<V> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        window.with_id(id, |window| self.draw(window, cx))
    }
}

impl<V: Edited> InlineEdit<V> {
    fn draw(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let state = window.use_keyed_state("editing", cx, |_, cx| Editing {
            draft: None,
            value: None,
            unreadable: None,
            refusal: None,
            begun: false,
            within: cx.focus_handle(),
            _heard: None,
            _left: None,
        });
        let edits = !self.read_only && self.save.is_some();
        if edits && self.opens && !state.read(cx).begun {
            state.update(cx, |state, _| state.begun = true);
            let placeholder = self.placeholder.clone().unwrap_or_default();
            start(&state, &self.kind, &self.value.hold(), &placeholder, window, cx);
        }
        let draft = state.read(cx).draft.clone().filter(|_| edits);
        match draft {
            Some(draft) => self.editor(draft, state, &t, window, cx),
            None => self.rest(edits, state, &t, window, cx),
        }
    }

    fn rest(
        mut self,
        edits: bool,
        state: Entity<Editing>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let words = self.words(t, cx);
        let lines = matches!(self.kind, Kind::Lines);
        let still = |edit: &Self| {
            let look = edit.boxed(div(), t).border_color(gpui::transparent_black());
            look.when(lines, |look| look.items_start())
        };
        if !edits {
            return still(&self).child(words).into_any_element();
        }
        let refused = match std::mem::take(&mut self.state) {
            CellSave::Saving(value) => {
                return still(&self)
                    .child(div().flex_1().min_w_0().truncate().child(value))
                    .child(spinner("saving", px(14.0)))
                    .into_any_element();
            }
            CellSave::Refused(why) => Some(why),
            CellSave::Saved => None,
        };
        let name = format!("{} {}", word(cx, "inlineEdit.edit"), self.label);
        // the part's own id, or the edits of a page would share one press
        let (face, focus) = pressable(self.id.clone(), name, window, cx);
        let open = {
            let (state, kind, value) = (state.clone(), self.kind.clone(), self.value.hold());
            let placeholder = self.placeholder.clone().unwrap_or_default();
            move |window: &mut Window, cx: &mut App| start(&state, &kind, &value, &placeholder, window, cx)
        };
        let keyed = open.clone();
        let title = self.title;
        let ring = t.color("ring");
        let radius = t.radius("control");
        let face = self
            .boxed(face, t)
            .border_color(gpui::transparent_black())
            .when(lines, |face| face.items_start())
            .cursor_text()
            .group("inline-edit");
        let edge = if refused.is_some() {
            t.color("critical")
        } else {
            t.color("input")
        };
        let face = face
            .when(refused.is_some(), |face| face.border_color(edge))
            .hover(|face| {
                let face = face.border_color(edge);
                if title { face } else { face.bg(t.color("hover")) }
            })
            .when(focus.visible, |face| {
                let face = face.border_color(ring);
                if title {
                    face
                } else {
                    face.child(halo(ring, px(1.0), radius))
                }
            })
            .on_click(move |_, window, cx| open(window, cx))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "f2" {
                    cx.stop_propagation();
                    keyed(window, cx);
                }
            })
            .child(words)
            .child(
                div()
                    .flex_none()
                    .when(lines, |pencil| pencil.mt(px(2.0)))
                    .when(!t.phone, |pencil| {
                        pencil
                            .opacity(0.0)
                            .group_hover("inline-edit", |pencil| pencil.opacity(1.0))
                    })
                    .child(
                        icons::PENCIL
                            .size(px(if title { 16.0 } else { 14.0 }))
                            .ink(t.color("muted-foreground")),
                    ),
            );
        let Some(why) = refused else {
            return face.into_any_element();
        };
        if title {
            return beside(face, self.mark(why, false, t));
        }
        let mark = row().absolute().top_0().bottom_0().right(px(4.0));
        div()
            .relative()
            .w_full()
            .min_w_0()
            .child(face.pr(px(36.0)))
            .child(mark.child(self.mark(why, false, t)))
            .into_any_element()
    }

    /// The mark a refusal stands behind, `open` where it says so at once.
    fn mark(&self, why: SharedString, open: bool, t: &Tokens) -> impl IntoElement + use<V> {
        let mut field = Field::new(self.id.clone(), self.label.clone());
        field.issues.push(Issue::critical(why));
        field.issue_open = open.then_some(true);
        field.mark(t.density("control-sm"), t)
    }

    fn editor(self, draft: Draft, state: Entity<Editing>, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let within = state.read(cx).within.clone();
        let refusal = state.read(cx).refusal.clone();
        let value = state.read(cx).value.clone().unwrap_or_else(|| self.value.hold());
        let leave = self.leave(&state, window, cx);
        self.heard(&state, &leave, window, cx);

        let hold = {
            let state = state.clone();
            move |value: EditValue, cx: &mut App| {
                state.update(cx, |state, cx| {
                    state.value = Some(value);
                    state.refusal = None;
                    cx.notify();
                })
            }
        };
        let unreadable = {
            let state = state.clone();
            move |issue: &Option<Issue>, _: &mut Window, cx: &mut App| {
                state.update(cx, |state, _| {
                    state.unreadable = issue.as_ref().map(|issue| issue.text.clone())
                })
            }
        };
        let placeholder = self.placeholder.clone().unwrap_or_default();
        let label = self.label.clone();
        let mut buttons = None;
        let mark = |why| self.mark(why, true, t);
        let field = match (draft, value) {
            (Draft::Line(input), _) if self.title => {
                let paint = crate::Paint {
                    ink: Some(t.color("page-title-ink")),
                    placeholder: Some(t.color("faint")),
                    ..Default::default()
                };
                style_input(&input, paint, t, cx);
                name_input(&input, Role::TextInput, label, cx);
                let words = input.read(cx).value();
                let wide = crate::text_width(&words, TextRole::PageTitle, t, window) + px(8.0);
                let edge = t.color(if refusal.is_some() { "critical" } else { "ring" });
                let line = self
                    .boxed(div(), t)
                    .border_color(edge)
                    .child(div().w(wide.max(px(64.0))).max_w_full().child(Input::new(&input)));
                match refusal.clone() {
                    Some(why) => beside(line, mark(why)),
                    None => line.into_any_element(),
                }
            }
            (Draft::Line(input), _) => TextField::new(&input, label)
                .hide_label()
                .error(refusal)
                .issue_open(true)
                .into_any_element(),
            (Draft::Lines(input), _) => {
                let (keep, drop) = (leave.clone(), leave.clone());
                buttons = Some(
                    row()
                        .gap(px(6.0))
                        .child(
                            Button::new("save", word(cx, "edit.save"))
                                .size(ControlSize::Xs)
                                .on_click(move |_, window, cx| keep(true, window, cx)),
                        )
                        .child(
                            Button::new("cancel", word(cx, "edit.cancel"))
                                .ghost()
                                .size(ControlSize::Xs)
                                .on_click(move |_, window, cx| drop(false, window, cx)),
                        ),
                );
                TextField::area(&input, label)
                    .rows(3)
                    .hide_label()
                    .error(refusal)
                    .issue_open(true)
                    .into_any_element()
            }
            (Draft::Choice, value) => {
                let Kind::Choice(options) = &self.kind else {
                    return div().into_any_element();
                };
                let options = options
                    .iter()
                    .map(|(value, label)| SelectOption::new(value.clone(), label.clone()));
                let (hold, keep) = (hold.clone(), leave.clone());
                Select::new("choice", label, options)
                    .full()
                    .default_open(true)
                    .value(SharedString::of(&value))
                    .on_change(move |value, window, cx| {
                        hold(EditValue::Text(value.clone()), cx);
                        keep(true, window, cx);
                    })
                    .into_any_element()
            }
            (Draft::Typed, EditValue::Number(value)) => {
                let (writes, reads) = (locale(cx).to_owned(), locale(cx).to_owned());
                typed(NumberField::new("number", label), refusal)
                    .placeholder(placeholder)
                    // the marks of the text at rest, without groups
                    .format(
                        move |value| numbers::ungrouped_in(&write_number(value), &writes),
                        move |text| numbers::read_in(text, &reads),
                    )
                    .value(value)
                    .on_issue(unreadable)
                    .on_change(move |value, _, cx| hold(EditValue::Number(*value), cx))
                    .into_any_element()
            }
            (Draft::Typed, EditValue::Date(value)) => typed(DateField::new("date", label), refusal)
                .value(value)
                .on_issue(unreadable)
                .on_change(move |value, _, cx| hold(EditValue::Date(*value), cx))
                .into_any_element(),
            (Draft::Typed, value) => typed(TimeField::new("time", label), refusal)
                .value(Option::<SharedString>::of(&value))
                .on_issue(unreadable)
                .on_change(move |value, _, cx| hold(EditValue::Time(value.clone()), cx))
                .into_any_element(),
        };
        let lines = matches!(self.kind, Kind::Lines);
        let (keys, entered) = (leave.clone(), leave);
        col()
            .id(self.id)
            .when(!self.title, |editor| editor.w_full())
            .max_w_full()
            .gap(px(8.0))
            .track_focus(&within)
            .on_click(|_, _, cx| cx.stop_propagation())
            .capture_action(move |enter: &Enter, window, cx| {
                if lines && enter.secondary {
                    cx.stop_propagation();
                    entered(true, window, cx);
                }
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => keys(false, window, cx),
                    "enter" if !lines => keys(true, window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            })
            .child(field)
            .children(buttons)
            .into_any_element()
    }

    /// Ends the edit: `true` saves what is typed, where it is not refused; the value takes the
    /// focus back while the editor holds it.
    fn leave(&self, state: &Entity<Editing>, window: &mut Window, cx: &mut App) -> Leave {
        let state = state.clone();
        let (was, check, save) = (self.value.clone(), self.check.clone(), self.save.clone());
        let back = focus(self.id.clone(), window, cx).handle;
        Rc::new(move |keeps, window, cx| {
            let editing = state.read(cx);
            let Some(draft) = editing.draft.clone() else { return };
            let value = match &draft {
                Draft::Line(input) => V::of(&EditValue::Text(input.read(cx).value())),
                Draft::Lines(input) => V::of(&EditValue::Text(input.read(cx).value())),
                _ => editing.value.as_ref().map_or_else(|| was.clone(), V::of),
            };
            if keeps {
                let unreadable = editing.unreadable.clone();
                let changed = value != was || editing.refusal.is_some();
                let checked = || check.as_ref().filter(|_| changed).and_then(|check| check(&value));
                if let Some(why) = unreadable.or_else(checked) {
                    return state.update(cx, |state, cx| {
                        state.refusal = Some(why);
                        cx.notify();
                    });
                }
            }
            let held = editing.within.contains_focused(window, cx);
            state.update(cx, |state, cx| {
                state.draft = None;
                state.value = None;
                state.refusal = None;
                state.unreadable = None;
                state._heard = None;
                state._left = None;
                cx.notify();
            });
            if held {
                window.focus(&back, cx);
            }
            if keeps
                && value != was
                && let Some(save) = &save
            {
                save(&value, window, cx);
            }
        })
    }

    /// Hears the editor left, for the frame it is drawn in.
    fn heard(&self, state: &Entity<Editing>, leave: &Leave, window: &mut Window, cx: &mut App) {
        let (leave, keeps) = (leave.clone(), !self.drops);
        let within = state.read(cx).within.clone();
        let left = window.on_focus_out(&within, cx, move |_, window, cx| {
            let leave = leave.clone();
            window.defer(cx, move |window, cx| leave(keeps, window, cx));
        });
        state.update(cx, |state, _| state._left = Some(left));
    }
}

/// A title with the mark of its refusal after it, which gives way last.
fn beside(title: impl IntoElement, mark: impl IntoElement) -> AnyElement {
    row()
        .max_w_full()
        .gap(px(8.0))
        .child(div().min_w_0().child(title))
        .child(div().flex_none().child(mark))
        .into_any_element()
}

/// A typed field as an editor: what it finds wrong itself is said once it refuses a save.
fn typed<F: Typed + Fielded>(mut field: F, refusal: Option<SharedString>) -> F {
    field.typed_mut().quiet = true;
    field.typed_mut().selected = true;
    field.hide_label().error(refusal).issue_open(true).autofocus()
}

/// Opens the editor on `value`.
fn start(
    state: &Entity<Editing>,
    kind: &Kind,
    value: &EditValue,
    placeholder: &SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let typed = SharedString::of(value);
    let within = state.read(cx).within.clone();
    let quiet = state.clone();
    let forget = move |cx: &mut App| {
        quiet.update(cx, |state, cx| {
            state.refusal = None;
            cx.notify();
        })
    };
    let (draft, heard) = match kind {
        Kind::Line => {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(typed)
                    .placeholder(placeholder.clone())
            });
            input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
            let heard = cx.subscribe(&input, move |_, event, cx| {
                if matches!(event, InputEvent::Change) {
                    forget(cx);
                }
            });
            (Draft::Line(input), Some(heard))
        }
        Kind::Lines => {
            let input = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .default_value(typed)
                    .placeholder(placeholder.clone())
            });
            let handle = input.focus_handle(cx);
            window.focus(&handle, cx);
            input.update(cx, |input, cx| {
                let end = input.value().len();
                input.set_selected_range(end..end, cx);
            });
            let heard = cx.subscribe(&input, move |_, event, cx| {
                if matches!(event, InputEvent::Change) {
                    forget(cx);
                }
            });
            (Draft::Lines(input), Some(heard))
        }
        Kind::Choice(_) => {
            window.focus(&within, cx);
            (Draft::Choice, None)
        }
        _ => {
            window.focus(&within, cx);
            (Draft::Typed, None)
        }
    };
    state.update(cx, |state, cx| {
        state.draft = Some(draft);
        state.value = Some(value.clone());
        state._heard = heard;
        cx.notify();
    });
}

/// A value that the user cannot edit, with the look and the position of an [`InlineEdit`] at rest. It thus aligns with
/// the editable rows around it.
#[derive(IntoElement)]
pub struct InlineValue(AnyElement);

impl InlineValue {
    pub fn new(value: impl IntoElement) -> Self {
        Self(value.into_any_element())
    }
}

impl RenderOnce for InlineValue {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        row()
            .w_full()
            .min_w_0()
            .min_h(t.target(t.density("control")))
            .px(px(11.0))
            .py(px(5.0))
            .text_role(&t, TextRole::Body)
            .child(div().flex_1().min_w_0().truncate().child(self.0))
    }
}
