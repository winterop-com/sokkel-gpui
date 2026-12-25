//! The indicators the server holds, each checked against its version and worked out for the
//! country in the latest month.

use gpui::{App, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Cell, Chip, Column, FilterChip, PageHeader, SearchField, SelectOption, ShellPage, StackPlace, Table, now,
    row, tokens,
};

use super::validation_rules::new_button;
use crate::app::{Hand, Listing, Open, Workbench};
use crate::data::metadata::{de, latest_period, period_label, root, uid};
use crate::data::server::{INDICATOR_TYPES, Indicator, IndicatorType};
use crate::js::base36;
use crate::ui::{VERDICTS, Verdict, Words, count, figure, two_lines};

/// An indicator as its row shows it.
#[derive(Clone)]
struct Line {
    id: SharedString,
    name: SharedString,
    kind: IndicatorType,
    numerator: SharedString,
    denominator: SharedString,
    verdict: Verdict,
    findings: usize,
    value: Option<f64>,
}

/// Whether what is searched for stands in a name, a code or a uid.
pub fn holds(asked: &str, words: [&str; 3]) -> bool {
    asked.is_empty() || words.join(" ").to_lowercase().contains(asked)
}

/// Whether a filter with these choices lets a value through.
pub fn lets(chosen: &[SharedString], value: &str) -> bool {
    chosen.is_empty() || chosen.iter().any(|one| one == value)
}

/// One of a table's filters, by its place among them.
pub fn filter(
    at: usize,
    facet: impl Into<SharedString>,
    options: impl IntoIterator<Item = (&'static str, &'static str)>,
    listing: &Listing,
    hand: &Hand,
) -> FilterChip {
    let options = options
        .into_iter()
        .map(|(value, label)| SelectOption::new(value, label));
    FilterChip::new(("filter", at), facet)
        .multiple()
        .options(options)
        .selected(listing.filters[at].clone())
        .on_select(hand.hear(move |app, to: &[SharedString], _, _| {
            if let Open::Listing(listing) = &mut app.open {
                listing.filters[at] = to.to_vec();
            }
        }))
}

impl Workbench {
    fn line(&self, one: &Indicator) -> Line {
        let (numerator, denominator) = (self.read(&one.numerator), self.read(&one.denominator));
        let worked = self.work_out(one, root(), latest_period());
        Line {
            id: one.id.clone().into(),
            name: one.name.clone().into(),
            kind: one.kind,
            verdict: Verdict::of(&numerator.checked, &denominator.checked),
            findings: numerator.checked.findings.len() + denominator.checked.findings.len(),
            value: worked.and_then(|worked| worked.now.value),
            numerator: numerator.said.clone(),
            denominator: denominator.said.clone(),
        }
    }

    fn make_indicator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = |app: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            let number = format!("{:03}", app.indicators.rows().len() + 1);
            let code = format!("IND_NEW_{number}");
            let id = uid(&format!("ind:{code}:{}", base36(now(cx))));
            let row = Indicator {
                id: id.clone(),
                name: format!("New indicator {number}"),
                code,
                description: String::new(),
                kind: IndicatorType::Percent,
                numerator: format!("#{{{}}}", de().referrals.id),
                denominator: format!("#{{{}}}", de().visits.id),
            };
            if app.indicators.insert([row]).is_ok() {
                app.reader.clear();
                app.frame.go(&format!("indicators/{id}"));
            }
        };
        self.make(made, window, cx);
    }
}

fn columns(window: &Window, cx: &App) -> Vec<Column<Line>> {
    let t = tokens(window, cx);
    vec![
        Column::new("name", "Name", move |one: &Line| {
            two_lines(&one.name, &one.id, true, &t)
        })
        .share(px(224.0), 1.2)
        .sort(|one: &Line| one.name.clone())
        .free_title(),
        Column::new("type", "Type", |one: &Line| Cell::text(one.kind.label()))
            .width(px(128.0))
            .sort(|one: &Line| one.kind.key()),
        Column::new("formula", "Formula", |one: &Line| {
            let words = Words::default()
                .text(one.numerator.clone(), "muted-foreground")
                .text(" over ", "faint")
                .text(one.denominator.clone(), "muted-foreground");
            Cell::element(words)
        })
        .share(px(256.0), 2.0)
        .stack(StackPlace::Secondary),
        Column::drawn("state", "Check", |one: &Line, _, cx| {
            let chip = Chip::status(one.id.clone(), one.verdict.key(), cx);
            Cell::element(match one.findings {
                0 => chip,
                findings => chip.label(count(findings, "finding")),
            })
        })
        .width(px(128.0))
        .sort(|one: &Line| one.verdict.key())
        .stack(StackPlace::End),
        Column::new(
            "value",
            format!("Norway, {}", period_label(latest_period())),
            |one: &Line| Cell::text(figure(one.value, one.kind.unit())),
        )
        .width(px(160.0))
        .end()
        .sort(|one: &Line| one.value.unwrap_or(f64::NEG_INFINITY)),
    ]
}

pub fn draw(
    app: &Workbench,
    listing: &Listing,
    hand: &Hand,
    window: &mut Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let version = app.version;
    let lines: Vec<(Line, &Indicator)> = app.indicators.rows().iter().map(|one| (app.line(one), one)).collect();
    let invalid = lines.iter().filter(|(one, _)| one.verdict == Verdict::Invalid).count();
    let asked = listing.search.read(cx).value().trim().to_lowercase();
    let [types, verdicts] = &listing.filters;
    let shown = lines.into_iter().filter(|(line, one)| {
        holds(&asked, [&one.name, &one.code, &one.id])
            && lets(types, line.kind.key())
            && lets(verdicts, line.verdict.key())
    });
    let shown: Vec<Line> = shown.map(|(line, _)| line).collect();
    let kept_out = !asked.is_empty() || !types.is_empty() || !verdicts.is_empty();
    let header = PageHeader::new("header", "Indicators")
        .description(format!(
            "A numerator over a denominator, each an expression over data elements, constants and reporting rates, \
             times the type's factor. Each is checked against the server's version, {version}, and worked out for \
             the country in the latest month."
        ))
        .action(ApiLink::new("api", "/api/indicators"))
        .action(new_button(Workbench::make_indicator, hand));
    let chips = row()
        .flex_wrap()
        .gap(px(8.0))
        .child(filter(
            0,
            "Type",
            INDICATOR_TYPES.map(|one| (one.key(), one.label())),
            listing,
            hand,
        ))
        .child(filter(
            1,
            "Check",
            VERDICTS.map(|one| (one.key(), one.key())),
            listing,
            hand,
        ));
    let mut table = Table::new(
        "indicators",
        "Indicators",
        shown,
        |one: &Line| one.id.clone(),
        columns(window, cx),
    )
    .named(|one: &Line| one.name.clone())
    .search(SearchField::new(&listing.search).placeholder("Search"))
    .toolbar(chips)
    .on_open(hand.hear(|app, one: &Line, _, _| app.frame.go(&format!("indicators/{}", one.id))))
    .chevron()
    .min_width(px(896.0))
    .auto_rows()
    .fill();
    if kept_out {
        table = table.empty("No indicator matches the search and the filters.");
    }
    if invalid > 0 {
        table = table.foot(format!("{} cannot run on {version}.", count(invalid, "indicator")));
    }
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table))
}
