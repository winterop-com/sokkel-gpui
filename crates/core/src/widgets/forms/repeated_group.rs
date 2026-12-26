//! Repeated group (sokkel-design `parts/repeated-group`): the same fields for each of a number of things, with a box
//! for each thing.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, Role, SharedString, Window, div, prelude::*, px};

use crate::widgets::{button::Click, sortable::Moves};
use crate::{
    Button, ControlSize, Field, Fielded, IconButton, IssuePlacement, Moved, PaintExt, RequiredMark, Sorting, TextExt,
    TextRole, Weight, col, focus, icons, parts::keep_focus, phrase, probe, row, spinner, tokens, word,
};

#[derive(IntoElement)]
pub struct RepeatedGroup {
    field: Field,
    focus: Option<FocusHandle>,
    rows: Vec<(ElementId, AnyElement)>,
    add: Option<Click>,
    remove: Option<Rc<dyn Fn(&usize, &mut Window, &mut App)>>,
    moves: Option<Moves>,
    min: usize,
    max: Option<usize>,
    read_only: bool,
    drags: bool,
}

impl Fielded for RepeatedGroup {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl RepeatedGroup {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label),
            focus: None,
            rows: Vec::new(),
            add: None,
            remove: None,
            moves: None,
            min: 0,
            max: None,
            read_only: false,
            drags: false,
        }
    }

    /// The focus handle of the title, for a part that moves the focus there, as the issue count of a form does. Tab
    /// does not stop at it.
    pub fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Adds a row: its key, which stays the same when the row moves, and its fields.
    pub fn row(mut self, key: impl Into<ElementId>, fields: impl IntoElement) -> Self {
        self.rows.push((key.into(), fields.into_any_element()));
        self
    }

    /// Adds the Add button, which shows while there are fewer rows than the maximum.
    pub fn on_add(mut self, add: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }

    /// Adds a Remove button to each row, which shows while there are more rows than the minimum. Called with the place
    /// of the row.
    pub fn on_remove(mut self, remove: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }

    /// Adds Move up and Move down to each row, while there is more than one.
    pub fn on_move(mut self, moves: impl Fn(&Moved, &mut Window, &mut App) + 'static) -> Self {
        self.moves = Some(Rc::new(moves));
        self
    }

    /// Adds a grip before each row that can move. The user drags the row by it, or moves the row with the arrow keys.
    pub fn drags(mut self) -> Self {
        self.drags = true;
        self
    }

    pub fn min(mut self, rows: usize) -> Self {
        self.min = rows;
        self
    }

    pub fn max(mut self, rows: impl Into<Option<usize>>) -> Self {
        self.max = rows.into();
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

/// The head over a list's rows: its name, the mark for what is wrong with it as a whole, and Add.
pub(super) fn head(
    field: &Field,
    focus: Option<FocusHandle>,
    add: Option<Click>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let t = tokens(window, cx);
    let paint = |piece: &str| t.paint(&format!("repeated-group.base.rest.{piece}"));
    let required = word(cx, "repeatedGroup.required");
    let square = t.density("control-sm");
    let marked = !field.issues.is_empty() && field.issue_placement == IssuePlacement::Mark;
    row()
        .min_h(square)
        .gap(px(8.0))
        .child(
            row()
                .id((field.id.clone(), "title"))
                .min_w_0()
                .gap(px(4.0))
                .map(|l| match field.mono_label {
                    true => l.code_role(&t, TextRole::Action),
                    false => l.text_role(&t, TextRole::Action),
                })
                .when_some(focus, |l, focus| l.track_focus(&focus))
                .child(div().min_w_0().truncate().child(field.label.clone()))
                .when(field.required && field.required_mark == RequiredMark::Star, |l| {
                    l.child(
                        div()
                            .id("required")
                            .role(Role::Label)
                            .aria_label(required.clone())
                            .flex_none()
                            .paint(paint("requiredStar"))
                            .child("*"),
                    )
                }),
        )
        .when(field.required && field.required_mark == RequiredMark::Word, |h| {
            h.child(
                div()
                    .flex_none()
                    .text_role(&t, TextRole::Help)
                    .paint(paint("requiredWord"))
                    .child(required),
            )
        })
        .children(field.hint.clone().map(|key| {
            div()
                .flex_none()
                .code_role(&t, TextRole::Help)
                .paint(t.paint("text-field.base.rest.hint"))
                .child(key)
        }))
        .when(marked, |h| h.child(div().flex_none().child(field.mark(square, &t))))
        .children(field.busy.then(|| {
            div()
                .flex_none()
                .paint(t.paint("text-field.base.rest.spinner"))
                .child(spinner((field.id.clone(), "busy"), px(14.0)))
        }))
        .children(add.map(|add| {
            div().flex_none().ml_auto().child(
                Button::new((field.id.clone(), "add"), word(cx, "repeatedGroup.add"))
                    .ghost()
                    .size(ControlSize::Sm)
                    .icon(icons::PLUS)
                    .on_click(move |event, window, cx| add(event, window, cx)),
            )
        }))
}

impl RenderOnce for RepeatedGroup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |piece: &str| t.paint(&format!("repeated-group.base.rest.{piece}"));
        let field = self.field;
        let count = self.rows.len();
        let takes = !(self.read_only || field.shut() || field.busy);
        let add = self.add.filter(|_| takes && self.max.is_none_or(|max| count < max));
        let remove = self.remove.filter(|_| takes && count > self.min);
        let moves = self.moves.filter(|_| takes && count > 1);
        let head = head(&field, self.focus, add, window, cx);

        // a row removed leaves the focus to the Remove of the one after it, else of the one before
        let around = focus((field.id.clone(), "group"), window, cx).handle;
        let removes: Vec<_> = self
            .rows
            .iter()
            .map(|(key, _)| focus((field.id.clone(), format!("remove {key}")), window, cx).handle)
            .collect();
        let next = window.use_keyed_state((field.id.clone(), "next"), cx, |_, _| None::<FocusHandle>);
        if let Some(at) = removes.iter().position(|own| own.is_focused(window)) {
            let after = removes.get(at + 1).or(at.checked_sub(1).map(|before| &removes[before]));
            next.update(cx, |next, _| *next = after.cloned());
        }
        let to = next.read(cx).clone();
        let to = to.filter(|to| remove.is_some() && removes.contains(to));
        keep_focus(
            (field.id.clone(), "kept"),
            &around,
            to.as_ref().unwrap_or(&around),
            window,
            cx,
        );

        let quiet = paint("moveUp").ink;
        let names: Vec<_> = (1..=count)
            .map(|place| phrase(cx, "repeatedGroup.item", &[("place", place.into())]))
            .collect();
        let keys: Vec<SharedString> = self.rows.iter().map(|(key, _)| key.to_string().into()).collect();
        let sorting = moves.clone().filter(|_| self.drags).map(|moves| {
            let rows = keys.iter().cloned().zip(names.clone());
            Sorting::new((field.id.clone(), "rows"), rows, window, cx)
                .on_move(move |moved, window, cx| moves(moved, window, cx))
        });
        let rows = self.rows.into_iter().enumerate().map(|(i, (key, fields))| {
            let name = names[i].clone();
            let action = |id: &str| {
                let action = word(cx, &format!("repeatedGroup.{id}"));
                let named = [("action", action.as_ref().into()), ("item", name.as_ref().into())];
                (action.clone(), phrase(cx, "repeatedGroup.itemAction", &named))
            };
            let arrows = moves.clone().map(|moves| {
                let arrow = |id: &'static str, icon, shut: bool, why: &str, to: usize| {
                    let (moves, key) = (moves.clone(), keys[i].clone());
                    IconButton::new(id, icon, action(id).1)
                        .ink(quiet)
                        .reason(shut.then(|| word(cx, why)))
                        .on_click(move |_, window, cx| {
                            let id = key.clone();
                            moves(&Moved { id, from: i, to }, window, cx);
                        })
                };
                [
                    arrow(
                        "moveUp",
                        icons::ARROW_UP,
                        i == 0,
                        "repeatedGroup.first",
                        i.wrapping_sub(1),
                    ),
                    arrow(
                        "moveDown",
                        icons::ARROW_DOWN,
                        i + 1 == count,
                        "repeatedGroup.last",
                        i + 1,
                    ),
                ]
            });
            let remove = remove.clone().map(|remove| {
                let (words, named) = action("remove");
                Button::new("remove", words)
                    .named(named)
                    .ghost()
                    .size(ControlSize::Sm)
                    .ink(quiet)
                    .icon(icons::X)
                    .focus(removes[i].clone())
                    .on_click(move |_, window, cx| remove(&i, window, cx))
            });
            let fields = col()
                .id(key)
                .role(Role::Group)
                .aria_label(name.clone())
                .min_w_0()
                .p(px(12.0))
                .gap(px(12.0))
                .border_1()
                .rounded(t.radius("surface"))
                .paint(paint("row"))
                .child(
                    row()
                        .my(px(-4.0))
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_role(&t, TextRole::Xs)
                                .weight(&t, Weight::Medium)
                                .paint(paint("itemName"))
                                .child(name),
                        )
                        .child(row().ml_auto().children(arrows.into_iter().flatten()).children(remove)),
                )
                .child(fields);
            match &sorting {
                None => fields.into_any_element(),
                Some(sorting) => {
                    let grip = sorting.grip(i, window, cx);
                    let fields = div()
                        .flex_1()
                        .min_w_0()
                        .when(sorting.moving(i, cx), |r| r.opacity(0.4))
                        .child(fields);
                    let row = div().flex().items_start().w_full().min_w_0().gap(px(4.0));
                    sorting
                        .item(i, row.child(div().flex_none().mt(px(12.0)).child(grip)).child(fields))
                        .into_any_element()
                }
            }
        });
        let mut rows: Vec<_> = rows.map(Some).collect();
        let rows = match &sorting {
            None => col()
                .children(rows.into_iter().flatten())
                .gap(px(8.0))
                .into_any_element(),
            Some(sorting) => {
                let order = sorting.order(cx).into_iter();
                let rows: Vec<_> = order.filter_map(|at| rows[at].take()).collect();
                sorting.area(col().gap(px(8.0)).children(rows), cx).into_any_element()
            }
        };
        // what is said under any field, under the rows
        let mut under = field.clone();
        under.hide_label = true;
        under.description = None;
        under.busy = false;
        if under.issue_placement == IssuePlacement::Mark {
            under.issues.clear();
        }
        let says = !under.issues.is_empty() || under.help.is_some() || under.fallback.is_some();
        let rows = div().relative().w_full().min_w_0().when(count > 0, |r| r.child(rows));
        let rows = (count > 0 || says).then(|| under.frame(rows, None, window, cx));
        let group = col()
            .id(field.id.clone())
            .track_focus(&around)
            .role(Role::Group)
            .aria_label(field.label.clone())
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .child(head)
            .children(field.description.clone().map(|words| {
                div()
                    .mt(px(-4.0))
                    .text_role(&t, TextRole::Help)
                    .paint(paint("description"))
                    .child(words)
            }))
            .children(rows)
            .child(probe(field.label.clone()));
        field.explain(div().w_full().min_w_0().child(group), window, cx)
    }
}
