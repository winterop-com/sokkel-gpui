//! A small month where the user picks a day (after sokkel-ui's `MiniMonth`, which has no spec). Use it in the side
//! column of a calendar, or on a page that has something for each day.

use std::rc::Rc;

use gpui::{App, ElementId, KeyDownEvent, Role, Window, div, prelude::*, px, relative};

use crate::widgets::values::Change;
use crate::{
    ControlSize, Day, IconButton, TextExt, TextRole, Tokens, WeekStart, Weight, col, dot, focus, focus_outline, icons,
    phrase, probe, ring, row, tokens, word,
};

/// Where the arrows go among its days, and in which month that was.
struct Reached {
    month: i32,
    day: Day,
}

#[derive(IntoElement)]
pub struct MiniMonth {
    id: ElementId,
    month: Option<Day>,
    default_month: Option<Day>,
    turn: Option<Change<Day>>,
    value: Option<Day>,
    pick: Option<Change<Day>>,
    today: Option<Day>,
    range: Option<(Day, Day)>,
    marked: Vec<Day>,
    week_start: WeekStart,
}

impl MiniMonth {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            month: None,
            default_month: None,
            turn: None,
            value: None,
            pick: None,
            today: None,
            range: None,
            marked: Vec::new(),
            week_start: WeekStart::default(),
        }
    }

    /// The month that shows, by any day in it, when the app controls it. Without it, the component controls the month
    /// itself.
    pub fn month(mut self, month: impl Into<Option<Day>>) -> Self {
        self.month = month.into();
        self
    }

    /// The month at the start. The default is the month of the chosen day, or of today.
    pub fn default_month(mut self, month: Day) -> Self {
        self.default_month = Some(month);
        self
    }

    /// Called with the first day of the month that the user goes to.
    pub fn on_month_change(mut self, turn: impl Fn(&Day, &mut Window, &mut App) + 'static) -> Self {
        self.turn = Some(Rc::new(turn));
        self
    }

    /// The chosen day, with a ring.
    pub fn value(mut self, day: impl Into<Option<Day>>) -> Self {
        self.value = day.into();
        self
    }

    /// Called with the day that the user presses.
    pub fn on_change(mut self, pick: impl Fn(&Day, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(pick));
        self
    }

    /// The day with the mark for today. The default is the day of the clock.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    /// A light tint on the days from one day to another, such as the week in a calendar beside it.
    pub fn range(mut self, range: impl Into<Option<(Day, Day)>>) -> Self {
        self.range = range.into();
        self
    }

    /// The days with a dot below their number.
    pub fn marked(mut self, days: impl IntoIterator<Item = Day>) -> Self {
        self.marked = days.into_iter().collect();
        self
    }

    pub fn week_start(mut self, week_start: WeekStart) -> Self {
        self.week_start = week_start;
        self
    }
}

impl RenderOnce for MiniMonth {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let today = self.today.unwrap_or_else(|| crate::today(cx));
        let start = self.default_month.or(self.value).unwrap_or(today).month();
        let own = window.use_keyed_state((self.id.clone(), "month"), cx, |_, _| start);
        let month = self.month.map_or(*own.read(cx), Day::month);
        let first = Day::first_of(month);
        let last = Day::first_of(month + 1).plus(-1);
        let from = first.plus(-self.week_start.place(first));
        let weeks = (last.0 - from.0) / 7 + 1;

        let turn = {
            let (held, turn) = (self.month.is_some(), self.turn);
            Rc::new(move |to: i32, window: &mut Window, cx: &mut App| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = to;
                        cx.notify();
                    });
                }
                if let Some(turn) = &turn {
                    turn(&Day::first_of(to), window, cx);
                }
            })
        };
        // the arrows go on from the day they reached, while its month still shows
        let reached = window.use_keyed_state((self.id.clone(), "reached"), cx, |_, _| None::<Reached>);
        let at = {
            let within = |day: &Day| day.month() == month;
            let held = reached.read(cx).as_ref().filter(|r| r.month == month).map(|r| r.day);
            held.or(self.value.filter(within))
                .or(Some(today).filter(within))
                .unwrap_or(first)
        };
        let grid = focus((self.id.clone(), "days"), window, cx);
        let keys = {
            let (turn, reached, pick) = (turn.clone(), reached.clone(), self.pick.clone());
            let week_start = self.week_start;
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let to = match event.keystroke.key.as_str() {
                    "left" => at.plus(-1),
                    "right" => at.plus(1),
                    "up" => at.plus(-7),
                    "down" => at.plus(7),
                    "pageup" => at.plus_months(-1),
                    "pagedown" => at.plus_months(1),
                    "home" => at.plus(-week_start.place(at)),
                    "end" => at.plus(6 - week_start.place(at)),
                    "enter" | "space" => {
                        cx.stop_propagation();
                        if let Some(pick) = &pick {
                            pick(&at, window, cx);
                        }
                        return;
                    }
                    _ => return,
                };
                cx.stop_propagation();
                reached.update(cx, |reached, cx| {
                    *reached = Some(Reached {
                        month: to.month(),
                        day: to,
                    });
                    cx.notify();
                });
                if to.month() != month {
                    turn(to.month(), window, cx);
                }
            }
        };

        let names = (0..7).map(|c| {
            div().flex_1().flex().justify_center().py(px(4.0)).child(phrase(
                cx,
                "miniMonth.weekday",
                &[("date", from.plus(c).into())],
            ))
        });
        let names = row()
            .text_role(&t, TextRole::Xs)
            .text_color(t.color("faint"))
            .children(names);
        let washed = |day: Day| self.range.is_some_and(|(a, b)| a <= day && day <= b);
        let rows = (0..weeks).map(|week| {
            row().children((0..7).map(|c| {
                let day = from.plus(week * 7 + c);
                let face = Face {
                    outside: day.month() != month,
                    today: day == today,
                    chosen: self.value == Some(day),
                    marked: self.marked.contains(&day),
                    ringed: grid.visible && day == at,
                };
                let (pick, handle, reached) = (self.pick.clone(), grid.handle.clone(), reached.clone());
                let name = phrase(cx, "miniMonth.day", &[("date", day.into())]);
                let radius = t.length("radius-md");
                div()
                    .flex()
                    .justify_center()
                    .w(relative(1.0 / 7.0))
                    .py(px(1.0))
                    .when(washed(day), |cell| {
                        cell.bg(t.color("secondary"))
                            .when(c == 0 || !washed(day.plus(-1)), |cell| cell.rounded_l(radius))
                            .when(c == 6 || !washed(day.plus(1)), |cell| cell.rounded_r(radius))
                    })
                    .child(
                        face.draw(&t)
                            .id(("day", (week * 7 + c) as usize))
                            .role(Role::GridCell)
                            .aria_label(name.clone())
                            .aria_selected(face.chosen)
                            .cursor_pointer()
                            .on_click(move |_, window, cx| {
                                window.focus(&handle, cx);
                                reached.update(cx, |reached, _| {
                                    *reached = Some(Reached { month, day });
                                });
                                if let Some(pick) = &pick {
                                    pick(&day, window, cx);
                                }
                            })
                            .child(day.ymd().2.to_string())
                            .child(probe(name)),
                    )
            }))
        });
        let step = |id: &'static str, icon, words: &str, by: i32| {
            let turn = turn.clone();
            IconButton::new(id, icon, word(cx, words))
                .size(ControlSize::Sm)
                .on_click(move |_, window, cx| turn(month + by, window, cx))
        };
        let head = row()
            .gap(px(4.0))
            .pl(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::Body)
                    .weight(&t, Weight::Medium)
                    .child(phrase(cx, "miniMonth.title", &[("month", first.into())])),
            )
            .child(step("previous", icons::CHEVRON_LEFT, "miniMonth.previous", -1))
            .child(step("next", icons::CHEVRON_RIGHT, "miniMonth.next", 1));
        col().id(self.id).w_full().gap(px(4.0)).child(head).child(
            col()
                .id("days")
                .role(Role::Grid)
                .track_focus(&grid.handle.clone().tab_stop(true))
                .on_key_down(keys)
                .child(names)
                .children(rows),
        )
    }
}

/// How a day is drawn.
#[derive(Clone, Copy)]
struct Face {
    outside: bool,
    today: bool,
    chosen: bool,
    marked: bool,
    ringed: bool,
}

impl Face {
    fn draw(self, t: &Tokens) -> gpui::Div {
        let radius = t.length("radius-md");
        let ink = match (self.today, self.outside) {
            (true, _) => t.color("primary-foreground"),
            (_, true) => t.color("faint"),
            _ => t.color("foreground"),
        };
        let mark = if self.today { ink } else { t.color("muted-foreground") };
        let hover = t.color_at("foreground", 0.1);
        row()
            .relative()
            .flex_none()
            .justify_center()
            .size(px(28.0))
            .rounded(radius)
            .text_role(t, TextRole::Xs)
            .tabular()
            .text_color(ink)
            .map(|day| {
                if self.today {
                    day.bg(t.color("primary")).weight(t, Weight::Medium)
                } else {
                    day.hover(move |day| day.bg(hover))
                        .when(self.chosen, |day| day.border_1().border_color(t.color("primary")))
                }
            })
            .when(self.marked, |day| {
                day.child(
                    row()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(2.0))
                        .justify_center()
                        .child(dot(px(4.0), mark)),
                )
            })
            .when(self.ringed, |day| day.child(ring(focus_outline(t), radius, px(0.0))))
    }
}
