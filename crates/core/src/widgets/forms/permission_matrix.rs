//! Permission matrix (sokkel-ui `PermissionMatrix`): roles and permissions as a grid of checkboxes.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Entity, Pixels, Role, SharedString, Window, div, prelude::*, px};

use crate::parts::home_focus;
use crate::widgets::frame::own_width;
use crate::{
    Cell, CellFill, Checkbox, Column, ColumnAlign, ControlSize, PaintExt, Select, SelectOption, Table, TextExt,
    TextRole, Tokens, Tooltip, col, dot, icons, phrase, probe, row, tokens, word,
};

/// The width of the permissions and of one role below which the matrix shows one role at a time.
const PERMISSIONS: f32 = 176.0;
const ROLE: f32 = 112.0;

/// One role, which is a column of the matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct MatrixRole {
    id: SharedString,
    label: SharedString,
    code: Option<SharedString>,
    note: Option<SharedString>,
    locked: bool,
}

impl MatrixRole {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            code: None,
            note: None,
            locked: false,
        }
    }

    /// The code of the role, below its label if the two are different.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// A muted line below the label, such as the number of members with the role.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Whether the role is built in. Its column has a lock, and the user cannot change it.
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    fn own_code(&self) -> Option<&SharedString> {
        self.code.as_ref().filter(|code| **code != self.label)
    }

    /// The lines below the label.
    fn lines(&self) -> usize {
        usize::from(self.own_code().is_some()) + usize::from(self.note.is_some())
    }
}

/// One permission, which is a row of the matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct MatrixPermission {
    id: SharedString,
    label: SharedString,
    code: Option<SharedString>,
    description: Option<SharedString>,
}

impl MatrixPermission {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            code: None,
            description: None,
        }
    }

    /// The key of the permission, in the code face beside its label. It does not show on a phone.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }
}

/// Rows with a title: all the permissions for one kind of thing.
#[derive(Clone, Debug, PartialEq)]
pub struct MatrixGroup {
    id: SharedString,
    label: SharedString,
    permissions: Vec<MatrixPermission>,
}

impl MatrixGroup {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        permissions: impl IntoIterator<Item = MatrixPermission>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            permissions: permissions.into_iter().collect(),
        }
    }
}

/// The permissions of each role, by their ids. A copy shares its content until one of the two changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grants(Rc<HashMap<SharedString, HashSet<SharedString>>>);

impl Grants {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the permissions of a role.
    pub fn role<I: Into<SharedString>>(
        mut self,
        role: impl Into<SharedString>,
        permissions: impl IntoIterator<Item = I>,
    ) -> Self {
        let permissions = permissions.into_iter().map(Into::into).collect();
        Rc::make_mut(&mut self.0).insert(role.into(), permissions);
        self
    }

    pub fn has(&self, role: &str, permission: &str) -> bool {
        self.0.get(role).is_some_and(|held| held.contains(permission))
    }

    /// Gives a permission to a role, or takes it away.
    pub fn set(&mut self, role: &SharedString, permission: &SharedString, granted: bool) {
        let held = Rc::make_mut(&mut self.0).entry(role.clone()).or_default();
        if granted {
            held.insert(permission.clone());
        } else {
            held.remove(permission);
        }
    }
}

/// The number of cells that differ between two sets of grants, for these roles and groups.
pub fn count_changes(value: &Grants, saved: &Grants, roles: &[MatrixRole], groups: &[MatrixGroup]) -> usize {
    let permissions = || groups.iter().flat_map(|group| &group.permissions);
    let differs = |role: &MatrixRole, permission: &MatrixPermission| {
        value.has(&role.id, &permission.id) != saved.has(&role.id, &permission.id)
    };
    roles
        .iter()
        .map(|role| permissions().filter(|permission| differs(role, permission)).count())
        .sum()
}

/// The press on one cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantChange {
    pub role: SharedString,
    pub permission: SharedString,
    pub granted: bool,
}

type Hear = Rc<dyn Fn(&GrantChange, &mut Window, &mut App)>;

/// Roles and permissions as a grid of checkboxes, with a column for each role and a row for each permission. The rows
/// are in groups. The head of a group counts the permissions that each role has in it, and folds the group.
///
/// With [`Self::saved`], each checkbox that differs from the saved grants has a mark. In a container that is too narrow
/// for all the roles, the matrix shows one role at a time, with a list above to choose it.
#[derive(IntoElement)]
pub struct PermissionMatrix {
    id: ElementId,
    label: SharedString,
    roles: Vec<MatrixRole>,
    groups: Rc<Vec<MatrixGroup>>,
    value: Grants,
    saved: Option<Grants>,
    change: Option<Hear>,
}

impl PermissionMatrix {
    /// `label` tells what the matrix is about, for a screen reader.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        roles: impl IntoIterator<Item = MatrixRole>,
        groups: impl Into<Rc<Vec<MatrixGroup>>>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            roles: roles.into_iter().collect(),
            groups: groups.into(),
            value: Grants::default(),
            saved: None,
            change: None,
        }
    }

    /// The permissions that each role has now. The app keeps them, and changes them in [`Self::on_change`].
    pub fn value(mut self, value: Grants) -> Self {
        self.value = value;
        self
    }

    /// The last saved grants. A cell that differs from them has a mark.
    pub fn saved(mut self, saved: impl Into<Option<Grants>>) -> Self {
        self.saved = saved.into();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&GrantChange, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// One row of the table: a permission by its place in the groups.
struct Line {
    groups: Rc<Vec<MatrixGroup>>,
    group: usize,
    at: usize,
}

impl Line {
    fn group(&self) -> &MatrixGroup {
        &self.groups[self.group]
    }

    fn permission(&self) -> &MatrixPermission {
        &self.group().permissions[self.at]
    }
}

struct Held {
    /// The one role that shows in a narrow container.
    picked: Option<SharedString>,
    groups: Rc<Vec<MatrixGroup>>,
    lines: Rc<Vec<Line>>,
}

fn lines(groups: &Rc<Vec<MatrixGroup>>) -> Rc<Vec<Line>> {
    let places = groups
        .iter()
        .enumerate()
        .flat_map(|(group, each)| (0..each.permissions.len()).map(move |at| (group, at)));
    let line = |(group, at)| Line {
        groups: groups.clone(),
        group,
        at,
    };
    Rc::new(places.map(line).collect())
}

/// The grants that the cells are drawn from.
#[derive(Clone)]
struct Cells {
    value: Grants,
    saved: Option<Grants>,
    change: Option<Hear>,
}

impl Cells {
    fn changed(&self, role: &str, permission: &str) -> bool {
        self.saved
            .as_ref()
            .is_some_and(|saved| self.value.has(role, permission) != saved.has(role, permission))
    }

    fn draw(&self, role: &MatrixRole, permission: &MatrixPermission, window: &mut Window, cx: &mut App) -> Cell {
        let t = tokens(window, cx);
        let names = [
            ("permission", (&permission.label).into()),
            ("role", (&role.label).into()),
        ];
        let square = Checkbox::new(
            (ElementId::from("grant"), role.id.clone()),
            phrase(cx, "permissionMatrix.toggle", &names),
        )
        .checked(self.value.has(&role.id, &permission.id))
        .read_only(role.locked);
        let square = match self.change.clone().filter(|_| !role.locked) {
            Some(change) => {
                let (role, permission) = (role.id.clone(), permission.id.clone());
                square.on_change(move |granted, window, cx| {
                    let change_now = GrantChange {
                        role: role.clone(),
                        permission: permission.clone(),
                        granted: *granted,
                    };
                    change(&change_now, window, cx);
                })
            }
            None => square,
        };
        let mark = self.changed(&role.id, &permission.id).then(|| {
            let words = word(cx, "permissionMatrix.changed");
            let mark = div()
                .id("changed")
                .role(Role::Image)
                .aria_label(words.clone())
                .child(dot(t.px(6.0), t.color("warning")))
                .child(probe(words.clone()));
            let mark = Tooltip::new(words).on("changed", false, mark, window, cx);
            div().absolute().top(t.px(-2.0)).right(t.px(-6.0)).child(mark)
        });
        Cell::element(
            row()
                .relative()
                .p(t.px(4.0))
                .child(div().when(role.locked, |el| el.opacity(0.6)).child(square))
                .children(mark),
        )
    }
}

/// The height of a head with the label of a role and `lines` below it.
fn head_height(lines: usize, t: &Tokens) -> Pixels {
    let line = |role| px(t.role(role).line_height);
    t.px(12.0) + line(TextRole::ColumnHead) + line(TextRole::Xs) * lines as f32
}

fn draw_head(role: &MatrixRole, window: &mut Window, cx: &mut App) -> AnyElement {
    let t = tokens(window, cx);
    let lock = role.locked.then(|| {
        let words = word(cx, "permissionMatrix.builtIn");
        let lock = div()
            .id("built-in")
            .role(Role::Image)
            .aria_label(words.clone())
            .flex_none()
            .child(icons::LOCK.size(t.px(12.0)).ink(t.color("faint")))
            .child(probe(words.clone()));
        Tooltip::new(words).on("built-in", false, lock, window, cx)
    });
    let quiet = |el: gpui::Div| el.max_w_full().truncate().text_color(t.color("muted-foreground"));
    col()
        .min_w_0()
        .items_center()
        .child(
            row()
                .max_w_full()
                .justify_center()
                .gap(t.px(4.0))
                .children(lock)
                .child(div().min_w_0().truncate().child(role.label.clone())),
        )
        .children(
            role.own_code()
                .map(|code| quiet(div()).code_role(&t, TextRole::Xs).child(code.clone())),
        )
        .children(
            role.note
                .as_ref()
                .map(|note| quiet(div()).text_role(&t, TextRole::Xs).child(note.clone())),
        )
        .into_any_element()
}

fn draw_permission(permission: &MatrixPermission, window: &mut Window, cx: &mut App) -> Cell {
    let t = tokens(window, cx);
    let code = permission.code.clone().filter(|_| !t.phone).map(|code| {
        div()
            .min_w_0()
            .truncate()
            .code_role(&t, TextRole::Xs)
            .text_color(t.color("faint"))
            .child(code)
    });
    let description = permission.description.clone().map(|words| {
        div()
            .truncate()
            .text_role(&t, TextRole::Xs)
            .text_color(t.color("muted-foreground"))
            .child(words)
    });
    Cell::element(
        col()
            .min_w_0()
            .child(
                row()
                    .min_w_0()
                    .items_baseline()
                    .gap(t.px(8.0))
                    .child(div().min_w_0().truncate().child(permission.label.clone()))
                    .children(code),
            )
            .children(description),
    )
}

impl RenderOnce for PermissionMatrix {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        // the list of roles goes when the container gets wider
        let home = home_focus(self.id.clone(), window, cx);
        let held = window.use_keyed_state((self.id.clone(), "matrix"), cx, |_, _| Held {
            picked: None,
            lines: lines(&self.groups),
            groups: self.groups.clone(),
        });
        held.update(cx, |held, _| {
            if !Rc::ptr_eq(&held.groups, &self.groups) && held.groups != self.groups {
                (held.groups, held.lines) = (self.groups.clone(), lines(&self.groups));
            }
        });
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let all = t.px(PERMISSIONS + ROLE * self.roles.len() as f32);
        let one = self.roles.len() > 1 && width.is_some_and(|width| width < all);
        let picked = held.read(cx).picked.clone();
        let picked = picked.and_then(|id| self.roles.iter().position(|role| role.id == id));
        let picked = picked.unwrap_or(0);
        let bar = one.then(|| self.role_bar(picked, &held, &t, cx));
        let shown = match one {
            true => &self.roles[picked..=picked],
            false => &self.roles[..],
        };
        let cells = Cells {
            value: self.value,
            saved: self.saved,
            change: self.change,
        };
        let name = Column::drawn(
            "permission",
            word(cx, "permissionMatrix.permission"),
            |line: &Line, window, cx| draw_permission(line.permission(), window, cx),
        );
        let columns = [name.share(t.px(PERMISSIONS), 1.0).fixed()]
            .into_iter()
            .chain(shown.iter().map(|role| role_column(role, &cells, &t)));
        let columns: Vec<_> = columns.collect();
        let titles: HashMap<SharedString, SharedString> = self
            .groups
            .iter()
            .map(|group| (group.id.clone(), group.label.clone()))
            .collect();
        let table = Table::new(
            (self.id.clone(), "table"),
            self.label,
            held.read(cx).lines.clone(),
            |line: &Line| format!("{}/{}", line.group().id, line.permission().id).into(),
            columns,
        )
        .named(|line| line.permission().label.clone())
        .group_by(|line| line.group().id.clone())
        .group_label(move |id| titles.get(id).unwrap_or(id).clone())
        .auto_rows()
        .bar(false)
        .no_hover()
        .unframed()
        .stack_below(None)
        // no wider than its columns
        .min_width(None)
        .fixed_columns();
        col()
            .id(self.id)
            .track_focus(&home)
            .relative()
            .w_full()
            .min_w(t.px(240.0))
            .min_h_0()
            .max_h_full()
            .overflow_hidden()
            .border_1()
            .corner(&t, "surface")
            .border_color(t.color("border-strong"))
            .bg(t.color("card"))
            .child(ruler)
            .children(bar)
            .child(table)
    }
}

impl PermissionMatrix {
    /// The list above the table with which the user chooses the one role that shows.
    fn role_bar(&self, picked: usize, held: &Entity<Held>, t: &Tokens, cx: &App) -> impl IntoElement + use<> {
        let words = word(cx, "permissionMatrix.role");
        let options: Vec<_> = self
            .roles
            .iter()
            .map(|role| SelectOption::new(role.id.clone(), role.label.clone()))
            .collect();
        let held = held.clone();
        row()
            .flex_none()
            .gap(t.px(8.0))
            .border_b_1()
            .border_color(t.color("border"))
            .px(t.density("panel-pad"))
            .py(t.px(8.0))
            .child(
                div()
                    .text_role(t, TextRole::ColumnHead)
                    .text_color(t.color("table-head-ink"))
                    .child(words.clone()),
            )
            .child(
                Select::new((self.id.clone(), "role"), words, options)
                    .value(Some(self.roles[picked].id.clone()))
                    .size(ControlSize::Sm)
                    .on_change(move |id: &SharedString, _, cx| {
                        held.update(cx, |held, cx| {
                            held.picked = Some(id.clone());
                            cx.notify();
                        });
                    }),
            )
    }
}

/// The permissions of a group that a role has, in the head of the group.
#[derive(IntoElement)]
struct HeldCount {
    granted: usize,
    total: usize,
}

impl RenderOnce for HeldCount {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let counts = [("granted", self.granted.into()), ("total", self.total.into())];
        div()
            .text_role(&t, TextRole::Xs)
            .text_color(t.color("muted-foreground"))
            .child(phrase(cx, "permissionMatrix.held", &counts))
    }
}

fn role_column(role: &MatrixRole, cells: &Cells, t: &Tokens) -> Column<Line> {
    let id = SharedString::from(format!("role:{}", role.id));
    let color = t.color("warning");
    let (drawn, own) = (cells.clone(), role.clone());
    let (filled, fill_role) = (cells.clone(), role.id.clone());
    let (counted, count_role) = (cells.value.clone(), role.id.clone());
    let head = role.clone();
    Column::drawn(id, role.label.clone(), move |line: &Line, window, cx| {
        drawn.draw(&own, line.permission(), window, cx)
    })
    .width(t.px(ROLE))
    .fixed()
    .align(ColumnAlign::Center)
    .fill(move |line| {
        filled
            .changed(&fill_role, &line.permission().id)
            .then_some(CellFill { color, solid: false })
    })
    .aggregate(move |lines| {
        let granted = lines
            .iter()
            .filter(|line| counted.has(&count_role, &line.permission().id))
            .count();
        let total = lines.len();
        Cell::element(HeldCount { granted, total })
    })
    .draw_head(head_height(role.lines(), t), move |window, cx| {
        draw_head(&head, window, cx)
    })
}
