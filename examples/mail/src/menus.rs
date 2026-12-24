//! The menus that snooze and label conversations, the same over the list and over an open one, and
//! the dialog that picks a moment.

use gpui::{App, Context, SharedString, Window, prelude::*};
use sokkel_gpui::{
    DateTimeField, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded as _, IconButton, Lead, Menu, MenuItem,
    Tokens, Typed as _, icons, now, wall_clock,
};

use crate::app::{Hand, Mail};
use crate::model::LABELS;
use crate::words::Clock;

/// A moment being picked to snooze until, and what sleeps until then.
pub struct Picking {
    on: On,
    until: Option<i64>,
}

/// Which conversations a menu works on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum On {
    /// Those ticked, which are let go once it is done.
    Selection,
    /// The open one; once it is snoozed the reader goes on to the next.
    Open,
}

const DAY: i64 = 86_400_000;

impl Mail {
    /// The conversations a menu works on, asked as it is used.
    fn ids_on(&self, on: On, cx: &App) -> Vec<String> {
        match on {
            On::Selection => self.selected(cx),
            On::Open => self.open_id().map(str::to_owned).into_iter().collect(),
        }
    }
}

fn snooze_until(app: &mut Mail, on: On, until: Option<i64>, window: &mut Window, cx: &mut Context<Mail>) {
    let act = move |app: &mut Mail, ids: &[String], window: &mut Window, cx: &mut Context<Mail>| match until {
        Some(until) => app.snooze(ids, until, window, cx),
        None => app.unsnooze(ids, window, cx),
    };
    match on {
        On::Open => app.leave(window, cx, act),
        On::Selection => {
            let ids = app.ids_on(on, cx);
            act(app, &ids, window, cx);
            app.checked.clear();
        }
    }
}

/// Snoozes the conversations until one of the usual moments or one picked in a dialog, and offers to
/// wake them while they sleep.
pub fn snooze(id: &'static str, on: On, sleeping: bool, clock: &Clock, hand: &Hand) -> Menu {
    let times = clock.snoozes().into_iter().map(|(label, at)| {
        let act = hand.press(move |app, window, cx| snooze_until(app, on, Some(at), window, cx));
        MenuItem::action(label, act).end(clock.ahead(at)).into()
    });
    let pick = hand.press(move |app, _, cx| {
        let until = Some(now(cx) + DAY);
        app.picking = Some(Picking { on, until });
    });
    let pick = MenuItem::action("Pick a date and time", pick).icon(icons::CALENDAR_CLOCK);
    let wake = hand.press(move |app, window, cx| snooze_until(app, on, None, window, cx));
    let wake = MenuItem::action("Unsnooze", wake).icon(icons::ALARM_CLOCK_OFF);
    let items = [MenuItem::label("Snooze until")]
        .into_iter()
        .chain(times)
        .chain([MenuItem::Separator, pick.into()])
        .chain(sleeping.then(|| wake.into()));
    Menu::new(id, items).trigger(move |menu, _, cx| {
        IconButton::new(id, icons::CLOCK, "Snooze")
            .menu(menu.is_open(cx))
            .on_click(menu.toggles())
    })
}

/// Puts labels on the conversations or takes them off, each ticked when every one wears it.
pub fn labels(id: &'static str, app: &Mail, on: On, hand: &Hand, t: &Tokens, cx: &App) -> Menu {
    let ids = app.ids_on(on, cx);
    let items = LABELS.map(|(label, color)| {
        let toggle = hand.press(move |app, _, cx| {
            let ids = app.ids_on(on, cx);
            app.toggle_label(&ids, label);
        });
        MenuItem::check(label, app.all_wear(&ids, label), toggle).lead(Lead::Dot(t.color(color)))
    });
    Menu::new(id, [MenuItem::label("Labels")].into_iter().chain(items)).trigger(move |menu, _, cx| {
        IconButton::new(id, icons::TAG, "Label")
            .menu(menu.is_open(cx))
            .on_click(menu.toggles())
    })
}

/// The dialog that picks the moment.
pub fn picker(app: &Mail, hand: &Hand, cx: &App) -> Option<Dialog> {
    let picking = app.picking.as_ref()?;
    let clock = app.clock(cx);
    let ahead = picking.until.is_some_and(|until| until > clock.now);
    let snooze = hand.press(|app, window, cx| {
        let now = now(cx);
        if let Some(picking) = app
            .picking
            .take_if(|picking| picking.until.is_some_and(|until| until > now))
        {
            snooze_until(app, picking.on, picking.until, window, cx);
        }
    });
    let confirm = DialogConfirm::new("Snooze", snooze)
        .reason((!ahead).then(|| SharedString::from("Pick a moment still to come.")));
    let field = DateTimeField::new("snooze-until", "When it comes back")
        .instant(
            clock.zone.clone(),
            picking.until,
            hand.hear(|app, until: &Option<i64>, _, _| {
                if let Some(picking) = &mut app.picking {
                    picking.until = *until;
                }
            }),
        )
        .step(30)
        .min(wall_clock(clock.now, &clock.zone))
        .required(true)
        .help("It leaves the inbox until then, and comes back unread.");
    Some(
        Dialog::new("snooze", "Snooze until")
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .confirm(confirm)
            .on_close(hand.hear(|app, _: &DialogClose, _, _| app.picking = None))
            .child(field),
    )
}
