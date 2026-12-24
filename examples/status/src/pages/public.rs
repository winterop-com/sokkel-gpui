//! What customers see: one line on how everything is, the incidents going on with their updates,
//! the maintenance ahead, each service with its last ninety days, what happened lately, and a form
//! to hear of incidents by email.

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Banner, BannerTone, Button, CheckboxField, CheckboxList, Chip, ChoiceList, ChoiceOption, ControlSize, Crumb,
    Fielded, FormBar, IconButton, InputEvent, InputState, MetaLine, Section, Shell, TextExt, TextField, Timeline,
    TimelineEvent, TopBar, Weight, col, icons, now, row, scroll_area, scroll_state, today, tokens,
};
use tidevann_shared::MARK;

use crate::board::{Board, Hand};
use crate::data::{Incident, SERVICES, Severity, Subscriber, Window as Stands, service_at};
use crate::live::{Health, worst_of};
use crate::parts::{Cx, state, to, uptime_list};
use crate::words::overall;

const PAGE: &str = "public-page";

/// The form that subscribes an address to every service or to some.
pub struct Subscribing {
    email: Entity<InputState>,
    some: bool,
    picked: Vec<&'static str>,
    error: Option<SharedString>,
    /// The subscriber just made, while the form says so.
    done: Option<String>,
}

impl Subscribing {
    pub fn new(window: &mut Window, cx: &mut Context<Board>) -> Self {
        let email = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&email, |board: &mut Board, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                board.subscribing.error = None;
                cx.notify();
            }
        })
        .detach();
        Self {
            email,
            some: false,
            picked: Vec::new(),
            error: None,
            done: None,
        }
    }
}

/// Whether it reads as an address: something, an at sign, and a domain with a dot inside it.
fn is_address(text: &str) -> bool {
    let Some((name, domain)) = text.split_once('@') else {
        return false;
    };
    let dotted = domain
        .char_indices()
        .any(|(at, letter)| letter == '.' && at > 0 && at + 1 < domain.len());
    !name.is_empty() && dotted && !domain.contains('@') && !text.contains(char::is_whitespace)
}

fn subscribe(board: &mut Board, window: &mut Window, cx: &mut Context<Board>) {
    let form = &board.subscribing;
    let email = form.email.read(cx).value().trim().to_lowercase();
    let known = board.subscribers.rows().iter().any(|one| one.email == email);
    let refusal = if !is_address(&email) {
        Some("Write an address such as you@example.org.".into())
    } else if known {
        Some(format!("{email} is subscribed already.").into())
    } else if form.some && form.picked.is_empty() {
        Some("Tick at least one service, or choose every service.".into())
    } else {
        None
    };
    if refusal.is_some() {
        board.subscribing.error = refusal;
        return;
    }
    let services = match form.some {
        true => form.picked.iter().map(|id| (*id).to_owned()).collect(),
        false => Vec::new(),
    };
    let at = now(cx);
    let answer = board.subscribers.create(|id| Subscriber {
        id,
        email,
        services,
        at,
    });
    board.subscribing.done = board.saved(answer, window, cx).map(|made| made.id);
    board.subscribing.picked.clear();
    let field = board.subscribing.email.clone();
    field.update(cx, |field, cx| field.set_value("", window, cx));
}

fn done(subscriber: &Subscriber, hand: &Hand, cx: &App) -> Section {
    let id = subscriber.id.clone();
    let leave = hand.press(move |board, window, cx| {
        let answer = board.subscribers.remove(&id);
        board.saved(answer, window, cx);
        board.subscribing.done = None;
    });
    let services = match subscriber.services.is_empty() {
        true => "every service".into(),
        false => subscriber.services.join(", "),
    };
    Section::new("subscribe", "Get notified")
        .description(format!(
            "{} hears of every new incident and update by email.",
            subscriber.email
        ))
        .child(
            row()
                .flex_wrap()
                .gap(px(8.0))
                .child(Chip::status("subscribed", "succeeded", cx).label("subscribed"))
                .child(MetaLine::new().item(services)),
        )
        .child(
            FormBar::new()
                .at_end()
                .child(Button::new("unsubscribe", "Unsubscribe").ghost().on_click(leave))
                .child(
                    Button::new("another", "Subscribe another")
                        .outline()
                        .on_click(hand.press(|board, _, _| board.subscribing.done = None)),
                ),
        )
}

fn form(board: &Board, hand: &Hand, cx: &App) -> Section {
    let form = &board.subscribing;
    let made = form.done.as_deref().and_then(|id| board.subscribers.get(id));
    if let Some(subscriber) = made {
        return done(subscriber, hand, cx);
    }
    let which = ChoiceList::new(
        "which",
        "Hear about",
        [
            ChoiceOption::new("all", "Every service"),
            ChoiceOption::new("some", "Some services").description("Only the ones ticked below."),
        ],
    )
    .value(SharedString::from(if form.some { "some" } else { "all" }))
    .on_change(hand.hear(|board, which: &SharedString, _, _| {
        board.subscribing.some = which == "some";
        board.subscribing.error = None;
    }));
    let services = form.some.then(|| {
        service_boxes("Services", &form.picked, hand, |board| {
            board.subscribing.error = None;
            Some(&mut board.subscribing.picked)
        })
    });
    Section::new("subscribe", "Get notified")
        .description("An email when an incident opens, with each update until it is resolved.")
        .child(
            col()
                .gap(px(16.0))
                .child(
                    TextField::new(&form.email, "Email")
                        .placeholder("you@example.org")
                        .error(form.error.clone()),
                )
                .child(which)
                .children(services)
                .child(
                    FormBar::new()
                        .at_end()
                        .note("No more than one email an update. Unsubscribe from any of them.")
                        .child(Button::new("subscribe", "Subscribe").on_click(hand.press(subscribe))),
                ),
        )
}

/// A box to tick for each service, up to four side by side.
pub fn service_boxes(
    label: &'static str,
    picked: &[&'static str],
    hand: &Hand,
    of: fn(&mut Board) -> Option<&mut Vec<&'static str>>,
) -> CheckboxList {
    let boxes = SERVICES.iter().map(|service| {
        CheckboxField::new(service.id, service.id)
            .checked(picked.contains(&service.id))
            .on_change(hand.hear(move |board, on: &bool, _, _| {
                let Some(picked) = of(board) else { return };
                picked.retain(|id| *id != service.id);
                if *on {
                    picked.push(service.id);
                }
            }))
    });
    CheckboxList::new("services", label, boxes.collect::<Vec<_>>()).columns(4, px(120.0))
}

/// What an incident touches, said for a customer.
fn affects(row: &Incident) -> Option<String> {
    let parts: Vec<String> = row.touches().iter().map(ToString::to_string).collect();
    (!parts.is_empty()).then(|| format!("Affects {}", parts.join(", ")))
}

fn going_on(board: &Board, row: &Incident, cx: &Cx) -> Section {
    let clock = board.clock(cx);
    let posted = row.updates.len();
    let events = row.updates.iter().enumerate().map(|(back, update)| {
        TimelineEvent::new(("update", posted - back), update.message.clone())
            .at(clock.moment(update.at))
            .detail(update.state.label())
            .tone(update.state.word())
    });
    let id = SharedString::from(row.id.clone());
    let section = Section::new(id, row.title.clone())
        .action(state(&row.id, row.state.word(), cx))
        .child(Timeline::new("updates", events.collect::<Vec<_>>()));
    match affects(row) {
        Some(words) => section.description(words),
        None => section,
    }
}

fn ahead(board: &Board, cx: &Cx) -> Option<Section> {
    let (now, clock) = (board.live.at, board.clock(cx));
    let mut windows: Vec<_> = board.maintenance.rows().iter().collect();
    windows.retain(|window| !window.cancelled && window.ends > now);
    windows.sort_by_key(|window| window.starts);
    let events: Vec<TimelineEvent> = windows
        .into_iter()
        .map(|window| {
            let going = window.stands(now) == Stands::InProgress;
            let at = if going {
                "now".into()
            } else {
                clock.moment(window.starts)
            };
            TimelineEvent::new(SharedString::from(window.id.clone()), window.title.clone())
                .at(at)
                .detail(format!("{}, until {}", window.service, clock.moment(window.ends)))
                .tone(if going { "maintenance" } else { "scheduled" })
        })
        .collect();
    (!events.is_empty())
        .then(|| Section::new("ahead", "Scheduled maintenance").child(Timeline::new("ahead-list", events)))
}

fn services(board: &Board, window: &Window, cx: &Cx) -> Section {
    let every: Vec<_> = SERVICES.iter().collect();
    let section = Section::new("services-now", "Services");
    if board.prefs.show_uptime {
        return section
            .meta("the last 90 days")
            .child(uptime_list(board, &every, None, window, cx));
    }
    let rows = SERVICES.iter().filter_map(|service| {
        let health = board.live.health[service_at(service.id)?];
        let chip = state(service.id, health.word(), cx);
        Some(row().justify_between().child(service.id).child(chip))
    });
    section.child(col().gap(px(8.0)).children(rows.collect::<Vec<_>>()))
}

fn past(board: &Board, window: &Window, cx: &Cx) -> Section {
    let t = tokens(window, cx);
    let (today, days) = (today(cx), board.prefs.history_days);
    let zone = sokkel_gpui::zone(cx);
    let events = (0..days).map(|back| {
        let day = today.plus(-back);
        let shown = board.incidents.rows().iter().filter(|row| row.public);
        let happened: Vec<&Incident> = shown.filter(|row| zone.day_at(row.opened) == day).collect();
        let event = TimelineEvent::new(("day", back as usize), day.full());
        if happened.is_empty() {
            return event.detail("No incidents reported.").tone("neutral");
        }
        let bad = happened.iter().any(|row| row.severity != Severity::Minor);
        let rows = happened.into_iter().map(|one| {
            col()
                .gap(px(4.0))
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(div().weight(&t, Weight::Medium).child(one.title.clone()))
                        .child(state(&one.id, one.state.word(), cx)),
                )
                .child(
                    MetaLine::new()
                        .item_if(one.updates.first().map(|update| update.message.clone()))
                        .item_if(affects(one)),
                )
        });
        event
            .tone(if bad { "outage" } else { "degraded" })
            .content(col().gap(px(12.0)).children(rows.collect::<Vec<_>>()))
    });
    Section::new("past", "Past incidents")
        .meta(format!("the last {days} days"))
        .child(Timeline::new("days", events.collect::<Vec<_>>()))
}

pub fn draw(board: &Board, hand: &Hand, window: &mut Window, cx: &mut Cx) -> Shell {
    let worst = worst_of(board.live.health.iter().copied());
    let clock = board.clock(cx);
    let page = scroll_state(PAGE, window, cx);
    let top = TopBar::new("top")
        .mark(MARK.size(px(16.0)))
        .palette(false)
        .trail([Crumb::new(board.prefs.page_title.clone())])
        .action(
            Button::new("to-subscribe", "Subscribe")
                .outline()
                .size(ControlSize::Sm)
                .icon(icons::BELL_RING)
                .on_click(move |_, window, _| {
                    page.scroll_to_bottom();
                    window.refresh();
                }),
        )
        .action(IconButton::new("board", icons::LAYOUT_DASHBOARD, "Open the board").on_click(to(hand, "")));
    let banner = Banner::new(
        "overall",
        format!("{}, as of {}", overall(worst), clock.exact(board.live.at)),
    )
    .tone(match worst {
        Health::Operational => BannerTone::Good,
        Health::Maintenance => BannerTone::Info,
        Health::Degraded => BannerTone::Warning,
        Health::Outage => BannerTone::Critical,
    });
    let mut sections: Vec<AnyElement> = Vec::new();
    let going = board.open().filter(|row| row.public);
    sections.extend(going.map(|row| going_on(board, row, cx).into_any_element()));
    sections.extend(ahead(board, cx).map(IntoElement::into_any_element));
    sections.push(services(board, window, cx).into_any_element());
    sections.push(past(board, window, cx).into_any_element());
    sections.push(form(board, hand, cx).into_any_element());
    let foot = MetaLine::new()
        .item("Times are in your own time zone")
        .item(format!("{} services", SERVICES.len()));
    let page = scroll_area(PAGE, window, cx, |area| {
        area.child(
            col()
                .flex_none()
                .w_full()
                .max_w(px(768.0))
                .mx_auto()
                .px(px(16.0))
                .py(px(32.0))
                .gap(px(24.0))
                .children(sections)
                .child(foot),
        )
    });
    Shell::new("public")
        .top(top)
        .banner(banner)
        .route("public")
        .child(page.size_full())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_has_a_name_and_a_dotted_domain() {
        for good in ["you@example.org", "a.b@mail.example.org"] {
            assert!(is_address(good));
        }
        for bad in [
            "",
            "you",
            "you@",
            "@example.org",
            "you@example",
            "you@.org",
            "you@example.",
            "a b@c.d",
            "a@b@c.d",
        ] {
            assert!(!is_address(bad));
        }
    }
}
