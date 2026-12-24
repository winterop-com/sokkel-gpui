//! What the metadata holds that a record cannot carry cleanly, by how bad it is and the kind of
//! object, and how far the forms are translated.

use gpui::{Context, Entity, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    ApiLink, BarItem, BarList, Button, Cell, Column, Columns, ControlSize, InputState, PageHeader, SearchField,
    Section, ShellPage, StackPlace, Stat, Table, TextExt, TextRole, Toast, Tokens, Unfoldable, Weight, col, dot, icons,
    tokens,
};
use tidevann_shared::Frame;

use super::quiet;
use crate::app::{Hand, Records};
use crate::data::health::{Finding, Severity, check_metadata, coverage};
use crate::parts::{count, failed};

/// What the last check found.
pub struct Checked {
    findings: Vec<Finding>,
    query: Entity<InputState>,
    busy: bool,
}

impl Checked {
    pub fn new(app: &Records, window: &mut Window, cx: &mut Context<Records>) -> Self {
        Self {
            findings: check_metadata(app.backend.households.rows()),
            query: Frame::input(window, cx),
            busy: false,
        }
    }
}

impl Records {
    fn check_health(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(checked) = self.holds::<Checked>() {
            checked.busy = true;
        }
        self.ask(
            |backend, _| {
                backend.list()?;
                Ok(check_metadata(backend.households.rows()))
            },
            |app, answer, window, cx| {
                let Some(checked) = app.holds::<Checked>() else { return };
                checked.busy = false;
                match answer {
                    Ok(findings) => {
                        checked.findings = findings;
                        Toast::new("Checked again").description(count(checked.findings.len(), "finding"))
                    }
                    Err(why) => failed("Not checked", why.to_string()),
                }
                .show(window, cx);
            },
            window,
            cx,
        );
    }
}

fn says(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "refused by the register",
        Severity::Warning => "filed, but degraded",
        Severity::Note => "worth a look",
    }
}

pub fn draw(app: &Records, hand: &Hand, window: &mut Window, cx: &mut Context<Records>) -> ShellPage {
    let page = ShellPage::new();
    let Some(checked) = app.held_by::<Checked>() else {
        return page;
    };
    let t = tokens(window, cx);
    let again = Button::new("again", "Check again")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::REFRESH_CW)
        .turning(checked.busy)
        .disabled(checked.busy)
        .on_click(hand.press(|app, window, cx| app.check_health(window, cx)));
    let tiles = Severity::ORDER.map(|severity| {
        let found = checked
            .findings
            .iter()
            .filter(|finding| finding.severity == severity)
            .count();
        let tile = Stat::new(severity.key(), severity.label(), found.to_string())
            .tile()
            .dot(t.color(severity.dot()))
            .note(says(severity));
        if severity == Severity::Error && found > 0 {
            tile.emphasis()
        } else {
            tile
        }
    });
    page.child(
        PageHeader::new("header", "Metadata health")
            .description(
                "What the server's metadata holds that a record cannot carry cleanly, and how far the forms are \
                 translated. Each finding opens the object it is about.",
            )
            .action(ApiLink::new("api", "/health"))
            .action(again),
    )
    .child(
        Columns::fitting("severities", 3, px(120.0))
            .gap(px(12.0))
            .children(tiles),
    )
    .child(translations())
    .child(findings(checked, &t, hand, window, cx))
}

fn translations() -> impl IntoElement {
    let languages = coverage().into_iter().map(|language| {
        let share = language.translated as f64 / language.total as f64;
        let (done, all) = (language.translated as f64, language.total as f64);
        BarItem::new(format!("{} ({})", language.name, language.language), share)
            .id(language.language)
            .note(SharedString::from(format!(
                "{} of {} strings",
                locale_number(done),
                locale_number(all)
            )))
    });
    Section::new("translations", "Translations")
        .description("Each language's share of the strings the forms say: titles, questions and their help.")
        .child(
            BarList::new("languages", "Strings translated, by language", languages)
                .format(|share| format!("{}%", (share * 100.0).round())),
        )
}

fn findings(
    checked: &Checked,
    t: &Tokens,
    hand: &Hand,
    window: &Window,
    cx: &mut Context<Records>,
) -> impl IntoElement + use<> {
    let asked = checked.query.read(cx).value().trim().to_lowercase();
    let mut shown = checked.findings.clone();
    shown.retain(|finding| {
        let words = format!("{} {}", finding.object, finding.object_id);
        words.to_lowercase().contains(&asked)
    });
    let none = shown.is_empty().then(|| {
        let words = if asked.is_empty() {
            "Every name and code is one a record can carry as it stands.".to_owned()
        } else {
            format!(
                "No object matches. {} in all.",
                count(checked.findings.len(), "finding")
            )
        };
        quiet(words, window, cx)
    });
    let groups = Severity::ORDER.into_iter().filter_map(|severity| {
        let these: Vec<Finding> = shown
            .iter()
            .filter(|finding| finding.severity == severity)
            .cloned()
            .collect();
        (!these.is_empty()).then(|| {
            Unfoldable::new(severity.key(), severity.label())
                .mark(dot(px(8.0), t.color(severity.dot())))
                .aside(count(these.len(), "finding"))
                .default_open(severity != Severity::Note)
                .forced(!asked.is_empty())
                .child(table(severity, these, hand))
        })
    });
    col()
        .w_full()
        .gap(px(12.0))
        .child(
            div()
                .w_full()
                .max_w(px(448.0))
                .child(SearchField::new(&checked.query).placeholder("Object name or id")),
        )
        .children(none)
        .children(groups)
}

fn table(severity: Severity, findings: Vec<Finding>, hand: &Hand) -> impl IntoElement + use<> {
    let columns = [
        Column::drawn("object", "Object", |finding: &Finding, window, cx| {
            let t = tokens(window, cx);
            Cell::element(
                col()
                    .min_w_0()
                    .child(div().weight(&t, Weight::Medium).child(finding.object.clone()))
                    .child(
                        div()
                            .code_role(&t, TextRole::Xs)
                            .text_color(t.color("muted-foreground"))
                            .child(finding.object_id.clone()),
                    ),
            )
        })
        .share(px(160.0), 1.0)
        .sort(|finding| finding.object.clone()),
        Column::new("field", "Field", |finding: &Finding| Cell::code(finding.field)).width(px(112.0)),
        Column::new("problem", "Problem", |finding: &Finding| finding.problem.clone())
            .share(px(192.0), 1.4)
            .stack(StackPlace::Primary),
        Column::new("cost", "What it costs", |finding: &Finding| finding.cost)
            .share(px(192.0), 1.4)
            .stack(StackPlace::Secondary),
    ];
    Table::new(
        "findings",
        severity.label(),
        findings,
        |finding| finding.id.clone().into(),
        columns,
    )
    .named(|finding| finding.object.clone())
    .list()
    .auto_rows()
    .group_by(|finding| finding.kind)
    .chevron()
    .on_open(hand.hear(|app, finding: &Finding, _, _| app.go_to(&finding.href)))
}
