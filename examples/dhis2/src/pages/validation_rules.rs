//! The validation rules the server holds, each checked against its version and run over every site
//! and month.

use gpui::{App, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Button, Cell, Chip, Column, ControlSize, PageHeader, SearchField, ShellPage, StackPlace, Table, icons,
    now, tokens,
};

use super::indicators::holds;
use crate::app::{Hand, Listing, Workbench};
use crate::data::metadata::{de, periods, root, sites_under, uid};
use crate::data::server::{Importance, MissingValueStrategy, Operator, ValidationRule, run_rule};
use crate::js::base36;
use crate::ui::{Verdict, Words, two_lines};

/// A rule as its row shows it.
#[derive(Clone)]
struct Line {
    id: SharedString,
    name: SharedString,
    importance: Importance,
    left: SharedString,
    operator: Operator,
    right: SharedString,
    verdict: Verdict,
    /// None while the rule does not run.
    violations: Option<usize>,
}

/// Has the server make a row for the page's list.
pub fn new_button(make: fn(&mut Workbench, &mut Window, &mut Context<Workbench>), hand: &Hand) -> Button {
    Button::new("new", "New")
        .icon(icons::PLUS)
        .size(ControlSize::Sm)
        .on_click(hand.press(make))
}

impl Workbench {
    fn rule_line(&self, one: &ValidationRule) -> Line {
        let (left, right) = (self.read(&one.left), self.read(&one.right));
        let verdict = Verdict::of(&left.checked, &right.checked);
        let trees = left.checked.tree.as_ref().zip(right.checked.tree.as_ref());
        let violations = trees.filter(|_| verdict != Verdict::Invalid).map(|(top, bottom)| {
            let key = [
                one.left.clone(),
                one.right.clone(),
                one.operator.key().to_owned(),
                one.left_strategy.key().to_owned(),
                one.right_strategy.key().to_owned(),
            ];
            let found = self.violations.get(key, |_| {
                let sites: Vec<&str> = sites_under(root()).iter().map(|site| site.id.as_str()).collect();
                run_rule(one, top, bottom, &sites, periods()).violations.len()
            });
            *found
        });
        Line {
            id: one.id.clone().into(),
            name: one.name.clone().into(),
            importance: one.importance,
            left: left.said.clone(),
            operator: one.operator,
            right: right.said.clone(),
            verdict,
            violations,
        }
    }

    fn make_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = |app: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            let number = format!("{:03}", app.validation_rules.rows().len() + 1);
            let code = format!("VR_NEW_{number}");
            let id = uid(&format!("vr:{code}:{}", base36(now(cx))));
            let row = ValidationRule {
                id: id.clone(),
                name: format!("New rule {number}"),
                code,
                instruction: String::new(),
                importance: Importance::Medium,
                left: format!("#{{{}}}", de().referrals.id),
                operator: Operator::LessThanOrEqualTo,
                right: format!("#{{{}}}", de().visits.id),
                left_strategy: MissingValueStrategy::SkipIfAnyValueMissing,
                right_strategy: MissingValueStrategy::SkipIfAnyValueMissing,
            };
            if app.validation_rules.insert([row]).is_ok() {
                app.frame.go(&format!("validation-rules/{id}"));
            }
        };
        self.make(made, window, cx);
    }
}

/// The id of a part of a row, where the row has more than one of its kind.
fn part(kind: &str, row: &str) -> SharedString {
    format!("{kind}-{row}").into()
}

fn columns(window: &Window, cx: &App) -> Vec<Column<Line>> {
    let t = tokens(window, cx);
    vec![
        Column::new("name", "Name", move |one: &Line| {
            two_lines(&one.name, &one.id, true, &t)
        })
        .share(px(208.0), 1.0)
        .sort(|one: &Line| one.name.clone())
        .free_title(),
        Column::drawn("importance", "Importance", |one: &Line, _, cx| {
            Cell::element(Chip::status(part("importance", &one.id), one.importance.key(), cx))
        })
        .width(px(112.0))
        .sort(|one: &Line| one.importance.key())
        .stack(StackPlace::End),
        Column::new("rule", "Rule", |one: &Line| {
            let words = Words::default()
                .text(one.left.clone(), "muted-foreground")
                .code(format!(" {} ", one.operator.sign()))
                .text(one.right.clone(), "muted-foreground");
            Cell::element(words)
        })
        .share(px(256.0), 2.0)
        .stack(StackPlace::Secondary),
        Column::drawn("state", "Check", |one: &Line, _, cx| {
            Cell::element(Chip::status(part("check", &one.id), one.verdict.key(), cx))
        })
        .width(px(112.0))
        .sort(|one: &Line| one.verdict.key()),
        Column::new("violations", "Violations", |one: &Line| match one.violations {
            None => Cell::text("\u{2013}"),
            Some(0) => Cell::text("0"),
            Some(found) => Cell::text(found.to_string()).ink("critical-ink").strong(),
        })
        .width(px(112.0))
        .end()
        .sort(|one: &Line| one.violations.map_or(-1.0, |found| found as f64)),
    ]
}

pub fn draw(
    app: &Workbench,
    listing: &Listing,
    hand: &Hand,
    window: &mut Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let asked = listing.search.read(cx).value().trim().to_lowercase();
    let rows = app.validation_rules.rows().iter();
    let shown = rows.filter(|one| holds(&asked, [&one.name, &one.code, &one.id]));
    let shown: Vec<Line> = shown.map(|one| app.rule_line(one)).collect();
    let header = PageHeader::new("header", "Validation rules")
        .description(format!(
            "A left side compared with a right side, each an expression over the data. Every rule is checked against \
             the server's version, {}, and run for each site and month the server holds.",
            app.version
        ))
        .action(ApiLink::new("api", "/api/validationRules"))
        .action(new_button(Workbench::make_rule, hand));
    let mut table = Table::new(
        "rules",
        "Validation rules",
        shown,
        |one: &Line| one.id.clone(),
        columns(window, cx),
    )
    .named(|one: &Line| one.name.clone())
    .search(SearchField::new(&listing.search).placeholder("Search"))
    .on_open(hand.hear(|app, one: &Line, _, _| app.frame.go(&format!("validation-rules/{}", one.id))))
    .chevron()
    .min_width(px(832.0))
    .auto_rows()
    .fill();
    if !asked.is_empty() {
        table = table.empty("No rule matches the search.");
    }
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table))
}
