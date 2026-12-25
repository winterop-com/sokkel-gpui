//! The sources: how each stands, how it is read, how fast it answers and what it last said; and
//! beside them one in full, with its switches, its checks' last results and its changes of status.

use gpui::{AnyElement, App, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, CheckItem, CheckList, CheckVerdict, Chip, Column, ControlSize, DescriptionList, Empty, Fact,
    Freshness, LinkedText, PageHeader, PaneTab, PanelSection, ShellPage, SidePanel, StackPlace, Switch, Table,
    Timeline, TimelineEvent, col, icons, now, numbers, open_link, row, tokens,
};
use sokkel_gpui_charts::Sparkline;
use sokkel_gpui_tracking::{CheckResult, CheckStatus, SourceMode, SourceState};

use crate::app::{Control, Hand};
use crate::site::Site;
use crate::sources::{About, Credit, about};
use crate::words::{failure_text, latencies, mode_word, source_note, status_key};

/// How often a source is read: `5 s`, `2 min`, `2 h`.
fn every(source: &SourceState) -> String {
    match source.interval.as_secs() {
        seconds if seconds >= 3600 => format!("{} h", seconds / 3600),
        seconds if seconds >= 60 => format!("{} min", seconds / 60),
        seconds => format!("{seconds} s"),
    }
}

fn percent(share: f64) -> String {
    let digits = if share == 1.0 { 0 } else { 1 };
    format!("{}%", numbers::to_fixed(share * 100.0, digits))
}

fn trend(source: &SourceState) -> Cell {
    let values = latencies(source);
    if values.len() < 2 {
        return Cell::text("");
    }
    let (label, status) = (source.label.clone(), source.status());
    Cell::element(Trend { label, status, values })
}

/// A source's last latencies, in the color of how it stands.
#[derive(gpui::IntoElement)]
struct Trend {
    label: SharedString,
    status: CheckStatus,
    values: Vec<f64>,
}

impl gpui::RenderOnce for Trend {
    fn render(self, window: &mut gpui::Window, cx: &mut App) -> impl IntoElement {
        let ink = match self.status {
            CheckStatus::Up => "good",
            CheckStatus::Degraded => "warning",
            CheckStatus::Down => "critical",
            CheckStatus::Unknown => "muted-foreground",
        };
        Sparkline::new(self.values)
            .label(format!("{}, latency over the last reads", self.label))
            .ink(tokens(window, cx).color(ink))
    }
}

fn columns(now: i64) -> [Column<SourceState>; 9] {
    [
        Column::drawn("source", "Source", |source: &SourceState, window, cx| {
            let quiet = tokens(window, cx).color("muted-foreground");
            let icon = about(&source.id).map(|about| about.icon.size(px(16.0)).ink(quiet));
            Cell::element(row().gap(px(6.0)).children(icon).child(source.label.clone()))
        })
        .share(px(176.0), 1.2)
        .sort(|source| source.label.clone()),
        Column::drawn("status", "Status", |source: &SourceState, _, cx| {
            Cell::element(Chip::status("status", status_key(source.status()), cx))
        })
        .width(px(128.0))
        .stack(StackPlace::End),
        Column::new("mode", "Read", |source: &SourceState| mode_word(source.mode))
            .width(px(112.0))
            .stack(StackPlace::Secondary),
        Column::new("latency", "Latency", |source: &SourceState| {
            let last = latencies(source).pop();
            last.map_or(String::new(), |last| format!("{} ms", last.round()))
        })
        .width(px(112.0))
        .end()
        .sort(|source| latencies(source).pop().unwrap_or(-1.0)),
        Column::new("trend", "Last reads", trend)
            .width(px(144.0))
            .stack(StackPlace::None),
        Column::new("uptime", "Uptime", |source: &SourceState| {
            source.summary().uptime.map_or(String::new(), percent)
        })
        .width(px(96.0))
        .end()
        .stack(StackPlace::None),
        Column::new("every", "Every", every)
            .width(px(80.0))
            .end()
            .stack(StackPlace::None),
        Column::new("read", "Last read", move |source: &SourceState| {
            Cell::element(Freshness::new("read", source.read_at).now(now))
        })
        .width(px(128.0))
        .stack(StackPlace::Secondary),
        Column::drawn("note", "Note", |source: &SourceState, _, cx| {
            Cell::text(source_note(source, cx).unwrap_or_default())
        })
        .share(px(160.0), 1.5)
        .stack(StackPlace::None),
    ]
}

pub fn draw(app: &Control, opened: Option<&str>, hand: &Hand, cx: &App) -> ShellPage {
    let sources = app.site.read(cx).sources(cx);
    let up = sources.iter().filter(|source| source.status() == CheckStatus::Up);
    let header = PageHeader::new("header", "Sources").count(format!("{} of {} up", up.count(), sources.len()));
    let rows: Vec<_> = sources.into_iter().cloned().collect();
    let table = Table::new("sources", "Sources", rows, |source| source.id.clone(), columns(now(cx)))
        .fill()
        .bar(false)
        .min_width(px(960.0))
        .opened(opened.map(|id| SharedString::from(id.to_owned())))
        .on_open(hand.hear(|app, source: &SourceState, _, _| app.frame.go(&format!("sources/{}", source.id))));
    ShellPage::new()
        .fill()
        .child(header)
        .child(col().flex_1().min_h_0().child(table))
}

/// Whose data a source shows and under which license, with links to both.
fn credited(credit: &Credit) -> LinkedText {
    let page = credit.feed.page;
    let words = LinkedText::new("data")
        .link(credit.feed.owner, move |_, window, cx| open_link(page, window, cx))
        .text(", ");
    match credit.license_page {
        Some(license) => words.link(credit.feed.license, move |_, window, cx| open_link(license, window, cx)),
        None => words.text(credit.feed.license),
    }
}

fn facts(site: &Site, state: &SourceState, about: &'static About, hand: &Hand, cx: &App) -> DescriptionList {
    let turn = |live: bool| {
        hand.hear(move |app, on: &bool, _, cx| {
            app.site.update(cx, |site, cx| {
                site.choose(
                    about.id,
                    |choice| if live { choice.live = *on } else { choice.on = *on },
                    cx,
                );
            });
        })
    };
    let on = Switch::new("on", format!("Read {}", state.label))
        .checked(state.enabled)
        .on_change(turn(false));
    let live = match &about.credit {
        None => Fact::new("Live", "Simulated alone"),
        Some(_) => Fact::element(
            "Live",
            Switch::new("live", format!("Read {} live", state.label))
                .checked(state.live)
                .disabled(!state.enabled)
                .on_change(turn(true)),
        ),
    };
    let since = state.transitions.back().map(|change| change.at);
    let data = about.credit.as_ref().filter(|_| state.mode == SourceMode::Live);
    let note = source_note(state, cx);
    DescriptionList::new([
        Fact::element("Status", Chip::status("status", status_key(state.status()), cx)),
        match since {
            Some(at) => Fact::new("Since", site.clock(at, cx)),
            None => Fact::missing("Since"),
        },
        Fact::new("Gives", about.kind),
        Fact::new("What", about.summary),
        Fact::new("Limit", about.limit),
        Fact::element("On", on),
        live,
        note.map_or_else(|| Fact::missing("Note"), |note| Fact::new("Note", note)),
        match data {
            Some(credit) => Fact::element("Data", credited(credit)),
            None => Fact::missing("Data"),
        },
    ])
    .small()
}

/// What a check found in the last read, as a line of the report.
fn found(label: SharedString, result: Option<&CheckResult>, cx: &App) -> CheckItem {
    let Some(result) = result else {
        return CheckItem::new(label, CheckVerdict::Warn).detail("Not read yet");
    };
    let verdict = match result.seen.status {
        CheckStatus::Up => CheckVerdict::Ok,
        CheckStatus::Degraded => CheckVerdict::Warn,
        CheckStatus::Down | CheckStatus::Unknown => CheckVerdict::Fail,
    };
    let line = CheckItem::new(label, verdict);
    if let Some(failure) = &result.failure {
        let line = line.detail(failure_text(failure, cx));
        return match &failure.expected {
            Some(expected) => line.hint(format!("Expected {expected}")),
            None => line,
        };
    }
    let latency = result
        .seen
        .latency
        .map(|one| format!("{} ms", (one.as_secs_f64() * 1000.0).round()));
    let values = result.values.iter().map(|(name, value)| match value.as_str() {
        Some(words) => format!("{name} {words}"),
        None => format!("{name} {value}"),
    });
    let values = values.collect::<Vec<_>>().join(", ");
    let parts = latency.into_iter().chain((!values.is_empty()).then_some(values));
    line.detail(parts.collect::<Vec<_>>().join(" · "))
}

fn checks(site: &Site, state: &SourceState, about: &'static About, hand: &Hand, cx: &App) -> AnyElement {
    let read = Button::new("read", "Read now")
        .icon(icons::REFRESH_CW)
        .outline()
        .size(ControlSize::Sm)
        .disabled(!state.enabled || state.is_reading())
        .on_click(hand.press(|app, _, cx| app.site.update(cx, |site, cx| site.refresh(about.id, cx))));
    let results = site.checks(about.id, cx).into_iter().map(|(id, label)| {
        let result = state.results.iter().find(|result| result.check == id);
        found(label, result, cx)
    });
    div()
        .child(
            PanelSection::new(state.label.clone())
                .action(read)
                .child(facts(site, state, about, hand, cx)),
        )
        .child(
            PanelSection::new("Last results")
                .last(true)
                .child(CheckList::new("results", results).label("Last results")),
        )
        .into_any_element()
}

fn history(site: &Site, state: &SourceState, cx: &App) -> AnyElement {
    if state.transitions.is_empty() {
        return Empty::new("none", "No changes yet")
            .description("Each change of status is listed here, and raised as an alert.")
            .into_any_element();
    }
    let events = state.transitions.iter().rev().map(|step| {
        let from = step.from.name(cx).to_lowercase();
        TimelineEvent::new(step.at as usize, format!("{}, from {from}", step.to.name(cx)))
            .at(site.clock(step.at, cx))
            .tone(status_key(step.to))
    });
    PanelSection::new("Changes of status")
        .last(true)
        .child(Timeline::new("changes", events))
        .into_any_element()
}

/// One source in full, or how to pick one.
pub fn panel(app: &Control, opened: Option<&str>, hand: &Hand, cx: &App) -> SidePanel {
    let site = app.site.read(cx);
    let one = opened.and_then(|id| Some((site.source(id, cx)?, about(id)?)));
    let Some((state, about)) = one else {
        let nothing = Empty::new("none", "No source picked").description("Pick one to see its checks and its history.");
        let tab = PaneTab::new("source", "Source")
            .icon(icons::LIST_CHECKS)
            .content(nothing);
        return SidePanel::new("source", [tab]);
    };
    SidePanel::new(
        "source",
        [
            PaneTab::new("checks", "Checks")
                .icon(icons::LIST_CHECKS)
                .content(checks(site, state, about, hand, cx)),
            PaneTab::new("history", "History")
                .icon(icons::HISTORY)
                .content(history(site, state, cx)),
        ],
    )
}
