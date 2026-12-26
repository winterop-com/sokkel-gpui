//! Due text (sokkel-ui `DueText`): a date whose color shows if it is passed or today. The full date is in its tooltip.

use gpui::{App, ElementId, Window, div, prelude::*};

use crate::{Day, Icon, TextExt, Tooltip, Weight, icons, phrase, row, tokens, word};

/// The date, in the size of the text around it.
#[derive(IntoElement)]
pub struct DueText {
    id: ElementId,
    day: Option<Day>,
    today: Option<Day>,
    expiry: bool,
    near: i32,
    done: bool,
    icon: Option<Icon>,
    alert: bool,
}

impl DueText {
    /// If there is no day, the text tells that there is none.
    pub fn new(id: impl Into<ElementId>, day: impl Into<Option<Day>>) -> Self {
        Self {
            id: id.into(),
            day: day.into(),
            today: None,
            expiry: false,
            near: 0,
            done: false,
            icon: None,
            alert: false,
        }
    }

    /// The current day for the count. The default is the app's own day.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    /// For a day when something expires. The date shows its year, because the day is often years ahead.
    pub fn expiry(mut self) -> Self {
        self.expiry = true;
        self
    }

    /// The number of days ahead that are still near. By default, only today is near.
    pub fn near(mut self, days: i32) -> Self {
        self.near = days;
        self
    }

    /// The thing is done, so its date never has a tone.
    pub fn done(mut self, done: bool) -> Self {
        self.done = done;
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Shows a warning mark in place of the icon while the date has a tone.
    pub fn alert(mut self) -> Self {
        self.alert = true;
        self
    }
}

/// Where `day` falls: `overdue`, `near` or `later`, as the messages name it.
fn state(day: Day, today: Day, near: i32) -> &'static str {
    match day.0 - today.0 {
        ahead if ahead < 0 => "overdue",
        ahead if ahead <= near => "near",
        _ => "later",
    }
}

impl RenderOnce for DueText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let today = self.today.unwrap_or_else(|| crate::today(cx));
        let falls = self.day.filter(|_| !self.done);
        let state = falls.map_or("later", |day| state(day, today, self.near));
        let ink = match state {
            "overdue" => "critical-ink",
            "near" => "warning-ink",
            _ => "muted-foreground",
        };
        let toned = state != "later";
        let mark = if self.alert && toned {
            Some(icons::TRIANGLE_ALERT)
        } else {
            self.icon
        };
        let (words, title) = if self.expiry {
            ("dueText.expiryDate", "dueText.expiryTitle")
        } else {
            ("dueText.date", "dueText.title")
        };
        let said = match self.day {
            Some(day) => phrase(cx, words, &[("date", day.into())]),
            None => word(cx, "dueText.none"),
        };
        let date = row()
            .id(self.id.clone())
            .max_w_full()
            .min_w_0()
            .gap(t.px(4.0))
            .tabular()
            .text_color(t.color(ink))
            .when(toned, |date| date.weight(&t, Weight::Medium))
            .children(mark.map(|mark| mark.size(t.px(14.0))))
            .child(div().min_w_0().truncate().child(said));
        match self.day {
            Some(day) => {
                let whole = phrase(cx, title, &[("state", state.into()), ("date", day.into())]);
                Tooltip::new(whole)
                    .on(self.id, false, date, window, cx)
                    .into_any_element()
            }
            None => date.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_toned_by_how_near_it_is() {
        let today = Day(100);
        assert_eq!(state(Day(99), today, 0), "overdue");
        assert_eq!(state(Day(100), today, 0), "near");
        assert_eq!(state(Day(101), today, 0), "later");
        assert_eq!(state(Day(103), today, 3), "near");
    }
}
