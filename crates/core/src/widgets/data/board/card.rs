//! The card of a board: one work item, and the copy of it that follows the pointer.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, CursorStyle, Div, ElementId, ImageSource, MouseButton, Pixels, Render, Role,
    SharedString, Window, div, prelude::*, px,
};

use super::super::pieces::{Lettering, tool, whole};
use super::super::{KindColor, kind_of, press};
use super::{BoardDrag, CARD, Plan};
use crate::widgets::{button::Click, field::halo};
use crate::{
    Align, AvatarSize, Day, Focus, Icon, Menu, MenuItem, PaintExt, PersonAvatar, TextExt, TextRole, Tokens, Tooltip,
    col, icons, phrase, ring, row, tokens, word,
};

/// One work item on a [`super::Board`].
#[derive(Clone)]
pub struct BoardCard {
    pub(super) id: SharedString,
    code: Option<SharedString>,
    title: SharedString,
    labels: Vec<(SharedString, KindColor)>,
    assignee: Option<SharedString>,
    assignee_color: Option<KindColor>,
    assignee_image: Option<ImageSource>,
    due: Option<Day>,
    done: bool,
    comments: usize,
    checklist: Option<(usize, usize)>,
    selected: bool,
    select: Option<Click>,
    menu: Vec<MenuItem>,
    title_lines: usize,
    pub(super) locked: bool,
}

impl BoardCard {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            code: None,
            title: title.into(),
            labels: Vec::new(),
            assignee: None,
            assignee_color: None,
            assignee_image: None,
            due: None,
            done: false,
            comments: 0,
            checklist: None,
            selected: false,
            select: None,
            menu: Vec::new(),
            title_lines: 3,
            locked: false,
        }
    }

    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// Adds a label after the others. Its color comes from its name.
    pub fn label(self, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        let color = kind_of(&name);
        self.colored_label(name, color)
    }

    pub fn colored_label(mut self, name: impl Into<SharedString>, color: KindColor) -> Self {
        self.labels.push((name.into(), color));
        self
    }

    pub fn assignee(mut self, name: impl Into<SharedString>) -> Self {
        self.assignee = Some(name.into());
        self
    }

    /// The assignee's own color, in place of the color from their name.
    pub fn assignee_color(mut self, color: KindColor) -> Self {
        self.assignee_color = Some(color);
        self
    }

    pub fn assignee_image(mut self, image: impl Into<ImageSource>) -> Self {
        self.assignee_image = Some(image.into());
        self
    }

    /// The due date. It is critical after that day, and a warning on that day.
    pub fn due(mut self, due: Day) -> Self {
        self.due = Some(due);
        self
    }

    /// The item is complete, so its due date is never overdue.
    pub fn done(mut self, done: bool) -> Self {
        self.done = done;
        self
    }

    pub fn comments(mut self, count: usize) -> Self {
        self.comments = count;
        self
    }

    pub fn checklist(mut self, done: usize, total: usize) -> Self {
        self.checklist = Some((done, total)).filter(|(_, total)| *total > 0);
        self
    }

    /// Whether the item is open now.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Opens the item. The full card is one control.
    pub fn on_select(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(open));
        self
    }

    /// The menu of the more button in the head.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// The maximum number of lines for the title, 1 to 4. A longer title is cut.
    pub fn title_lines(mut self, lines: usize) -> Self {
        self.title_lines = lines.clamp(1, 4);
        self
    }

    /// Whether the user cannot move the card.
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    /// What it is called: its code, else its title.
    pub(super) fn name(&self) -> SharedString {
        self.code.clone().unwrap_or_else(|| self.title.clone())
    }

    fn frame(&self, t: &Tokens) -> Div {
        let state = if self.selected { "selected" } else { "rest" };
        let look = t.paint(&format!("board.base.{state}.card"));
        let radius = t.radius("surface");
        col()
            .relative()
            .flex_none()
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .p(px(12.0))
            .border_1()
            .rounded(radius)
            .elevation(t, "surface")
            .text_role(t, TextRole::Sm)
            .paint(look)
            .when_some(look.ring, |el, (color, width)| el.child(halo(color, width, radius)))
    }

    /// The card in its zone.
    pub(super) fn draw(self, plan: &Rc<Plan>, movable: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let id = ElementId::from(self.id.clone());
        let hover = t.paint("board.base.hover.card");
        let radius = t.radius("surface");
        let mut el = self.frame(&t).group(CARD);
        if !self.selected && (movable || self.select.is_some()) {
            el = el.hover(|el| el.paint(hover));
        }
        let own = Focus::of(plan.focus_of(&self.id, false, cx), window);
        let name = self.name();
        let mut el = match self.select.clone() {
            Some(open) => press(el, id, Role::Button, name, &own, open)
                .aria_toggled(self.selected.into())
                .when_some(
                    t.paint("board.base.focus.card").outline.filter(|_| own.visible),
                    |el, outline| el.child(ring(outline, radius, px(1.0))),
                ),
            None => el
                .id(id)
                .role(Role::Article)
                .aria_label(name.clone())
                .child(crate::probe(name)),
        };
        if movable {
            let (plan, card) = (plan.clone(), self.clone());
            el = el
                .cursor(CursorStyle::OpenHand)
                .on_drag(BoardDrag(plan.id.clone()), move |_, _, window, cx| {
                    plan.pick(&card.id, false, false, cx);
                    plan.hear_keys(window, cx);
                    let (card, width, today) = (card.clone(), plan.width, plan.today);
                    cx.new(|_| CardCopy { card, width, today })
                });
        }
        el.child(Face {
            card: self,
            today: plan.today,
            grip: movable.then(|| plan.clone()),
            copy: false,
        })
        .into_any_element()
    }
}

/// What follows the pointer: the card as it is, held where it was grabbed.
struct CardCopy {
    card: BoardCard,
    width: Pixels,
    today: Day,
}

impl Render for CardCopy {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        div().w(self.width - px(16.0)).child(self.card.frame(&t).child(Face {
            card: self.card.clone(),
            today: self.today,
            grip: None,
            copy: true,
        }))
    }
}

/// What a card shows, on the board and in the copy, which holds no controls.
#[derive(IntoElement)]
struct Face {
    card: BoardCard,
    today: Day,
    grip: Option<Rc<Plan>>,
    copy: bool,
}

impl RenderOnce for Face {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let card = self.card;
        let ink = |piece: &str| t.paint(&format!("board.base.rest.{piece}"));
        let mut role = t.role(TextRole::SectionTitle);
        role.line_height = 20.0;
        let title = div()
            .id("title")
            .role(Role::Heading)
            .aria_level(4)
            .w_full()
            .min_w_0()
            .line_clamp(card.title_lines)
            .text_ellipsis()
            .text_spec(&t, role)
            .paint(ink("cardTitle"))
            .child(card.title.clone());
        let title = whole(
            "title",
            &card.title,
            Lettering::sans(role, &t),
            card.title_lines,
            title,
            window,
            cx,
        );
        let name = card.name();
        let tools = !card.menu.is_empty();
        let grip = self.grip.map(|plan| {
            let words = phrase(cx, "boardCard.move", &[("card", name.into())]);
            plan.grip(&card.id, false, words, window, cx)
                .mt(px(-4.0))
                .when(!tools, |el| el.mr(px(-6.0)))
        });
        let menu = (tools && !self.copy).then(|| {
            let words = word(cx, "boardCard.menu");
            div()
                .flex_none()
                .mt(px(-4.0))
                .mr(px(-6.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Menu::new("menu", card.menu)
                        .align(Align::End)
                        .min_width(px(192.0))
                        .trigger(move |menu, window, cx| {
                            let open = menu.is_open(cx);
                            let own = crate::focus("more", window, cx);
                            let shown = open || own.visible || tokens(window, cx).phone;
                            let toggle = Rc::new(menu.toggles());
                            tool("more", icons::ELLIPSIS, words, "board.base", open, toggle, window, cx)
                                .when(!shown, |el| el.opacity(0.0).group_hover(CARD, |el| el.opacity(1.0)))
                        }),
                )
        });
        let head = row()
            .min_w_0()
            .items_start()
            .gap(px(8.0))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .children(card.code.map(|code| {
                        div()
                            .truncate()
                            .code_role(&t, TextRole::Xs)
                            .paint(ink("code"))
                            .child(code)
                    }))
                    .child(title),
            )
            .children(grip)
            .children(menu);
        let labels = (!card.labels.is_empty()).then(|| {
            row().flex_wrap().gap(px(4.0)).children(
                card.labels
                    .iter()
                    .map(|(name, color)| label_chip(name.clone(), *color, &t)),
            )
        });
        let due = card.due.map(|due| due_piece(due, self.today, card.done, window, cx));
        let comments = (card.comments > 0).then(|| {
            let said = phrase(cx, "boardCard.comments", &[("count", card.comments.into())]);
            let count = card.comments.to_string();
            count_piece("comments", icons::MESSAGE_SQUARE, count.into(), said, window, cx)
        });
        let checklist = card.checklist.map(|(done, total)| {
            let said = phrase(
                cx,
                "boardCard.checklist",
                &[("done", done.into()), ("total", total.into())],
            );
            let el = count_piece(
                "checklist",
                icons::LIST_CHECKS,
                format!("{done}/{total}").into(),
                said,
                window,
                cx,
            );
            div()
                .when(done == total, |all| all.text_color(t.color("good-ink")))
                .child(el)
        });
        let (color, image) = (card.assignee_color, card.assignee_image);
        let assignee = card.assignee.map(|name| {
            let said = phrase(cx, "boardCard.assignee", &[("name", (&name).into())]);
            let avatar = PersonAvatar::new(name)
                .label(said.clone())
                .image(image)
                .size(AvatarSize::Xs);
            let avatar = match color {
                Some(color) => avatar.color(color),
                None => avatar,
            };
            let avatar = div().id("assignee").child(avatar);
            div()
                .ml_auto()
                .child(Tooltip::new(said).on("assignee", false, avatar, window, cx))
        });
        let foot = due.is_some() || comments.is_some() || checklist.is_some() || assignee.is_some();
        col()
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .child(head)
            .children(labels)
            .when(foot, |el| {
                el.child(
                    row()
                        .gap(px(12.0))
                        .text_role(&t, TextRole::Xs)
                        .tabular()
                        .paint(ink("cardFoot"))
                        .children(due)
                        .children(comments)
                        .children(checklist)
                        .children(assignee),
                )
            })
    }
}

/// An item's label: a small chip in its kind's wash.
pub(in crate::widgets::data) fn label_chip(name: SharedString, color: KindColor, t: &Tokens) -> Div {
    let look = t.paint(&format!("badge.kind-{}.rest.container", color.key()));
    row()
        .flex_none()
        .px(px(6.0))
        .py(px(1.0))
        .corner(t, "chip")
        .text_role(t, TextRole::Badge)
        .whitespace_nowrap()
        .when_some(look.ground, |el, ground| el.bg(ground))
        .when_some(look.ink, |el, ink| el.text_color(ink))
        .child(name)
}

fn count_piece(
    id: &'static str,
    icon: Icon,
    words: SharedString,
    said: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let el = row()
        .id(id)
        .role(Role::Label)
        .aria_label(said.clone())
        .gap(px(4.0))
        .child(icon.size(px(14.0)))
        .child(words);
    Tooltip::new(said).on(id, false, el, window, cx)
}

fn due_piece(due: Day, today: Day, done: bool, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let late = !done && due < today;
    let ink = match () {
        () if late => Some("critical-ink"),
        () if !done && due == today => Some("warning-ink"),
        () => None,
    };
    let words = phrase(cx, "boardCard.due", &[("date", due.into())]);
    let late = if late { "true" } else { "false" };
    let said = phrase(
        cx,
        "boardCard.dueTitle",
        &[("overdue", late.into()), ("date", due.into())],
    );
    div()
        .when_some(ink, |el, ink| el.text_color(t.color(ink)))
        .child(count_piece("due", icons::CALENDAR_DAYS, words, said, window, cx))
}
