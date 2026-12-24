//! Every incident, the open ones first, with a search over their titles, codes and what they
//! touch.

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, prelude::*};
use sokkel_gpui::{Button, Empty, InputState, PageHeader, SearchField, Segment, Segmented, icons, now, row, tokens};
use tidevann_shared::Frame;

use crate::board::{Board, Hand};
use crate::data::Incident;
use crate::parts::{Cx, incident_actions, incident_table};

/// Which incidents show.
pub struct Listing {
    shown: SharedString,
    search: Entity<InputState>,
}

impl Listing {
    pub fn new(window: &mut Window, cx: &mut Context<Board>) -> Self {
        Self {
            shown: "open".into(),
            search: Frame::input(window, cx),
        }
    }

    /// The words searched for, in small letters.
    fn words(&self, cx: &App) -> Vec<String> {
        let words = self.search.read(cx).value().to_lowercase();
        words.split_whitespace().map(str::to_owned).collect()
    }

    fn holds(&self, row: &Incident, words: &[String]) -> bool {
        let shown = match self.shown.as_ref() {
            "open" => row.open(),
            "resolved" => !row.open(),
            _ => true,
        };
        let text = format!(
            "{} {} {} {}",
            row.title,
            row.code,
            row.assignee,
            row.touches().join(" ")
        );
        let text = text.to_lowercase();
        shown && words.iter().all(|word| text.contains(word.as_str()))
    }
}

pub fn draw(board: &Board, hand: &Hand, window: &mut Window, cx: &mut Cx) -> Vec<AnyElement> {
    let t = tokens(window, cx);
    let (all, open) = (board.incidents.rows().len(), board.open().count());
    let listing = &board.listing;
    let words = listing.words(cx);
    let header = PageHeader::new("header", "Incidents")
        .count(format!("{open} open"))
        .action(
            Button::new("new", "New")
                .icon(icons::PLUS)
                .on_click(hand.press(|board, window, cx| board.report(window, cx))),
        );
    let shown = Segmented::new(
        "shown",
        "Incidents shown",
        [
            Segment::new("open", "Open").count(open).dot(t.color("critical")),
            Segment::new("resolved", "Resolved")
                .count(all - open)
                .dot(t.color("good")),
            Segment::new("all", "All").count(all),
        ],
    )
    .value(listing.shown.clone())
    .on_change(hand.hear(|board, shown: &SharedString, _, _| board.listing.shown = shown.clone()));

    let (title, description) = match (words.is_empty(), listing.shown.as_ref()) {
        (false, _) => ("Nothing matches", "Try fewer words, or look among all incidents."),
        (true, "open") => ("Nothing open", "Every incident is resolved."),
        _ => ("No incidents", "Every incident is resolved."),
    };
    let nothing = Empty::new("nothing", title)
        .icon(icons::SEARCH_X)
        .description(description);
    let rows = board.incidents.rows().iter().filter(|row| listing.holds(row, &words));
    let (acts, on_call) = (hand.clone(), board.on_call_now().to_owned());
    let table = incident_table(rows.cloned().collect(), false, now(cx), nothing, hand)
        .fill()
        .search(SearchField::new(&listing.search).placeholder("Search"))
        .actions(move |row| incident_actions(row, &on_call, &acts));
    vec![
        header.into_any_element(),
        row().child(shown).into_any_element(),
        table.into_any_element(),
    ]
}
