//! One month or two months of days, where the user picks a day or a period. It is the calendar of the date field
//! (sokkel-design `parts/date-field`) and of the time range picker.

use std::rc::Rc;

use gpui::{App, ElementId, KeyDownEvent, Pixels, Role, SharedString, Window, div, prelude::*, px};

use crate::{
    Day, Icon, PaintExt, TextExt, TextRole, Tokens, Weight, col, focus, focus_outline, icons, phrase, probe, ring, row,
    tokens, word,
};

/// The first day of a week.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
}

impl WeekStart {
    /// The number of days between the start of the week and a day.
    pub fn place(self, day: Day) -> i32 {
        match self {
            Self::Monday => day.weekday() as i32,
            Self::Sunday => (day.weekday() as i32 + 1) % 7,
        }
    }
}

type Pick = Rc<dyn Fn(&Day, &mut Window, &mut App)>;

/// The month shown first, as [`Day::month`] counts, and the day the keyboard is on.
struct Shown {
    month: i32,
    at: Day,
}

#[derive(IntoElement)]
pub struct DayPicker {
    id: ElementId,
    from: Option<Day>,
    to: Option<Day>,
    span: bool,
    month: Option<Day>,
    today: Day,
    min: Option<Day>,
    max: Option<Day>,
    closed: Rc<dyn Fn(Day) -> bool>,
    week_start: WeekStart,
    autofocus: bool,
    pick: Pick,
}

impl DayPicker {
    pub fn new(id: impl Into<ElementId>, today: Day, pick: impl Fn(&Day, &mut Window, &mut App) + 'static) -> Self {
        Self {
            id: id.into(),
            from: None,
            to: None,
            span: false,
            month: None,
            today,
            min: None,
            max: None,
            closed: Rc::new(|_| false),
            week_start: WeekStart::default(),
            autofocus: false,
            pick: Rc::new(pick),
        }
    }

    pub fn chosen(mut self, day: Option<Day>) -> Self {
        self.from = day;
        self
    }

    /// Shows two months, with a band on the days from the first to the second. The second is `None` while the user has
    /// picked only one end.
    pub fn span(mut self, span: Option<(Day, Option<Day>)>) -> Self {
        self.span = true;
        self.from = span.map(|(from, _)| from);
        self.to = span.and_then(|(_, to)| to);
        self
    }

    /// The month at the start. The default is the month of the chosen day, or of today.
    pub fn month(mut self, day: Option<Day>) -> Self {
        self.month = day;
        self
    }

    pub fn min(mut self, min: impl Into<Option<Day>>) -> Self {
        self.min = min.into();
        self
    }

    pub fn max(mut self, max: impl Into<Option<Day>>) -> Self {
        self.max = max.into();
        self
    }

    /// The days that the user cannot pick, in addition to those outside the bounds.
    pub fn closed(mut self, closed: impl Fn(Day) -> bool + 'static) -> Self {
        self.closed = Rc::new(closed);
        self
    }

    pub fn week_start(mut self, week_start: WeekStart) -> Self {
        self.week_start = week_start;
        self
    }

    /// Gets the focus when it appears.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }
}

fn step(id: &'static str, icon: Icon, label: SharedString, shut: bool, cell: Pixels, t: &Tokens) -> Step {
    Step {
        id,
        icon,
        label,
        shut,
        cell,
        radius: t.radius("control"),
        act: None,
    }
}

/// An arrow over the months, as big as a day.
#[derive(IntoElement)]
struct Step {
    id: &'static str,
    icon: Icon,
    label: SharedString,
    shut: bool,
    cell: Pixels,
    radius: Pixels,
    act: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl RenderOnce for Step {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let focus = focus(self.id, window, cx);
        let hover = t.paint("button.ghost.hover.container");
        row()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .relative()
            .justify_center()
            .square(self.cell)
            .rounded(self.radius)
            .track_focus(&focus.handle.tab_stop(true))
            .child(self.icon.size(px(16.0)))
            .child(probe(self.label))
            .when(focus.visible, |b| {
                b.child(ring(focus_outline(&t), self.radius, px(0.0)))
            })
            .when(self.shut, |b| {
                b.opacity(t.number("disabled-opacity")).cursor_not_allowed()
            })
            .when_some(self.act.filter(|_| !self.shut), |b, act| {
                b.cursor_pointer()
                    .hover(|b| b.paint(hover))
                    .on_click(move |_, window, cx| act(window, cx))
            })
    }
}

impl RenderOnce for DayPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let cell = px(if t.phone { 32.0 } else { 28.0 });
        let (min, max) = (self.min, self.max);
        let within = move |day: Day| {
            let day = min.map_or(day, |min| day.max(min));
            max.map_or(day, |max| day.min(max))
        };
        let own = focus(self.id.clone(), window, cx);
        let months = if self.span { 2 } else { 1 };
        let shown = {
            let at = self.from.unwrap_or(within(self.today));
            let month = self.month.unwrap_or(at).month();
            let handle = own.handle.clone();
            let autofocus = self.autofocus;
            window.use_keyed_state((self.id.clone(), "shown"), cx, move |window, cx| {
                if autofocus {
                    window.focus(&handle, cx);
                }
                Shown { month, at }
            })
        };
        let (month, at) = {
            let shown = shown.read(cx);
            (shown.month, shown.at)
        };
        let ringed = own.visible.then_some(at);
        let closed = self.closed;
        let shut = Rc::new(move |day: Day| {
            min.is_some_and(|min| day < min) || max.is_some_and(|max| day > max) || closed(day)
        });

        let turn = |by: i32| {
            let shown = shown.clone();
            Rc::new(move |_: &mut Window, cx: &mut App| {
                shown.update(cx, |shown, cx| {
                    shown.month += by;
                    // the keyboard's day comes along
                    shown.at = shown.at.plus_months(by);
                    cx.notify();
                });
            })
        };
        let mut previous = step(
            "previous",
            icons::CHEVRON_LEFT,
            word(cx, "miniMonth.previous"),
            min.is_some_and(|min| month <= min.month()),
            cell,
            &t,
        );
        previous.act = Some(turn(-1));
        let mut next = step(
            "next",
            icons::CHEVRON_RIGHT,
            word(cx, "miniMonth.next"),
            max.is_some_and(|max| month + months > max.month()),
            cell,
            &t,
        );
        next.act = Some(turn(1));

        let keys = {
            let (shown, shut, pick) = (shown.clone(), shut.clone(), self.pick.clone());
            let week_start = self.week_start;
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let at = shown.read(cx).at;
                let along = |by: i32| (1..366).map(|n| at.plus(by * n)).find(|day| !shut(*day)).unwrap_or(at);
                let to = match event.keystroke.key.as_str() {
                    "left" => along(-1),
                    "right" => along(1),
                    "up" => along(-7),
                    "down" => along(7),
                    "pageup" => within(at.plus_months(-1)),
                    "pagedown" => within(at.plus_months(1)),
                    "home" => within(at.plus(-week_start.place(at))),
                    "end" => within(at.plus(6 - week_start.place(at))),
                    "enter" | "space" => {
                        cx.stop_propagation();
                        if !shut(at) {
                            pick(&at, window, cx);
                        }
                        return;
                    }
                    _ => return,
                };
                cx.stop_propagation();
                shown.update(cx, |shown, cx| {
                    shown.at = to;
                    shown.month = shown.month.clamp(to.month() + 1 - months, to.month());
                    cx.notify();
                });
            }
        };

        let picked = (self.from, self.to.or(self.from));
        let grids: Vec<_> = (month..month + months)
            .map(|month| {
                let first = Day::first_of(month);
                let start = first.plus(-self.week_start.place(first));
                let last = Day::first_of(month + 1).plus(-1);
                let weeks = (last.0 - start.0) / 7 + 1;
                let names = (0..7).map(|c| {
                    let day = (start.plus(c).weekday() as usize + 1) % 7;
                    div().flex_1().flex().justify_center().child(phrase(
                        cx,
                        "repeatField.weekday",
                        &[("day", day.into())],
                    ))
                });
                let head = row()
                    .text_role(&t, TextRole::Xs)
                    .text_color(t.color("muted-foreground"))
                    .children(names);
                let weeks = (0..weeks).map(|week| {
                    row().mt(px(8.0)).children((0..7).map(|c| {
                        let day = start.plus(week * 7 + c);
                        let shown = shown.clone();
                        let pick = self.pick.clone();
                        let own = own.handle.clone();
                        DayCell {
                            day,
                            outside: day.month() != month,
                            today: day == self.today,
                            shut: shut(day),
                            place: place(day, picked),
                            cell,
                            press: Rc::new(move |window, cx| {
                                shown.update(cx, |shown, _| shown.at = day);
                                window.focus(&own, cx);
                                pick(&day, window, cx);
                            }),
                        }
                    }))
                });
                // over the weeks, where no neighbor's band covers it
                let mark = ringed.filter(|day| day.month() == month).map(|day| {
                    let (week, column) = ((day.0 - start.0) / 7, (day.0 - start.0) % 7);
                    div()
                        .absolute()
                        .left(cell * column as f32)
                        .top(px(8.0) + (cell + px(8.0)) * week as f32)
                        .size(cell)
                        .child(ring(focus_outline(&t), t.length("radius-md"), px(0.0)))
                });
                let title = phrase(cx, "miniMonth.title", &[("month", first.into())]);
                // a day that trails into the next month stands in both
                col()
                    .id(("month", month as usize))
                    .w(cell * 7.0)
                    .gap(px(16.0))
                    .child(
                        row()
                            .justify_center()
                            .h(cell)
                            .text_role(&t, TextRole::Sm)
                            .weight(&t, Weight::Medium)
                            .child(title),
                    )
                    .child(col().child(head).child(col().relative().children(weeks).children(mark)))
            })
            .collect();

        let across = !t.phone;
        div().id((self.id.clone(), "months")).p(px(8.0)).child(
            div()
                .relative()
                .child(
                    row()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .justify_between()
                        .child(previous)
                        .child(next),
                )
                .child(
                    div()
                        .id(self.id)
                        .role(Role::Grid)
                        .track_focus(&own.handle.tab_stop(true))
                        .on_key_down(keys)
                        .flex()
                        .when(!across, |m| m.flex_col())
                        .items_start()
                        .gap(px(16.0))
                        .children(grids),
                ),
        )
    }
}

/// Where a day stands in what is picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InSpan {
    Out,
    Alone,
    First,
    Between,
    Last,
}

fn place(day: Day, picked: (Option<Day>, Option<Day>)) -> InSpan {
    let (Some(from), Some(to)) = picked else {
        return InSpan::Out;
    };
    match (day == from, day == to) {
        (true, true) => InSpan::Alone,
        (true, false) => InSpan::First,
        (false, true) => InSpan::Last,
        _ if from < day && day < to => InSpan::Between,
        _ => InSpan::Out,
    }
}

#[derive(IntoElement)]
struct DayCell {
    day: Day,
    outside: bool,
    today: bool,
    shut: bool,
    place: InSpan,
    cell: Pixels,
    press: Rc<dyn Fn(&mut Window, &mut App)>,
}

impl RenderOnce for DayCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str| t.paint(&format!("date-field.base.{state}.day"));
        let radius = t.length("radius-md");
        let band = t.color("muted");
        let end = matches!(self.place, InSpan::Alone | InSpan::First | InSpan::Last);
        let hover = t.paint("button.ghost.hover.container");
        let name = phrase(cx, "miniMonth.day", &[("date", self.day.into())]);
        let press = self.press;
        div()
            .relative()
            .square(self.cell)
            // the band runs under the ends' round corners
            .when(matches!(self.place, InSpan::First | InSpan::Last), |c| {
                c.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .w(self.cell / 2.0)
                        .bg(band)
                        .map(|b| {
                            if self.place == InSpan::First {
                                b.right_0()
                            } else {
                                b.left_0()
                            }
                        }),
                )
            })
            .child(
                row()
                    .id(("day", self.day.0 as usize))
                    .role(Role::GridCell)
                    .aria_label(name.clone())
                    .aria_selected(self.place != InSpan::Out)
                    .relative()
                    .size_full()
                    .justify_center()
                    .text_role(&t, TextRole::Sm)
                    .when(self.outside, |d| d.text_color(t.color("muted-foreground")))
                    .map(|d| match self.place {
                        InSpan::Out if self.today => d.rounded(radius).paint(paint("today")),
                        InSpan::Out => d.rounded(radius),
                        InSpan::Between => d.bg(band),
                        _ => d.rounded(radius).paint(paint("chosen")),
                    })
                    .when(self.shut, |d| d.paint(paint("shut")).cursor_not_allowed())
                    .when(!self.shut, |d| {
                        d.cursor_pointer()
                            .when(!end, |d| d.hover(|d| d.paint(hover)))
                            .on_click(move |_, window, cx| press(window, cx))
                    })
                    .child(self.day.ymd().2.to_string())
                    .child(probe(name)),
            )
    }
}
