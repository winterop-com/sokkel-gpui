use std::time::Duration;

use gpui::{AnyView, App, Entity, Window, prelude::*};
use sokkel_gpui::plugins::register_plugins;
use sokkel_gpui::{CodeCompletion, CodeEditorState, CodeLanguage, CompletionKind};
use sokkel_gpui_dhis2::{DHIS2_RULE, DHIS2_VARIABLES, Dhis2Names, dhis2, dhis2_functions, dhis2_plugin};

use super::{Expression, column, page};
use crate::Story;

const NUMERATOR: &str = "/* shipped on time, in percent of all shipped */
if(isNull(#{QOlfIKgNJ3D}), 0, #{FH8ab5Rog83.*} / #{QOlfIKgNJ3D} * 100)
  + C{bCqvfPR02Im} * R{BfMAe6Itzgt.REPORTING_RATE} / [days]
";

const GENERATOR: &str = "avg(#{FH8ab5Rog83}) + 2 * stddevPop(#{FH8ab5Rog83})
  - #{unknownDE01}.periodOffset(-1)
  - #{FH8ab5Rog83}.aggregationType(LAST).minDate(2026-1-1)";

const CONDITION: &str = "/* a reading older than a week,
   or an active enrollment with no contact */
d2:hasValue(#{last reading}) && d2:daysBetween(#{last reading}, V{current_date}) > 7
  || V{enrollment_status} == 'ACTIVE' && !d2:hasValue(A{contact})
";

const REFERENCE: &str = "d2:validatePattern(A{reference}, '[A-Z]{3}-[0-9]+')
  && d2:yearsBetween(A{first contact}, V{event_day}) >= 18 or false";

const ELEMENTS: [(&str, &str); 3] = [
    ("Items shipped", "QOlfIKgNJ3D"),
    ("Items shipped on time", "FH8ab5Rog83"),
    ("Items returned", "r6nrJANOqMw"),
];

fn offer_expression(_: &str, before: &str) -> Vec<CodeCompletion> {
    offer(before, false)
}

fn offer_rule(_: &str, before: &str) -> Vec<CodeCompletion> {
    offer(before, true)
}

/// A data item's names between its braces, elsewhere the functions, those after a value after a dot.
fn offer(before: &str, program: bool) -> Vec<CodeCompletion> {
    let open = before.rfind('{').filter(|at| !before[*at..].contains('}'));
    if let Some(at) = open {
        return match before[..at].chars().next_back() {
            Some('#') => ELEMENTS
                .iter()
                .map(|(name, id)| {
                    CodeCompletion::new(*name)
                        .kind(CompletionKind::Variable)
                        .detail(*id)
                        .apply(*id)
                })
                .collect(),
            Some('V') => DHIS2_VARIABLES
                .iter()
                .map(|name| CodeCompletion::new(*name).kind(CompletionKind::Variable))
                .collect(),
            _ => Vec::new(),
        };
    }
    let lead = ["d2:", "."].into_iter().find(|lead| before.ends_with(lead));
    dhis2_functions()
        .into_iter()
        .filter(|name| program || !name.starts_with("d2:"))
        .filter_map(|name| {
            let typed = match lead {
                Some(lead) => name.strip_prefix(lead)?,
                None if name.starts_with('.') => return None,
                None => name,
            };
            Some(
                CodeCompletion::new(typed)
                    .kind(CompletionKind::Function)
                    .apply(format!("{typed}(")),
            )
        })
        .collect()
}

fn expression(window: &mut Window, cx: &mut App) -> AnyView {
    register_plugins(cx, [dhis2()]);
    let draw = |states: &[Entity<CodeEditorState>], window: &mut Window, cx: &mut App| {
        let field = |label, help, finding, cx: &App| Expression {
            label,
            help,
            language: CodeLanguage::for_media_type("text/x-dhis2-expression", cx),
            offer: offer_expression,
            finding,
            line_numbers: false,
        };
        let numerator = field(
            "Numerator",
            Some("Reads as: {Items shipped on time} / {Items shipped} * 100"),
            None,
            cx,
        );
        let unknown = ("#{unknownDE01}", "No data element has the uid unknownDE01");
        let generator = field("Generator", None, Some(unknown), cx);
        column()
            .child(numerator.draw(&states[0], window, cx))
            .child(generator.draw(&states[1], window, cx))
    };
    page(&[NUMERATOR, GENERATOR], draw, window, cx)
}

fn rule(window: &mut Window, cx: &mut App) -> AnyView {
    register_plugins(cx, [dhis2()]);
    let draw = |states: &[Entity<CodeEditorState>], window: &mut Window, cx: &mut App| {
        let field = |label, finding| Expression {
            label,
            help: None,
            language: CodeLanguage::Plugin(DHIS2_RULE),
            offer: offer_rule,
            finding,
            line_numbers: false,
        };
        let unknown = ("V{event_day}", "The server knows no program variable event_day");
        column()
            .child(field("Condition", None).draw(&states[0], window, cx))
            .child(field("Reference", Some(unknown)).draw(&states[1], window, cx))
    };
    page(&[CONDITION, REFERENCE], draw, window, cx)
}

pub(super) fn stories() -> Vec<Story> {
    vec![
        Story::new("DHIS2", "Expression", (608.0, 344.0), expression)
            .act("items", |s| {
                s.click("Numerator");
                s.keys("cmd-down");
                s.type_text("+ #{ship");
                s.keys("down");
            })
            .act("functions", |s| {
                s.click("Numerator");
                s.keys("cmd-down");
                s.type_text("+ isN");
            })
            .act("mistake", |s| {
                let field = s.find("Generator");
                s.move_to(field.origin + gpui::point(gpui::px(80.0), gpui::px(36.0)));
                s.advance(Duration::from_millis(400));
            })
            .act("issues", |s| s.click("Line 2: No data element has the uid unknownDE01")),
        Story::new("DHIS2", "Rule", (608.0, 344.0), rule)
            .act("functions", |s| {
                s.click("Condition");
                s.keys("cmd-down");
                s.type_text("&& d2:has");
            })
            .act("variables", |s| {
                s.click("Condition");
                s.keys("cmd-down");
                s.type_text("&& V{event_");
            })
            // the names an older server lacks are plain names in every open editor
            .act("older_server", |s| {
                s.update(|_, cx| {
                    let names = Dhis2Names::new(["d2:hasValue", "d2:daysBetween"], ["current_date"]);
                    register_plugins(cx, [dhis2_plugin(&names)]);
                });
            }),
    ]
}
