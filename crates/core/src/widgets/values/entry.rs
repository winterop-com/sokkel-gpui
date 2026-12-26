//! A value that the user types as text in the frame of a field. The number, money, color, date and time fields use
//! this. It keeps the text and the value apart, so the value never comes from text that the field refuses.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, Focusable as _, KeyDownEvent, MouseButton, Pixels, Role,
    SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_base::input::{InputAccessibility, InputEvent, InputState};

use super::line::{input_or_text, twenty_letters};
use crate::{
    Align, ControlSize, Field, Fielded, Icon, Issue, Outline, PaintExt, Place, Popover, PopoverHandle, Room, Scrub,
    Side, TextExt, TextRole, Tokens, Tooltip, focus, focus_outline, icons, phrase, popover_state, probe, ring,
    row_focus, row_scrub, style_input, tokens, word,
};

pub(crate) type Read<V> = Rc<dyn Fn(&str) -> Option<V>>;
pub(crate) type Write<V> = Rc<dyn Fn(&V) -> String>;
/// Told a value, a list as a slice.
pub(crate) type Change<V> = Rc<dyn Fn(&V, &mut Window, &mut App)>;
type Keys<V> = Rc<dyn Fn(&KeyDownEvent, &Entity<Entry<V>>, &mut Window, &mut App) -> bool>;
type End<V> = Box<dyn FnOnce(&Entity<Entry<V>>, &mut Window, &mut App) -> AnyElement>;
type Content<V> = Box<dyn FnOnce(&Entity<Entry<V>>, &PopoverHandle, &Room, &mut Window, &mut App) -> AnyElement>;

/// How an entry reads and writes its value, and who is told of it.
pub(crate) struct Ways<V> {
    pub read: Read<V>,
    pub write: Write<V>,
    pub change: Option<Change<Option<V>>>,
    /// Text that does not read leaves the value as it was, and is written over once left.
    pub keep: bool,
}

/// What a typed field keeps from frame to frame.
pub struct Entry<V: 'static> {
    input: Entity<InputState>,
    /// The value the text was last written from or read as.
    value: Option<V>,
    /// The value before the last change by typing, until the app has answered.
    before: Option<Option<V>>,
    /// The field was left, or its value given: a problem is said.
    said: bool,
    told: Option<SharedString>,
    ways: Rc<Ways<V>>,
    _heard: Subscription,
}

impl<V: Clone + PartialEq + 'static> Entry<V> {
    fn new(value: Option<V>, ways: Rc<Ways<V>>, autofocus: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = value.as_ref().map(|value| (ways.write)(value)).unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let heard = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => this.typed(window, cx),
            InputEvent::Blur => this.leave(window, cx),
            _ => {}
        });
        if autofocus {
            let handle = input.focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&handle, cx));
        }
        Self {
            input,
            value,
            before: None,
            said: true,
            told: None,
            ways,
            _heard: heard,
        }
    }

    pub fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub fn value(&self) -> Option<&V> {
        self.value.as_ref()
    }

    /// The value as the app holds it now. An app that kept its value rather than take what was
    /// typed leaves the text until the field is left.
    fn follow(&mut self, value: Option<V>, ways: Rc<Ways<V>>, window: &mut Window, cx: &mut Context<Self>) {
        self.ways = ways;
        let before = self.before.take();
        if value != self.value {
            self.value = value;
            if before.as_ref() != Some(&self.value) {
                self.write(window, cx);
                self.said = true;
            }
        }
    }

    fn write(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.value.as_ref().map(|value| (self.ways.write)(value));
        let text = SharedString::from(text.unwrap_or_default());
        if self.input.read(cx).value() != text {
            self.input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    fn commit(&mut self, value: Option<V>, window: &mut Window, cx: &mut Context<Self>) {
        if value != self.value {
            self.value = value;
            if let Some(change) = self.ways.change.clone() {
                change(&self.value, window, cx);
            }
        }
        cx.notify();
    }

    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        let typed = text.trim();
        let value = (self.ways.read)(typed).filter(|_| !typed.is_empty());
        if value.is_none() && self.ways.keep {
            return cx.notify();
        }
        self.before = Some(self.value.clone());
        self.commit(value, window, cx);
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.said = true;
        let text = self.input.read(cx).value();
        let typed = text.trim();
        if self.ways.keep || typed.is_empty() || (self.ways.read)(typed).is_some() {
            self.write(window, cx);
        }
        cx.notify();
    }

    /// A value put in whole, by a picker, a step, a clear or an issue's action.
    pub fn set(&mut self, value: Option<V>, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(value, window, cx);
        self.write(window, cx);
        self.said = true;
    }
}

/// The text and the value kept under `id`, following `value` as the app holds it now.
pub(crate) fn entry<V: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    value: Option<V>,
    ways: Ways<V>,
    autofocus: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Entry<V>> {
    let ways = Rc::new(ways);
    let entry = {
        let (value, ways) = (value.clone(), ways.clone());
        window.use_keyed_state(id, cx, move |window, cx| Entry::new(value, ways, autofocus, window, cx))
    };
    entry.update(cx, |entry, cx| entry.follow(value, ways, window, cx));
    entry
}

/// What a typed field opens from a button at its end, under its frame.
struct Picker<V: 'static> {
    label: SharedString,
    face: AnyElement,
    open: bool,
    content: Content<V>,
}

/// The field itself. A part holds one and implements [`Typed`], which gives it the builder methods.
#[derive(IntoElement)]
pub struct TypedField<V: Clone + PartialEq + 'static> {
    pub(crate) field: Field,
    /// Its place in the catalog: `<words>.under`, `.over`, `.use` and `.clear`.
    words: &'static str,
    pub(crate) value: Option<V>,
    pub(crate) min: Option<V>,
    pub(crate) max: Option<V>,
    before: fn(&V, &V) -> bool,
    pub(crate) read: Read<V>,
    pub(crate) write: Write<V>,
    /// How a bound is written where the field says it, when not as the value is.
    pub(crate) say: Option<Write<V>>,
    /// What is said of text that does not read.
    pub(crate) unreadable: Rc<dyn Fn(&str, &App) -> Issue>,
    /// Text that does not read leaves the value as it was, and is written over once left.
    pub(crate) keep: bool,
    pub(crate) prefix: Option<SharedString>,
    pub(crate) suffix: Option<SharedString>,
    placeholder: SharedString,
    mono: bool,
    pub(crate) bare: bool,
    /// Its own issues go only to [`TypedField::on_issue`], for a form that says them itself.
    pub(crate) quiet: bool,
    /// Its text is selected when it is first drawn, as an editor's is.
    pub(crate) selected: bool,
    read_only: bool,
    autofocus: bool,
    focus: Option<FocusHandle>,
    clear: bool,
    /// Joined to what stands before it: no edge and no corners at its start.
    pub(crate) joined: bool,
    pub(crate) size: ControlSize,
    pub(crate) change: Option<Change<Option<V>>>,
    issue: Option<Change<Option<Issue>>>,
    keys: Option<Keys<V>>,
    end: Option<End<V>>,
    picker: Option<Picker<V>>,
    /// What opens the picker, when it is held outside the field.
    pub(crate) held: Option<PopoverHandle>,
}

impl<V: Clone + PartialEq + 'static> Fielded for TypedField<V> {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl<V: Clone + PartialEq + 'static> TypedField<V> {
    /// `words` is its place in the catalog, `before` whether one value lies under another.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        words: &'static str,
        read: impl Fn(&str) -> Option<V> + 'static,
        write: impl Fn(&V) -> String + 'static,
        before: fn(&V, &V) -> bool,
    ) -> Self {
        Self {
            field: Field::new(id, label),
            words,
            value: None,
            min: None,
            max: None,
            before,
            read: Rc::new(read),
            write: Rc::new(write),
            say: None,
            unreadable: Rc::new(move |_, cx| Issue::critical(word(cx, &format!("{words}.unreadable")))),
            keep: false,
            prefix: None,
            suffix: None,
            placeholder: SharedString::default(),
            mono: false,
            bare: false,
            quiet: false,
            selected: false,
            read_only: false,
            autofocus: false,
            focus: None,
            clear: false,
            joined: false,
            size: ControlSize::Md,
            change: None,
            issue: None,
            keys: None,
            end: None,
            picker: None,
            held: None,
        }
    }

    /// What is said of text that does not read, given the text.
    pub fn unreadable(mut self, say: impl Fn(&str, &App) -> Issue + 'static) -> Self {
        self.unreadable = Rc::new(say);
        self
    }

    /// A button that empties the field while it holds something and is not required.
    pub fn clear(mut self) -> Self {
        self.clear = true;
        self
    }

    /// Whether the value can be changed now.
    pub(crate) fn takes(&self) -> bool {
        !(self.field.shut() || self.field.busy || self.read_only)
    }

    /// Makes the label, or that of the property row around a bare field, a handle to drag.
    pub(crate) fn scrub(&mut self, scrub: Scrub, cx: &App) {
        if self.bare {
            row_scrub(cx, scrub);
        } else {
            self.field.scrub = Some(scrub);
        }
    }

    /// Hears a key in the input before it does, and answers whether it took it.
    pub fn keys(
        mut self,
        keys: impl Fn(&KeyDownEvent, &Entity<Entry<V>>, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.keys = Some(Rc::new(keys));
        self
    }

    /// Buttons at the frame's end, while the value can be changed.
    pub fn end<E: IntoElement>(
        mut self,
        end: impl FnOnce(&Entity<Entry<V>>, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.end = Some(Box::new(|entry, window, cx| end(entry, window, cx).into_any_element()));
        self
    }

    /// A last button, `face` named `label`, that opens `content` under the frame, as Alt and the
    /// down arrow do.
    pub fn picker<E: IntoElement>(
        mut self,
        label: SharedString,
        face: impl IntoElement,
        open: bool,
        content: impl FnOnce(&Entity<Entry<V>>, &PopoverHandle, &Room, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.picker = Some(Picker {
            label,
            face: face.into_any_element(),
            open,
            content: Box::new(|entry, handle, room, window, cx| {
                content(entry, handle, room, window, cx).into_any_element()
            }),
        });
        self
    }
}

/// The builder methods of every field where the user types the value as text.
pub trait Typed: Sized {
    type Value: Clone + PartialEq + 'static;

    fn typed_mut(&mut self) -> &mut TypedField<Self::Value>;

    fn value(mut self, value: impl Into<Option<Self::Value>>) -> Self {
        self.typed_mut().value = value.into();
        self
    }

    /// Called with each valid value that the user types or picks. Called with `None` when the field becomes empty or
    /// its text is not valid any more.
    fn on_change(mut self, change: impl Fn(&Option<Self::Value>, &mut Window, &mut App) + 'static) -> Self {
        self.typed_mut().change = Some(Rc::new(change));
        self
    }

    /// Called with the problem that the field finds itself, immediately and before the field shows it. Called with
    /// `None` when the problem is corrected. A form can thus stop its submit.
    fn on_issue(mut self, told: impl Fn(&Option<Issue>, &mut Window, &mut App) + 'static) -> Self {
        self.typed_mut().issue = Some(Rc::new(told));
        self
    }

    /// The minimum value. The field keeps a lower value and shows the problem, with an action that corrects it.
    fn min(mut self, min: impl Into<Option<Self::Value>>) -> Self {
        self.typed_mut().min = min.into();
        self
    }

    fn max(mut self, max: impl Into<Option<Self::Value>>) -> Self {
        self.typed_mut().max = max.into();
        self
    }

    fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.typed_mut().placeholder = words.into();
        self
    }

    /// Shows the value in the code face, for a timecode or an id.
    fn mono(mut self) -> Self {
        self.typed_mut().mono = true;
        self
    }

    /// Only the control, for a form, a cell or a row that draws its own label. The issues from the app are behind its
    /// mark. The problems that the field finds itself go only to [`Typed::on_issue`].
    fn bare(mut self) -> Self {
        self.typed_mut().bare = true;
        self
    }

    fn read_only(mut self, read_only: bool) -> Self {
        self.typed_mut().read_only = read_only;
        self
    }

    /// Use `Md` in a form, and `Sm` and `Xs` in a dense row such as that of an inspector.
    fn size(mut self, size: ControlSize) -> Self {
        self.typed_mut().size = size;
        self
    }

    /// The focus handle, to move the focus to the field from outside, as the [`IssueEntry`](crate::IssueEntry) of a
    /// form does: `window.focus(&handle, cx)`.
    fn focus(mut self, handle: FocusHandle) -> Self {
        self.typed_mut().focus = Some(handle);
        self
    }

    /// Takes the focus when the field first shows.
    fn autofocus(mut self) -> Self {
        self.typed_mut().autofocus = true;
        self
    }
}

impl<V: Clone + PartialEq + 'static> Typed for TypedField<V> {
    type Value = V;

    fn typed_mut(&mut self) -> &mut TypedField<V> {
        self
    }
}

impl<V: Clone + PartialEq + 'static> RenderOnce for TypedField<V> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let takes = self.takes();
        let mut field = self.field;
        let id = field.id.clone();
        let ways = Ways {
            read: self.read.clone(),
            write: self.write.clone(),
            change: self.change.clone(),
            keep: self.keep,
        };
        let entry = entry(
            (id.clone(), "entry"),
            self.value.clone(),
            ways,
            self.autofocus,
            window,
            cx,
        );
        let input = entry.read(cx).input.clone();
        if self.selected {
            window.use_keyed_state((id.clone(), "selected"), cx, |window, cx| {
                let input = input.clone();
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| input.select_all(window, cx))
                });
            });
        }
        let text = input.read(cx).value();
        let typed = text.trim();

        let bound = entry.read(cx).value.as_ref().and_then(|value| {
            let under = self.min.as_ref().filter(|min| (self.before)(value, min));
            let over = self.max.as_ref().filter(|max| (self.before)(max, value));
            under
                .map(|min| ("under", "min", min.clone()))
                .or(over.map(|max| ("over", "max", max.clone())))
        });
        let own = if !typed.is_empty() && !self.keep && (self.read)(typed).is_none() {
            Some((self.unreadable)(typed, cx))
        } else {
            bound.map(|(which, name, bound)| {
                let written = self.say.as_ref().unwrap_or(&self.write)(&bound);
                let issue = Issue::critical(phrase(
                    cx,
                    &format!("{}.{which}", self.words),
                    &[(name, written.as_str().into())],
                ));
                if !takes {
                    return issue;
                }
                let entry = entry.clone();
                issue.action(
                    phrase(
                        cx,
                        &format!("{}.use", self.words),
                        &[("bound", written.as_str().into())],
                    ),
                    move |_, window, cx| entry.update(cx, |entry, cx| entry.set(Some(bound.clone()), window, cx)),
                )
            })
        };
        let (said, told) = entry.update(cx, |entry, _| {
            entry.said &= own.is_some();
            let now = own.as_ref().map(|issue| issue.text.clone());
            let told = entry.told == now;
            entry.told = now;
            (entry.said, told)
        });
        if let Some(tell) = self.issue.filter(|_| !told) {
            let own = own.clone();
            window.defer(cx, move |window, cx| tell(&own, window, cx));
        }
        if let Some(own) = own.filter(|_| said && !self.bare && !self.quiet) {
            field.issues.insert(0, own);
        }

        let within = self
            .focus
            .unwrap_or_else(|| focus((id.clone(), "frame"), window, cx).handle);
        if within.is_focused(window) && !field.shut() {
            window.focus(&input.focus_handle(cx), cx);
        }
        let focused = within.contains_focused(window, cx);
        let paint = t.paint(&format!("text-field.base.{}.control", field.state(focused)));
        style_input(&input, paint, &t, cx);
        input.update(cx, |state, cx| {
            state.set_disabled(field.shut(), cx);
            state.set_readonly(!takes, cx);
            if state.presentation().placeholder() != &self.placeholder {
                state.set_placeholder(self.placeholder.clone(), window, cx);
            }
            let name = InputAccessibility::new(Some(Role::TextInput)).with_label(Some(field.label.clone()));
            state.set_accessibility(name);
        });

        let clears = self.clear && !field.required && takes && !text.is_empty();
        let end = self.end.filter(|_| takes).map(|end| end(&entry, window, cx));
        let buttons = clears || end.is_some() || (takes && self.picker.is_some());
        let label = field.label.clone();
        let muted = t.paint("number-field.base.rest.prefix");
        let affix = |words: SharedString| div().flex_none().paint(muted).child(words);
        let clear = clears.then(|| {
            let entry = entry.clone();
            FrameButton::new(
                (id.clone(), "clear"),
                icons::X,
                word(cx, &format!("{}.clear", self.words)),
            )
            .size(self.size)
            .on_click(move |window, cx| {
                entry.update(cx, |entry, cx| entry.set(None, window, cx));
                entry.read(cx).input.focus_handle(cx).focus(window, cx);
            })
        });
        let press = input.focus_handle(cx);
        let opened = match self.held {
            Some(held) => held,
            None => popover_state((id.clone(), "picker"), window, cx),
        };
        let keys = {
            let (entry, keys, opened) = (entry.clone(), self.keys, opened.clone());
            let opens = self.picker.is_some();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                if !takes {
                    return;
                }
                if opens && event.keystroke.modifiers.alt && event.keystroke.key == "down" {
                    opened.show(window, cx);
                } else if !keys.as_ref().is_some_and(|keys| keys(event, &entry, window, cx)) {
                    return;
                }
                cx.stop_propagation();
            }
        };
        let frame = entry_frame(&field, self.size, focused, buttons, &t)
            .when(self.mono, |f| {
                let size = entry_size(self.size, &t);
                f.font_family(t.mono(400.0)).text_size(px(size * t.mono_scale(size)))
            })
            .tabular()
            .when(self.joined, |f| f.border_l_0().rounded_l(px(0.0)))
            .track_focus(&within)
            .on_key_down(keys)
            .when(!field.shut(), |f| {
                f.cursor_text().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.focus(&press, cx);
                    window.prevent_default();
                })
            })
            .children(self.prefix.map(affix))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(self.bare, |el| el.child(twenty_letters(entry_size(self.size, &t))))
                    .child(input_or_text(&input, &label, field.shut(), paint, &t, cx)),
            )
            .children(self.suffix.map(affix))
            .children(clear)
            .children(end)
            .child(probe(label));

        let control = match self.picker.filter(|_| takes) {
            Some(picker) => {
                let size = self.size;
                let button = (id.clone(), "pick");
                let popover = Popover::new((id, "picker"))
                    .place(Place::new(Side::Bottom, Align::Start).gap(px(4.0)))
                    .held_by(&opened)
                    .default_open(picker.open)
                    .trigger(move |handle, _, cx| {
                        let toggle = handle.clone();
                        frame.child(
                            FrameButton::new(button, picker.face, picker.label)
                                .size(size)
                                .open(handle.is_open(cx))
                                .on_click(move |window, cx| toggle.toggle(window, cx)),
                        )
                    })
                    .content(move |handle, room, window, cx| (picker.content)(&entry, handle, room, window, cx));
                div().relative().w_full().min_w_0().child(popover)
            }
            None => div().relative().w_full().min_w_0().child(frame),
        };
        if self.bare {
            row_focus(cx, &input.focus_handle(cx));
            return field.explain(field.marked(control, &t), window, cx);
        }
        let framed = field.clone().frame(control, Some(input.focus_handle(cx)), window, cx);
        field.explain(framed, window, cx)
    }
}

/// The size a typed value is set in.
fn entry_size(size: ControlSize, t: &Tokens) -> f32 {
    let small = matches!(size, ControlSize::Xs | ControlSize::Sm);
    t.typed(if small { TextRole::Xs } else { TextRole::Body }).size
}

/// The frame of a typed field at a size: [`Field::control`], shorter and tighter for a dense row,
/// with room for the buttons at its end.
pub(crate) fn entry_frame(field: &Field, size: ControlSize, focused: bool, buttons: bool, t: &Tokens) -> gpui::Div {
    let (pad, gap) = match size {
        ControlSize::Xs => (px(6.0), px(2.0)),
        ControlSize::Sm => (px(8.0), px(4.0)),
        _ => (px(10.0), px(4.0)),
    };
    let end = if buttons { gap } else { pad };
    let height = size.height(t);
    field
        .control(focused, t)
        .h(if size == ControlSize::Xs {
            height
        } else {
            t.target(height)
        })
        .pl(pad)
        .pr(field.end_pad(end))
        .gap(gap)
        .text_size(px(entry_size(size, t)))
}

/// A small button inside a typed field's frame: a clear, a step, what opens the picker.
#[derive(IntoElement)]
pub(crate) struct FrameButton {
    id: ElementId,
    label: SharedString,
    face: AnyElement,
    size: ControlSize,
    pressed: Option<bool>,
    open: Option<bool>,
    shut: bool,
    skip: bool,
    press: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

/// An icon in a frame button is 14.
impl From<Icon> for Face {
    fn from(icon: Icon) -> Self {
        Self(icon.size(px(14.0)).into_any_element())
    }
}

impl From<AnyElement> for Face {
    fn from(face: AnyElement) -> Self {
        Self(face)
    }
}

pub(crate) struct Face(AnyElement);

impl FrameButton {
    pub fn new(id: impl Into<ElementId>, face: impl Into<Face>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            face: face.into().0,
            size: ControlSize::Md,
            pressed: None,
            open: None,
            shut: false,
            skip: false,
            press: None,
        }
    }

    /// The frame's size: in an `Xs` one the button is 16 square.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn shut(mut self, shut: bool) -> Self {
        self.shut = shut;
        self
    }

    /// Never in the tab order, for what the keyboard does another way.
    pub fn skip(mut self) -> Self {
        self.skip = true;
        self
    }

    pub fn on_click(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.press = Some(Rc::new(press));
        self
    }

    fn side(&self, t: &Tokens) -> Pixels {
        if self.size == ControlSize::Xs {
            px(16.0)
        } else {
            t.density("control-xs")
        }
    }
}

impl RenderOnce for FrameButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        let hover = t.paint("number-field.base.hover.stepper");
        let side = self.side(&t);
        let radius = t.radius("sm");
        let open = self.open == Some(true);
        let outline = Outline {
            offset: -focus_outline(&t).offset,
            ..focus_outline(&t)
        };
        let button = div()
            .id(self.id.clone())
            .role(Role::Button)
            .aria_label(self.label.clone())
            .when_some(self.pressed, |b, on| b.aria_toggled(on.into()))
            .when_some(self.open, |b, open| b.aria_expanded(open))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .square(side)
            .rounded(radius)
            .cursor_default()
            .paint(t.paint("number-field.base.rest.stepper"))
            .when(open, |b| b.bg(t.color("hover")))
            .when(!self.skip, |b| b.track_focus(&own.handle.clone().tab_stop(!self.shut)))
            // the press is the button's own: the frame's would move the focus into the input
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(self.shut, |b| b.opacity(t.number("disabled-opacity")))
            .when_some(self.press.filter(|_| !self.shut), |b, press| {
                b.hover(|b| b.paint(hover))
                    .on_click(move |_, window, cx| press(window, cx))
            })
            .child(self.face)
            .when(own.visible, |b| b.child(ring(outline, radius, px(0.0))))
            .child(probe(self.label.clone()));
        if open {
            return button.into_any_element();
        }
        Tooltip::new(self.label)
            .on((self.id, "name"), own.visible, button, window, cx)
            .into_any_element()
    }
}
