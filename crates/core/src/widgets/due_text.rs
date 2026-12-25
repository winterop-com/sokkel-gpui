//! Due text (sokkel-ui `DueText`): a date toned by how near it is, passed or today, with the whole
//! date in its tooltip.

use gpui::{App, ElementId, Window, div, prelude::*};

use crate::{Day, Icon, TextExt, Tooltip, Weight, icons, phrase, row, tokens, word};

/// It has the size of the text around it.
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
    /// Without a day it says that there is none.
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

    /// The day to count from; the app's own without one.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    /// A day something expires on: written with its year, as it is often years off.
    pub fn expiry(mut self) -> Self {
        self.expiry = true;
        self
    }

    /// How many days ahead still count as near; today alone without it.
    pub fn near(mut self, days: i32) -> Self {
        self.near = days;
        self
    }

    /// The thing is done, and its date never toned.
    pub fn done(mut self, done: bool) -> Self {
        self.done = done;
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// A warning mark in the icon's place while the date is toned.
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
