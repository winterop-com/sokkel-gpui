//! A schema form's fields: each property's label and help around its control, or the fields, the
//! items or the rows it opens into.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, FocusHandle, SharedString, Subscription, Window, div, prelude::*, px,
};
use serde_json::Value;

use super::control::Slot;
use super::map::{MapRow, blank_of, repeated_keys};
use super::read::{
    Kind, blank_item, field_schema, flag, initial, kind_of, label_of, lock, references, required, short, shown,
    shows_default, text, widget_of,
};
use super::state::inside;
use super::text::FormText;
use super::{Own, SchemaField, SchemaFieldParts, SchemaFormState, Set};
use crate::widgets::button::Click;
use crate::widgets::chat::code::document::child;
use crate::widgets::chat::code::schema::get;
use crate::widgets::forms::repeated_group::head;
use crate::widgets::frame::own_width;
use crate::{
    Button, CheckboxField, ComponentSection, ControlSize, Field, Fielded, IconButton, Issue, IssueTone, PaintExt,
    PropertyGroup, PropertyRow, Reference, RepeatedGroup, RequiredMark, SearchSource, SwitchField, TextExt, TextRole,
    Tokens, col, icons, phrase, row, tokens, word,
};

/// The width from which short fields stand two to a row.
const TWO_COLUMNS: f32 = 512.0;

/// Where a value sits: its JSON Pointer, and an id that stays with it when its list is rearranged.
#[derive(Clone)]
pub(super) struct Place {
    pub at: String,
    pub id: SharedString,
}

impl Place {
    fn key(&self, name: &str) -> Self {
        Self {
            at: child(&self.at, name),
            id: child(&self.id, name).into(),
        }
    }

    fn item(&self, index: usize, key: u64) -> Self {
        Self {
            at: format!("{}/{index}", self.at),
            id: format!("{}/#{key}", self.id).into(),
        }
    }

    fn part(&self, name: &'static str) -> ElementId {
        ElementId::from((ElementId::from(self.id.clone()), name))
    }
}

pub(super) struct Draw {
    pub root: Rc<Value>,
    pub form: Entity<SchemaFormState>,
    pub inline: bool,
    pub required_mark: RequiredMark,
    pub fallbacks: bool,
    pub drags: bool,
    pub references: Option<SearchSource<Reference>>,
    pub own: Option<Own>,
    /// Whether a field says where it is, for the marks and for going to it.
    pub measured: bool,
    pub shown: Rc<[(String, Vec<Issue>)]>,
    /// The references on the way down to what is being drawn.
    pub following: RefCell<Vec<String>>,
    /// The objects drawn so far that the value does not hold.
    pub unset: Cell<usize>,
}

/// The most objects drawn that the value does not hold: a schema can double at each step.
const UNSET: usize = 200;

/// A field, and whether it takes the form's whole width.
struct Drawn {
    field: AnyElement,
    wide: bool,
}

impl Draw {
    pub(super) fn form(&self, schema: &Value, fold: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        self.following.borrow_mut().push("#".into());
        self.following.borrow_mut().extend(references(schema));
        let schema = field_schema(schema, &self.root);
        let id = SharedString::from(format!("form-{}", self.form.entity_id()));
        let place = Place { at: String::new(), id };
        self.fields(&place, &schema, fold, window, cx)
    }

    fn issues(&self, at: &str) -> Vec<Issue> {
        let here = self.shown.iter().find(|(place, _)| place == at);
        here.map(|(_, issues)| issues.clone()).unwrap_or_default()
    }

    fn set(&self, place: &Place) -> Set {
        let (form, at) = (self.form.clone(), place.at.clone());
        Rc::new(move |value, _, cx| form.update(cx, |form, cx| form.set(&at, value, cx)))
    }

    fn value(&self, place: &Place, cx: &App) -> Option<Value> {
        self.form.read(cx).at(&place.at).cloned()
    }

    /// The field at a place with its issues, open where the form says.
    fn field(&self, place: &Place, label: impl Into<SharedString>, cx: &App) -> Field {
        let (form, at) = (self.form.clone(), place.at.clone());
        Field::new(ElementId::from(place.id.clone()), label)
            .issues(self.issues(&place.at))
            .issue_open(self.form.read(cx).opened(&place.at))
            .on_issue_open_change(move |open, _, cx| form.update(cx, |form, cx| form.open_at(&at, *open, cx)))
    }

    /// An object's properties, two short ones to a row when there is room.
    fn fields(&self, place: &Place, schema: &Value, fold: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let schema = match flag(schema, "readOnly") {
            true => lock(schema),
            false => schema.clone(),
        };
        let required = required(&schema);
        let none = Default::default();
        let properties = get(&schema, "properties").and_then(Value::as_object).unwrap_or(&none);
        let folded = match fold {
            true => self
                .form
                .update(cx, |form, _| form.fold(properties.keys().cloned()).to_vec()),
            false => Vec::new(),
        };
        // a folded field with an issue to show opens the fold, so the count can lead to it
        let says = |name: &&String| {
            let around = place.key(name).at;
            self.shown.iter().any(|(at, _)| inside(&around, at))
        };
        let saying = folded.iter().filter(says).cloned().collect();
        let open = fold && self.form.update(cx, |form, _| form.unfolded(saying));
        let mut drawn: Vec<Drawn> = Vec::new();
        for (name, schema) in properties {
            if open || !folded.contains(name) {
                let place = place.key(name);
                drawn.push(self.property(&place, schema, name, required.contains(name), window, cx));
            }
        }
        let more = (!folded.is_empty()).then(|| {
            let form = self.form.clone();
            let words = match open {
                true => word(cx, "schemaForm.fewer"),
                false => phrase(cx, "schemaForm.more", &[("count", folded.len().into())]),
            };
            let (size, back) = match self.inline {
                true => (ControlSize::Xs, 8.0),
                false => (ControlSize::Sm, 10.0),
            };
            row().ml(px(-back)).child(
                Button::new(place.part("more"), words)
                    .ghost()
                    .size(size)
                    .on_click(move |_, _, cx| form.update(cx, |form, cx| form.unfold(!open, cx))),
            )
        });
        if self.inline {
            return PropertyGroup::new()
                .children(drawn.into_iter().map(|each| each.field))
                .children(more)
                .into_any_element();
        }
        let (width, ruler) = own_width(place.part("fields"), window, cx);
        let two = width.is_some_and(|width| width >= px(TWO_COLUMNS));
        div()
            .relative()
            .w_full()
            .min_w_0()
            .child(ruler)
            .child(
                div()
                    .grid()
                    .grid_cols(if two { 2 } else { 1 })
                    .gap_x(px(20.0))
                    .gap_y(px(16.0))
                    .children(drawn.into_iter().map(|each| {
                        div()
                            .min_w_0()
                            .when(two && each.wide, |d| d.col_span(2))
                            .child(each.field)
                    }))
                    .children(more.map(|more| div().when(two, |d| d.col_span(2)).child(more))),
            )
            .into_any_element()
    }

    /// Draws a part with its schema's references followed; told whether one of them was already, on
    /// the way down here, as in an object that holds itself.
    fn following<T>(&self, schema: &Value, draw: impl FnOnce(bool) -> T) -> T {
        let names = references(schema);
        let before = self.following.borrow().len();
        let again = names.iter().any(|name| self.following.borrow().contains(name));
        self.following.borrow_mut().extend(names);
        let drawn = draw(again);
        self.following.borrow_mut().truncate(before);
        drawn
    }

    fn property(
        &self,
        place: &Place,
        schema: &Value,
        name: &str,
        required: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Drawn {
        self.following(schema, |again| {
            self.property_of(place, schema, name, required, again, window, cx)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn property_of(
        &self,
        place: &Place,
        schema: &Value,
        name: &str,
        required: bool,
        again: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Drawn {
        let at = field_schema(schema, &self.root);
        let kind = kind_of(&at, &self.root);
        let widget = widget_of(&at, &self.root).is_some();
        let wide = !(widget || short(&at, kind));
        let value = self.value(place, cx);
        let description = text(&at, "description").map(|words| SharedString::from(words.to_owned()));
        let (label, key) = label_of(&at, name);

        let mut field = self
            .field(place, label.clone(), cx)
            .required(required)
            .required_mark(self.required_mark);
        field.mono_label = get(&at, "title").is_none();
        if let Some(key) = key.filter(|_| !self.inline) {
            field = field.key_hint(key);
        }
        let set = self.set(place);
        let own = self.own(place, &at, value.as_ref(), &field, set.clone(), window, cx);
        let row_kind = matches!(
            kind,
            Kind::Enum | Kind::Number | Kind::Boolean | Kind::Scalars | Kind::Text
        );
        let in_row = self.inline && (own.is_some() || widget || row_kind);
        let fallback = get(&at, "default").filter(|default| self.fallbacks && !default.is_null());
        let said = fallback.filter(|_| widget || own.is_some() || !shows_default(&at, kind, value.as_ref()));
        // a row says neither under its control: its name explains it
        let under = |mut field: Field, cx: &App| {
            if !in_row {
                field.help = description.clone();
                field.fallback =
                    said.map(|default| phrase(cx, "schemaForm.fallback", &[("value", shown(default).into())]));
            }
            field
        };

        let drawn = if let Some(own) = own {
            let t = tokens(window, cx);
            let mut field = under(field.clone(), cx);
            if let Some(note) = own.note {
                field.hint = Some(note);
                field.key_hint = false;
            }
            let control = self.beside(field, own.control, &t, window, cx);
            let control = match in_row {
                true => self.row(place, &label, &at, required, control),
                false => control,
            };
            match own.below {
                Some(below) => col().gap(px(6.0)).child(control).child(below).into_any_element(),
                None => control,
            }
        } else if widget || (row_kind && (self.inline || kind != Kind::Boolean)) || wide_text(kind) {
            let slot = Slot {
                place: place.clone(),
                schema: at.clone(),
                value,
                set,
                empty: None,
                required,
            };
            let control = self.control(slot, under(field, cx), window, cx);
            match in_row {
                true => self.row(place, &label, &at, required, control),
                false => control,
            }
        } else {
            match kind {
                Kind::Boolean => self.switch(place, &at, value.as_ref(), field, description, window, cx),
                Kind::Object if value.is_none() && (again || self.unset.get() == UNSET) => {
                    field.description = description;
                    let start = initial(schema, &self.root, true).unwrap_or_else(|| Value::Object(Default::default()));
                    let add = (!flag(&at, "readOnly"))
                        .then(|| -> Click { Rc::new(move |_, window, cx| set(Some(start.clone()), window, cx)) });
                    self.heading(&field, add, window, cx).into_any_element()
                }
                Kind::Object => {
                    self.unset.update(|unset| unset + usize::from(value.is_none()));
                    let remove = (again && !required && !flag(&at, "readOnly")).then_some(set);
                    self.object(place, &at, field, description, remove, window, cx)
                }
                _ => {
                    field.description = description;
                    self.block(place, &at, kind, value, field, window, cx)
                }
            }
        };
        Drawn {
            field: self.held(place, drawn, window, cx),
            wide,
        }
    }

    /// The app's own control for a value, when it has one.
    #[allow(clippy::too_many_arguments)]
    fn own(
        &self,
        place: &Place,
        at: &Value,
        value: Option<&Value>,
        field: &Field,
        set: Set,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<SchemaFieldParts> {
        let asked = SchemaField {
            at: place.at.clone(),
            schema: at.clone(),
            value: value.cloned(),
            label: field.label.clone(),
            invalid: field.tone() == Some(IssueTone::Critical),
            read_only: flag(at, "readOnly"),
            set,
        };
        self.own.as_ref()?(&asked, window, cx)
    }

    /// An item's control: the app's own, or the form's.
    fn item(&self, slot: Slot, field: Field, window: &mut Window, cx: &mut App) -> AnyElement {
        let (place, set) = (slot.place.clone(), slot.set.clone());
        let control = match self.own(&place, &slot.schema, slot.value.as_ref(), &field, set, window, cx) {
            Some(own) => {
                let t = tokens(window, cx);
                let control = self.beside(field, own.control, &t, window, cx);
                col().gap(px(6.0)).child(control).children(own.below).into_any_element()
            }
            None => self.control(slot, field, window, cx),
        };
        self.held(&place, control, window, cx)
    }

    /// A field in an inspector's row, its description over its name.
    fn row(&self, place: &Place, label: &str, at: &Value, required: bool, control: AnyElement) -> AnyElement {
        let row = PropertyRow::new(place.part("row"), label.to_owned())
            .required(required)
            .explain(text(at, "description").map(|words| words.to_owned().into()))
            .child(div().flex_1().min_w_0().child(control));
        match get(at, "title") {
            Some(_) => row,
            None => row.mono(),
        }
        .into_any_element()
    }

    /// Hears the focus leave a field, and keeps the way back to it.
    fn held(&self, place: &Place, field: AnyElement, window: &mut Window, cx: &mut App) -> AnyElement {
        struct Left {
            handle: FocusHandle,
            at: String,
            _heard: Subscription,
        }
        let form = self.form.clone();
        let left = window.use_keyed_state(place.part("left"), cx, |window, cx| {
            let (form, handle) = (form.clone(), cx.focus_handle());
            let this = cx.weak_entity();
            let heard = window.on_focus_out(&handle, cx, move |_, _, cx| {
                if let Ok(at) = this.read_with(cx, |left: &Left, _| left.at.clone()) {
                    form.update(cx, |form, cx| form.touch(&at, cx));
                }
            });
            Left {
                handle,
                at: String::new(),
                _heard: heard,
            }
        });
        let handle = left.update(cx, |left, _| {
            left.at.clone_from(&place.at);
            left.handle.clone()
        });
        form.update(cx, |form, _| form.keep(&place.at, &handle));
        let ruler = self.measured.then(|| {
            let bounds = form.update(cx, |form, _| form.boxes.entry(place.at.clone()).or_default().clone());
            gpui::canvas(move |now, _, _| bounds.set(now), |_, _, _, _| {})
                .absolute()
                .inset_0()
        });
        div()
            .relative()
            .w_full()
            .min_w_0()
            .track_focus(&handle)
            .children(ruler)
            .child(field)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn switch(
        &self,
        place: &Place,
        at: &Value,
        value: Option<&Value>,
        field: Field,
        description: Option<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = tokens(window, cx);
        let default = get(at, "default").and_then(Value::as_bool);
        let on = value.map_or(default, Value::as_bool).unwrap_or(false);
        let set = self.set(place);
        let mut switch = SwitchField::new(field.id.clone(), field.label.clone())
            .checked(on)
            .disabled(flag(at, "readOnly"))
            .on_change(move |on, window, cx| set(Some(Value::Bool(*on)), window, cx));
        if let Some(words) = description {
            switch = switch.explain(words);
        }
        if value.is_none() && default.is_some() {
            switch = switch.note(word(cx, "schemaForm.default"));
        }
        self.beside(field.hide_label(), switch.into_any_element(), &t, window, cx)
    }

    /// A nested object: a section of an inspector, or a box with its title in its top edge.
    fn object(
        &self,
        place: &Place,
        at: &Value,
        field: Field,
        description: Option<SharedString>,
        remove: Option<Set>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let fields = self.fields(place, at, false, window, cx);
        let t = tokens(window, cx);
        let mark = (!field.issues.is_empty()).then(|| field.mark(px(20.0), &t).into_any_element());
        let remove = remove.map(|remove| {
            let args = [
                ("action", word(cx, "schemaForm.remove").into()),
                ("item", (&field.label).into()),
            ];
            let name = phrase(cx, "schemaForm.itemAction", &args);
            IconButton::new(place.part("remove"), icons::X, name)
                .size(ControlSize::Xs)
                .on_click(move |_, window, cx| remove(None, window, cx))
        });
        let aside = (mark.is_some() || remove.is_some()).then(|| row().flex_none().children(mark).children(remove));
        if self.inline {
            let (form, at) = (self.form.clone(), place.at.clone());
            let section = ComponentSection::new(field.id, field.label)
                .open(self.form.read(cx).section_open(&place.at))
                .on_open_change(move |open, _, cx| form.update(cx, |form, cx| form.open_section(&at, *open, cx)))
                .child(fields);
            return match aside {
                Some(aside) => section.mark(aside),
                None => section,
            }
            .into_any_element();
        }
        let edge = t
            .paint("schema-form.base.rest.section")
            .edge
            .unwrap_or(t.color("border"));
        let radius = t.radius("surface");
        let line = || div().h(px(10.0)).border_t_1().border_color(edge);
        let help = t.paint("schema-form.base.rest.help");
        col()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_end()
                    .child(line().flex_none().w(px(13.0)).border_l_1().rounded_tl(radius))
                    .child(
                        div()
                            .min_w_0()
                            .px(px(4.0))
                            .h(px(20.0))
                            .child(legend(&field, &t, cx).children(aside)),
                    )
                    .child(line().flex_1().min_w(px(13.0)).border_r_1().rounded_tr(radius)),
            )
            .child(
                col()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .border_x_1()
                    .border_b_1()
                    .border_color(edge)
                    .rounded_b(radius)
                    .children(
                        description
                            .map(|words| div().mt(px(-4.0)).text_role(&t, TextRole::Xs).paint(help).child(words)),
                    )
                    .child(fields),
            )
            .into_any_element()
    }

    /// What keeps a block of its own in either layout: a head, then its items, rows or choices.
    #[allow(clippy::too_many_arguments)]
    fn block(
        &self,
        place: &Place,
        at: &Value,
        kind: Kind,
        value: Option<Value>,
        field: Field,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let locked = flag(at, "readOnly");
        let item = match kind {
            Kind::Map => get(at, "additionalProperties"),
            _ => get(at, "items"),
        };
        let schema = item.map(|item| field_schema(item, &self.root)).unwrap_or_default();
        let schema = if locked { lock(&schema) } else { schema };
        let items = value.as_ref().and_then(Value::as_array).cloned().unwrap_or_default();
        match kind {
            Kind::Records => self.records(place, item, &schema, &items, field.clone(), locked, window, cx),
            Kind::List => self.list(place, item, &schema, &items, field, locked, window, cx),
            Kind::Map => self.map(place, &schema, field, locked, window, cx),
            _ => self.choices(place, &schema, items, field, locked, window, cx),
        }
    }

    /// Adds an item to the list at a place, which starts as `blank`.
    fn adds(&self, place: &Place, blank: Option<Value>) -> Click {
        let (form, at) = (self.form.clone(), place.at.clone());
        Rc::new(move |_, _, cx| form.update(cx, |form, cx| form.add_item(&at, blank.clone(), cx)))
    }

    #[allow(clippy::too_many_arguments)]
    fn records(
        &self,
        place: &Place,
        item: Option<&Value>,
        schema: &Value,
        items: &[Value],
        field: Field,
        locked: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let keys = self.form.update(cx, |form, _| form.item_keys(&place.at, items.len()));
        let add = self.adds(place, item.and_then(|item| initial(item, &self.root, true)));
        let changes = || (self.form.clone(), place.at.clone());
        let ((removes, from), (moves, list)) = (changes(), changes());
        let mut group = RepeatedGroup::new(field.id.clone(), "")
            .read_only(locked)
            .on_add(move |event, window, cx| add(event, window, cx))
            .on_remove(move |index, _, cx| removes.update(cx, |form, cx| form.remove_item(&from, *index, cx)))
            .on_move(move |step, _, cx| {
                moves.update(cx, |form, cx| form.move_item(&list, step.from, step.to, cx));
            });
        *group.field_mut() = field;
        if self.drags {
            group = group.drags();
        }
        for (index, key) in keys.into_iter().enumerate() {
            let place = place.item(index, key);
            let fields = self.following(item.unwrap_or(&Value::Null), |_| {
                self.fields(&place, schema, false, window, cx)
            });
            group = group.row(ElementId::from(place.id.clone()), fields);
        }
        group.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn list(
        &self,
        place: &Place,
        item: Option<&Value>,
        schema: &Value,
        items: &[Value],
        field: Field,
        locked: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let keys = self.form.update(cx, |form, _| form.item_keys(&place.at, items.len()));
        let blank = item.and_then(|item| blank_item(item, &self.root));
        let add = (!locked).then(|| self.adds(place, blank));
        let label = field.label.clone();
        let mut block = self.heading(&field, add, window, cx);
        for (index, key) in keys.into_iter().enumerate() {
            let here = place.item(index, key);
            let slot = Slot {
                place: here.clone(),
                schema: schema.clone(),
                value: items.get(index).filter(|item| !item.is_null()).cloned(),
                set: self.set(&here),
                empty: Some(Value::String(String::new())),
                required: false,
            };
            let own = self.field(&here, format!("{label} {}", index + 1), cx).hide_label();
            let control = self.item(slot, own, window, cx);
            block = block.child(
                row()
                    .min_w_0()
                    .gap(px(6.0))
                    .child(div().flex_1().min_w_0().child(control))
                    .children(self.moves(place, &here, index, items.len(), locked, cx)),
            );
        }
        block.into_any_element()
    }

    /// An item's Move up, Move down and Remove.
    fn moves(&self, list: &Place, item: &Place, index: usize, items: usize, locked: bool, cx: &App) -> Vec<IconButton> {
        if locked {
            return Vec::new();
        }
        let name = phrase(cx, "schemaForm.item", &[("place", (index + 1).into())]);
        let button = |part: &'static str, icon| {
            let action = word(cx, &format!("schemaForm.{part}"));
            let words = [("action", action.into()), ("item", (&name).into())];
            IconButton::new(item.part(part), icon, phrase(cx, "schemaForm.itemAction", &words))
        };
        let moved = |button: IconButton, shut: bool, why: &str, to: usize| {
            let (form, at) = (self.form.clone(), list.at.clone());
            button
                .reason(shut.then(|| word(cx, why)))
                .on_click(move |_, _, cx| form.update(cx, |form, cx| form.move_item(&at, index, to, cx)))
        };
        let (form, at) = (self.form.clone(), list.at.clone());
        let remove = button("remove", icons::X)
            .on_click(move |_, _, cx| form.update(cx, |form, cx| form.remove_item(&at, index, cx)));
        if items < 2 {
            return vec![remove];
        }
        vec![
            moved(
                button("moveUp", icons::ARROW_UP),
                index == 0,
                "schemaForm.first",
                index.saturating_sub(1),
            ),
            moved(
                button("moveDown", icons::ARROW_DOWN),
                index + 1 == items,
                "schemaForm.last",
                index + 1,
            ),
            remove,
        ]
    }

    /// A block's name, Add and description over what it holds.
    fn heading(&self, field: &Field, add: Option<Click>, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        col()
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .child(head(field, None, add, window, cx))
            .children(field.description.clone().map(|words| {
                div()
                    .mt(px(-4.0))
                    .text_role(&t, TextRole::Xs)
                    .paint(t.paint("schema-form.base.rest.help"))
                    .child(words)
            }))
    }

    /// Keys and values of the user's own, a row each.
    fn map(
        &self,
        place: &Place,
        schema: &Value,
        field: Field,
        locked: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = tokens(window, cx);
        let blank = blank_of(schema);
        let rows = self.form.update(cx, |form, _| form.rows(&place.at, blank.as_ref()));
        let repeated = repeated_keys(&rows);
        let update: Rc<dyn Fn(Vec<MapRow>, &mut App)> = {
            let (form, at) = (self.form.clone(), place.at.clone());
            Rc::new(move |rows, cx| form.update(cx, |form, cx| form.set_rows(&at, rows, blank.as_ref(), cx)))
        };
        let add: Option<Click> = (!locked).then(|| {
            let (form, rows, update) = (self.form.clone(), rows.clone(), update.clone());
            Rc::new(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                let mut rows = rows.clone();
                rows.push(form.update(cx, |form, _| form.new_row()));
                update(rows, cx);
            }) as Click
        });
        let (label, flagged) = (field.label.clone(), !field.issues.is_empty());
        let key_column = || div().flex_grow(2.0).flex_shrink(1.0).flex_basis(px(0.0)).min_w_0();
        let value_column = || div().flex_grow(3.0).flex_shrink(1.0).flex_basis(px(0.0)).min_w_0();
        let end = t.density("control");
        let caption = |id: &str| {
            div()
                .text_role(&t, TextRole::Help)
                .text_color(t.color("muted-foreground"))
                .child(word(cx, &format!("schemaForm.{id}")))
        };
        let captions = (!rows.is_empty()).then(|| {
            row()
                .gap(px(6.0))
                .child(key_column().child(caption("key")))
                .child(value_column().child(caption("value")))
                .when(!locked, |c| c.child(div().flex_none().w(end)))
        });
        let mut block = self.heading(&field, add, window, cx).children(captions);
        for (index, one) in rows.iter().enumerate() {
            let twice = repeated.contains(&one.id);
            let settled = !one.key.is_empty() && !twice;
            // a row whose key is not settled holds its value apart, at a place no issue reaches
            let here = Place {
                at: match settled {
                    true => place.key(&one.key).at,
                    false => format!("{}/#{}", place.at, one.id),
                },
                id: format!("{}/#{}", place.id, one.id).into(),
            };
            let change = {
                let (rows, update) = (rows.clone(), update.clone());
                move |turn: &dyn Fn(&mut MapRow), cx: &mut App| {
                    let mut rows = rows.clone();
                    turn(&mut rows[index]);
                    update(rows, cx);
                }
            };
            let nth = |id: &str| {
                let args = [("field", (&label).into()), ("row", (index + 1).into())];
                phrase(cx, &format!("schemaForm.{id}"), &args)
            };
            let mut key = Field::new(here.part("key"), nth("mapKey")).hide_label();
            if twice && flagged {
                key.issues = vec![Issue::critical("")];
                key.issue_placement = crate::IssuePlacement::Edge;
            }
            let rekey = change.clone();
            let key = FormText {
                field: key,
                text: one.key.clone().into(),
                placeholder: SharedString::default(),
                area: false,
                mono: true,
                size: if self.inline { ControlSize::Sm } else { ControlSize::Md },
                read_only: locked,
                typed: Rc::new(move |text, _, cx| rekey(&|row| row.key = text.to_string(), cx)),
            };
            let slot = Slot {
                place: here.clone(),
                schema: schema.clone(),
                value: one.value.clone(),
                set: Rc::new(move |value, _, cx| change(&|row| row.value = value.clone(), cx)),
                empty: None,
                required: false,
            };
            let own = self.field(&here, nth("mapValue"), cx).hide_label();
            let remove = (!locked).then(|| {
                let words = match settled {
                    true => {
                        let args = [("field", (&label).into()), ("key", one.key.as_str().into())];
                        phrase(cx, "schemaForm.removeEntry", &args)
                    }
                    false => nth("removeRow"),
                };
                let (rows, update) = (rows.clone(), update.clone());
                IconButton::new(here.part("remove"), icons::X, words).on_click(move |_, _, cx| {
                    let mut rows = rows.clone();
                    rows.remove(index);
                    update(rows, cx);
                })
            });
            let value = self.item(slot, own, window, cx);
            block = block.child(
                row()
                    .min_w_0()
                    .gap(px(6.0))
                    .child(key_column().child(key))
                    .child(value_column().child(value))
                    .children(remove),
            );
        }
        block.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn choices(
        &self,
        place: &Place,
        schema: &Value,
        items: Vec<Value>,
        field: Field,
        locked: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let choices = get(schema, "enum")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let boxes = choices.into_iter().enumerate().map(|(i, choice)| {
            let (set, items) = (self.set(place), items.clone());
            let (form, at) = (self.form.clone(), place.at.clone());
            let id = ElementId::from((ElementId::from(place.id.clone()), i.to_string()));
            div().flex_none().child(
                CheckboxField::new(id, shown(&choice))
                    .checked(items.contains(&choice))
                    .disabled(locked)
                    .on_change(move |on, window, cx| {
                        let mut items = items.clone();
                        items.retain(|item| *item != choice);
                        if *on {
                            items.push(choice.clone());
                        }
                        set(Some(Value::Array(items)), window, cx);
                        form.update(cx, |form, cx| form.touch(&at, cx));
                    }),
            )
        });
        let boxes: Vec<_> = boxes.collect();
        self.heading(&field, None, window, cx)
            // a box's own padding lies outside the row
            .child(row().flex_wrap().mx(px(-8.0)).children(boxes))
            .into_any_element()
    }
}

fn wide_text(kind: Kind) -> bool {
    matches!(kind, Kind::LongText | Kind::Json)
}

/// A nested object's title as it stands in its box's edge.
fn legend(field: &Field, t: &Tokens, cx: &App) -> Div {
    let star = field.required && field.required_mark == RequiredMark::Star;
    row()
        .min_w_0()
        .gap(px(8.0))
        .child(
            row()
                .min_w_0()
                .gap(px(4.0))
                .map(|l| match field.mono_label {
                    true => l.code_role(t, TextRole::Label),
                    false => l.text_role(t, TextRole::Label),
                })
                .paint(t.paint("schema-form.base.rest.label"))
                .child(div().min_w_0().truncate().child(field.label.clone()))
                .when(star, |l| {
                    l.child(div().paint(t.paint("text-field.base.rest.requiredStar")).child("*"))
                }),
        )
        .when(field.required && !star, |l| {
            l.child(
                div()
                    .text_role(t, TextRole::Help)
                    .paint(t.paint("text-field.base.rest.requiredWord"))
                    .child(word(cx, "schemaForm.required")),
            )
        })
        .children(field.hint.clone().map(|key| {
            div()
                .flex_none()
                .code_role(t, TextRole::Help)
                .paint(t.paint("text-field.base.rest.hint"))
                .child(key)
        }))
}
