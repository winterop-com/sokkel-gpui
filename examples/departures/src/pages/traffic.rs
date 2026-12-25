//! Every incident and every stretch of work on the lines: what is under way, and what is planned,
//! searched by a station or a line.

use gpui::{AnyElement, App, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{Empty, PageHeader, SearchField, Segment, Segmented, ServiceNotice, Toolbar, Zone, col, now, zone};

use crate::app::{Departures, Hand};
use crate::network::{Notice, line_of, minute_of, notices, stamp};

const OPERATORS: [(&str, &str); 2] = [
    ("Tidevann trains", "https://example.org/trains"),
    ("Tidevann buses", "https://example.org/buses"),
];

/// Whether a notice's title, stations and lines have every word, given in small letters.
fn matches(notice: &Notice, words: &[&str]) -> bool {
    let lines = notice.lines.iter().filter_map(|code| line_of(code));
    let lines: Vec<String> = lines.map(|line| format!("{} {}", line.code, line.name)).collect();
    let text = format!("{} {} {}", notice.title, notice.stations.join(" "), lines.join(" "));
    let text = text.to_lowercase();
    words.iter().all(|word| text.contains(word))
}

fn drawn(notice: &Notice, zone: &Zone) -> ServiceNotice {
    let mut row = ServiceNotice::new(notice.id, notice.title, notice.kind)
        .from(stamp(notice.from, zone))
        .updated(stamp(notice.updated, zone))
        .stations(notice.stations.iter().copied())
        .child(notice.body);
    if let Some(to) = notice.to {
        row = row.to(stamp(to, zone));
    }
    for line in notice.lines.iter().filter_map(|code| line_of(code)) {
        row = row.line(line.code, line.hue, SharedString::from(line.name));
    }
    OPERATORS
        .into_iter()
        .fold(row, |row, (label, href)| row.link(label, href))
}

pub fn draw(app: &Departures, hand: &Hand, cx: &App) -> Vec<AnyElement> {
    let (zone, minute) = (zone(cx), minute_of(now(cx)));
    let search = app.search.read(cx).value().to_lowercase();
    let words: Vec<&str> = search.split_whitespace().collect();
    let (ongoing, planned): (Vec<_>, Vec<_>) = notices(minute, &zone)
        .into_iter()
        .partition(|notice| notice.ongoing(minute));
    let affecting = ongoing.iter().filter(|notice| notice.holds(minute, &zone)).count();

    let shown = Segmented::new(
        "shown",
        "Notices shown",
        [
            Segment::new("ongoing", "Ongoing").count(ongoing.len()),
            Segment::new("planned", "Planned").count(planned.len()),
        ],
    )
    .value(app.shown.clone())
    .on_change(hand.hear(|app, shown: &SharedString, _, _| app.shown = shown.clone()));
    let field = SearchField::new(&app.search).placeholder("Station or line");
    let tools = Toolbar::new("tools", [])
        .child(shown)
        .child(div().flex_none().w(px(210.0)).child(field));

    let of = if app.shown == "planned" { planned } else { ongoing };
    let mut listed = of.iter().filter(|notice| matches(notice, &words)).peekable();
    let list = if listed.peek().is_some() {
        col()
            .w_full()
            .gap(px(12.0))
            .children(listed.map(|notice| drawn(notice, &zone)))
            .into_any_element()
    } else {
        let why = if words.is_empty() {
            "Nothing to tell of here."
        } else {
            "Nothing on the lines matches the search."
        };
        Empty::new("nothing", "No notices").description(why).into_any_element()
    };
    vec![
        PageHeader::new("header", "Traffic")
            .count(format!("{affecting} affecting trains now"))
            .into_any_element(),
        tools.into_any_element(),
        list,
    ]
}
