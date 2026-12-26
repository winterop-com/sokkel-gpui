//! Uptime bar (sokkel-ui `UptimeBar`): the record of a service for the last days, with one bar for each day.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, Hsla, KeyDownEvent, MouseMoveEvent, Pixels, Role, SharedString, Window, bounds, div, fill,
    point, prelude::*, px, size,
};

use crate::dates::medium_day;
use crate::numbers::to_fixed;
use crate::parts::own_width;
use crate::widgets::values::Change;
use crate::{
    Day, TextExt, TextRole, Tokens, focus, focus_outline, locale, mix_oklab, phrase, probe, ring, row, spoken,
    status_look, tokens, word,
};

const GAP: f32 = 1.0;

/// One day in the record of a service.
#[derive(Clone, Debug, PartialEq)]
pub struct UptimeDay {
    pub day: Day,
    /// The share of the day that the service was up, 0 to 1, or `None` if nothing was measured.
    pub uptime: Option<f64>,
    /// The state for the color of the bar, from the status map. Without it, the uptime sets the color.
    pub status: Option<SharedString>,
    /// What happened on that day. It shows while the pointer is on the day.
    pub note: Option<SharedString>,
}

impl UptimeDay {
    pub fn new(day: Day, uptime: impl Into<Option<f64>>) -> Self {
        Self {
            day,
            uptime: uptime.into(),
            status: None,
            note: None,
        }
    }

    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// An uptime with two decimals, never rounded up: 0.99999 is `99.99%`.
pub fn format_uptime(uptime: f64) -> String {
    format!("{}%", to_fixed((uptime * 10_000.0).floor() / 100.0, 2))
}

/// The share of the time that the service was up, for the measured days only. It is `None` if no day was measured.
pub fn overall_uptime(days: &[UptimeDay]) -> Option<f64> {
    let measured: Vec<f64> = days.iter().filter_map(|day| day.uptime).collect();
    (!measured.is_empty()).then(|| measured.iter().sum::<f64>() / measured.len() as f64)
}

/// The color of a day from only its uptime: good, warning for a small loss, and critical for a larger one.
pub fn uptime_color(uptime: Option<f64>, t: &Tokens) -> Hsla {
    match uptime {
        None => mix_oklab(t.color("muted-foreground"), t.color("card"), 0.22),
        Some(up) if up >= 0.999 => t.color("good"),
        Some(up) if up >= 0.99 => t.color("warning"),
        Some(_) => t.color("critical"),
    }
}

/// How many bars at least `least` wide fit in `width`, one at the fewest.
fn days_that_fit(width: Pixels, least: f32) -> usize {
    ((f32::from(width) + GAP) / (least + GAP)).floor().max(1.0) as usize
}

/// The bar, with the oldest day at the start and today at the end. The user puts the pointer on a day or goes to it
/// with the arrows. Its date, its uptime and its note then show below the bars. If the bar is too narrow for all the
/// days, it shows the latest that fit.
#[derive(IntoElement)]
pub struct UptimeBar {
    id: ElementId,
    label: SharedString,
    days: Rc<[UptimeDay]>,
    least: f32,
    select: Option<Change<UptimeDay>>,
}

impl UptimeBar {
    /// `label` tells what the record is about: `api, the last 90 days`.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, days: impl Into<Rc<[UptimeDay]>>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            days: days.into(),
            least: 3.0,
            select: None,
        }
    }

    /// The minimum width of a day. The default is 3.
    pub fn min_bar_width(mut self, width: impl Into<Pixels>) -> Self {
        self.least = width.into().into();
        self
    }

    /// Makes each day a button, such as to list its incidents.
    pub fn on_select(mut self, select: impl Fn(&UptimeDay, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }
}

/// The day pointed at, counted from the latest, and whether by the keys.
#[derive(Clone, Copy, Default, PartialEq)]
struct Pointed(Option<(usize, bool)>);

impl RenderOnce for UptimeBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let own = focus(self.id.clone(), window, cx);
        let (width, ruler) = own_width(self.id.clone(), window, cx);
        let fit = width.map_or(self.days.len(), |width| days_that_fit(width, self.least));
        let shown = self.days.len().min(fit);
        let first = self.days.len() - shown;
        let days = self.days;
        let pointed = window.use_keyed_state((self.id.clone(), "pointed"), cx, |_, _| Pointed::default());
        let active = pointed
            .read(cx)
            .0
            .filter(|(at, by_key)| *at < shown && (!by_key || own.handle.is_focused(window)))
            .map(|(at, _)| days.len() - 1 - at);

        let overall = overall_uptime(&days[first..]).map(format_uptime);
        let overall = overall.map(|percent| phrase(cx, "uptimeBar.uptime", &[("percent", percent.into())]));
        let name: SharedString = match &overall {
            Some(overall) => format!("{}: {overall}", self.label).into(),
            None => self.label.clone(),
        };
        let quiet = t.color("muted-foreground");
        let middle = div().flex_1().min_w_0().truncate().text_center();
        let middle = match active.map(|at| &days[at]) {
            Some(day) => {
                let date = medium_day(day.day, locale(cx));
                let uptime = day
                    .uptime
                    .map_or_else(|| word(cx, "uptimeBar.noData"), |up| format_uptime(up).into());
                let note = day.note.iter().map(|note| format!(" \u{b7} {note}"));
                let rest: String = std::iter::once(format!(" \u{b7} {uptime}")).chain(note).collect();
                let words = SharedString::from(format!("{date}{rest}"));
                let ink = gpui::HighlightStyle {
                    color: Some(t.color("foreground")),
                    ..Default::default()
                };
                let text = gpui::StyledText::new(words.clone()).with_highlights([(0..date.len(), ink)]);
                spoken((self.id.clone(), "day"), words)
                    .around(middle.child(text))
                    .into_any_element()
            }
            None => middle
                .child(overall.unwrap_or_else(|| word(cx, "uptimeBar.noData")))
                .into_any_element(),
        };

        let colors: Vec<Hsla> = days[first..]
            .iter()
            .enumerate()
            .map(|(at, day)| {
                let color = match &day.status {
                    Some(status) => status_look(status, cx).color.color(&t),
                    None => uptime_color(day.uptime, &t),
                };
                if Some(first + at) == active {
                    color.opacity(0.6)
                } else {
                    color
                }
            })
            .collect();
        let room = window
            .use_keyed_state((self.id.clone(), "room"), cx, |_, _| {
                Rc::new(Cell::new(Bounds::default()))
            })
            .read(cx)
            .clone();
        // which day lies under a pointer, counted from the latest
        let at = {
            let room = room.clone();
            move |x: Pixels| {
                let room: Bounds<Pixels> = room.get();
                let share = (x - room.left()) / room.size.width.max(px(1.0));
                let from_start = (share * shown as f32).floor().clamp(0.0, shown.max(1) as f32 - 1.0);
                shown.saturating_sub(1).saturating_sub(from_start as usize)
            }
        };
        let radius = t.radius("mini");
        let bars = gpui::canvas(
            {
                let room = room.clone();
                move |bounds, _, _| room.set(bounds)
            },
            move |area, _, window, _| {
                let step = (f32::from(area.size.width) + GAP) / colors.len().max(1) as f32;
                for (at, color) in colors.into_iter().enumerate() {
                    let bar = bounds(
                        point(area.left() + px(step * at as f32), area.top()),
                        size(px((step - GAP).max(0.5)), area.size.height),
                    );
                    window.paint_quad(fill(bar, color).corner_radii(radius.min(bar.size.width / 2.0)));
                }
            },
        )
        .size_full();
        let point_at = {
            let pointed = pointed.clone();
            move |to: Option<(usize, bool)>, cx: &mut App| {
                if pointed.read(cx).0 != to {
                    pointed.update(cx, |pointed, cx| {
                        pointed.0 = to;
                        cx.notify();
                    });
                }
            }
        };
        let moved = {
            let (at, point_at) = (at.clone(), point_at.clone());
            move |event: &MouseMoveEvent, _: &mut Window, cx: &mut App| {
                point_at(Some((at(event.position.x), false)), cx)
            }
        };
        let keys = {
            let (point_at, from) = (point_at.clone(), active.map_or(0, |at| days.len() - 1 - at));
            move |event: &KeyDownEvent, _: &mut Window, cx: &mut App| {
                let last = shown.saturating_sub(1);
                let to = match event.keystroke.key.as_str() {
                    "left" => (from + 1).min(last),
                    "right" => from.saturating_sub(1),
                    "home" => last,
                    "end" => 0,
                    _ => return,
                };
                cx.stop_propagation();
                point_at(Some((to, true)), cx);
            }
        };
        let strip = div()
            .id("days")
            .role(Role::Image)
            .aria_label(name)
            .relative()
            .w_full()
            .h(t.px(28.0))
            .track_focus(&own.handle.clone().tab_stop(true))
            .on_key_down(keys)
            .on_mouse_move(moved)
            .on_hover(move |over, _, cx| {
                if !over {
                    point_at(None, cx);
                }
            })
            .when_some(self.select, |strip, select| {
                strip.cursor_pointer().on_click(move |event, window, cx| {
                    let day = match event.is_keyboard() {
                        true => active,
                        false => (shown > 0).then(|| days.len() - 1 - at(event.position().x)),
                    };
                    if let Some(day) = day {
                        select(&days[day], window, cx);
                    }
                })
            })
            .child(bars)
            .child(ruler)
            .when(own.visible, |strip| {
                strip.child(ring(focus_outline(&t), radius, px(0.0)))
            })
            .child(probe(self.label));
        let since = phrase(cx, "uptimeBar.since", &[("days", shown.saturating_sub(1).into())]);
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(t.px(6.0))
            .child(strip)
            .child(
                row()
                    .gap(t.px(12.0))
                    .text_role(&t, TextRole::Xs)
                    .text_color(quiet)
                    .tabular()
                    .child(div().flex_none().child(since))
                    .child(middle)
                    .child(div().flex_none().child(word(cx, "uptimeBar.today"))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_uptime_is_never_rounded_up() {
        assert_eq!(format_uptime(0.999_51), "99.95%");
        assert_eq!(format_uptime(0.999_99), "99.99%");
        assert_eq!(format_uptime(0.9992), "99.92%");
        assert_eq!(format_uptime(1.0), "100.00%");
    }

    #[test]
    fn days_with_nothing_measured_do_not_count() {
        let day = |uptime| UptimeDay::new(Day(0), uptime);
        assert_eq!(overall_uptime(&[day(Some(1.0)), day(None), day(Some(0.5))]), Some(0.75));
        assert_eq!(overall_uptime(&[day(None)]), None);
    }

    #[test]
    fn a_narrow_box_shows_the_days_that_fit() {
        assert_eq!(days_that_fit(px(359.0), 3.0), 90);
        assert_eq!(days_that_fit(px(100.0), 3.0), 25);
        assert_eq!(days_that_fit(px(1.0), 3.0), 1);
    }
}
