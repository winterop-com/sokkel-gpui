//! Every alert the zones raised, the newest first: the open ones to take, and the way to each one's
//! moment in the review.

use gpui::{AnyElement, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Chip, Column, ControlSize, InputState, PageHeader, RowAction, SearchField, Segment, Segmented,
    StackPlace, Table, Toolbar, icons,
};
use tidevann_shared::Frame;

use crate::app::{Cameras, Hand};
use crate::data::{AlertRow, Tone};
use crate::format::Clock;
use crate::sim::world::name_of;

#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Open,
    Critical,
    All,
}

impl Shown {
    const EACH: [(Self, &str, &str); 3] = [
        (Self::Open, "open", "Open"),
        (Self::Critical, "critical", "Critical"),
        (Self::All, "all", "All"),
    ];

    fn has(self, alert: &AlertRow) -> bool {
        match self {
            Self::Open => alert.open(),
            Self::Critical => alert.tone == Tone::Critical,
            Self::All => true,
        }
    }
}

pub struct Alerts {
    shown: Shown,
    query: Entity<InputState>,
}

impl Alerts {
    pub fn new(window: &mut Window, cx: &mut Context<Cameras>) -> Self {
        Self {
            shown: Shown::Open,
            query: Frame::input(window, cx),
        }
    }
}

fn columns(clock: Clock) -> [Column<AlertRow>; 6] {
    let taken = clock.clone();
    let camera = |alert: &AlertRow| name_of(&alert.camera).to_owned();
    [
        Column::new("at", "When", move |alert: &AlertRow| clock.stamp(alert.at))
            .width(px(144.0))
            .sort(|alert| alert.at),
        Column::drawn("tone", "Level", |alert: &AlertRow, _, _| {
            let word = if alert.tone == Tone::Critical {
                "Critical"
            } else {
                "Warning"
            };
            Cell::element(Chip::new("tone", word).tone(alert.tone.chip()))
        })
        .width(px(112.0))
        .sort(|alert| alert.tone.key()),
        Column::new("zone", "Zone", |alert: &AlertRow| alert.zone_name.clone())
            .share(px(128.0), 1.0)
            .sort(|alert| alert.zone_name.clone()),
        Column::new("camera", "Camera", camera)
            .share(px(128.0), 1.0)
            .sort(camera),
        Column::new("what", "What", |alert: &AlertRow| alert.label.words())
            .width(px(112.0))
            .stack(StackPlace::Secondary)
            .sort(|alert| alert.label.words()),
        Column::new("by", "Taken", move |alert: &AlertRow| match &alert.taken_by {
            Some(person) => format!("by {person}"),
            None => taken.ago(alert.at),
        })
        .width(px(144.0))
        .stack(StackPlace::Secondary),
    ]
}

fn actions(alert: &AlertRow, hand: &Hand) -> Vec<RowAction> {
    let (of, id) = (alert.clone(), alert.id.clone());
    let review = hand.act(move |app, _, _| {
        app.watch.read(&of.id);
        app.review_alert(&of);
    });
    let review = RowAction::new("Review", review).icon(icons::HISTORY).inline();
    let take = hand.act(move |app, _, _| app.watch.take(&id));
    let take = alert.open().then(|| RowAction::new("Take", take).icon(icons::CHECK));
    [review].into_iter().chain(take).collect()
}

pub fn draw(app: &Cameras, hand: &Hand, cx: &Context<Cameras>) -> [AnyElement; 3] {
    let all = app.watch.newest();
    let shown = app.alerts.shown;
    let open = app.watch.open_alerts();
    let header = PageHeader::new("header", "Alerts").count(format!("{open} open"));
    let take = (open > 0).then(|| {
        Button::new("take-all", "Take all")
            .size(ControlSize::Sm)
            .outline()
            .icon(icons::CHECK_CHECK)
            .on_click(hand.press(|app, _, _| app.watch.take_all()))
    });
    let header = take.into_iter().fold(header, PageHeader::action);
    let kinds = Shown::EACH.map(|(which, key, word)| {
        let count = all.iter().filter(|alert| which.has(alert)).count();
        Segment::new(key, word).count(count)
    });
    let of = Shown::EACH
        .iter()
        .find(|one| one.0 == shown)
        .map(|one| SharedString::from(one.1));
    let kinds = Segmented::new("shown", "Alerts shown", kinds)
        .value(of)
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Some((shown, ..)) = Shown::EACH.iter().find(|one| *to == one.1) {
                app.alerts.shown = *shown;
            }
        }));
    let listed: Vec<_> = all.into_iter().filter(|alert| shown.has(alert)).cloned().collect();
    let acts = hand.clone();
    let table = Table::new(
        "alerts",
        "Alerts",
        listed,
        |alert| alert.id.clone().into(),
        columns(Clock::read(cx)),
    )
    .named(AlertRow::title)
    .fill()
    .search(SearchField::new(&app.alerts.query).placeholder("Search"))
    .search_by(|alert| {
        let camera = name_of(&alert.camera);
        format!(
            "{} {camera} {} {}",
            alert.zone_name,
            alert.label.words(),
            alert.detection
        )
    })
    .on_open(hand.hear(|app, alert: &AlertRow, _, _| {
        app.watch.take(&alert.id);
        app.review_alert(alert);
    }))
    .actions(move |alert| actions(alert, &acts))
    .empty(if shown == Shown::Open {
        "No open alerts."
    } else {
        "No alerts."
    });
    let bar = Toolbar::new("filters", []).child(kinds);
    [
        header.into_any_element(),
        bar.into_any_element(),
        table.into_any_element(),
    ]
}
