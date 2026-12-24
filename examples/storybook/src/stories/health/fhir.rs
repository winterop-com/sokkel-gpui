use std::time::Duration;

use gpui::{AnyView, App, Entity, Window, point, prelude::*, px};
use sokkel_gpui::plugins::register_plugins;
use sokkel_gpui::{CodeCompletion, CodeEditor, CodeEditorState, CodeLanguage, CodeSize, CodeVariant, CompletionKind};
use sokkel_gpui_fhir::{CQL, fhir};

use super::{Expression, column, mark, page};
use crate::Story;

const WEIGHT: &str = "// The latest body weight in kilograms, measured this year
Observation
  .where(status in ('final' | 'amended'))
  .where(code.coding.exists(system = %loinc and code = '29463-7'))
  .where(effective.ofType(dateTime) >= @2026-01-01T00:00:00Z)
  /* the unit is checked,
     never converted */
  .where(value.ofType(Quantity).code = 'kg')
  .last()";

const NAME: &str = "Patient.name.where(use = 'official' and $this.family.exist())\n  .given.first() & ' of the harbor";

const LIBRARY: &str = "library BodyWeight version '1.0.0'

using FHIR version '4.0.1'

codesystem \"LOINC\": 'http://loinc.org'
code \"Body weight\": '29463-7' from \"LOINC\"

parameter \"Measurement Period\" Interval<DateTime>
  default Interval[@2026-01-01T00:00:00.0, @2027-01-01T00:00:00.0)

context Patient

/* The weights taken in the period,
   latest first. */
define \"Weights in Period\":
  [Observation: \"Body weight\"] O
    where O.status in { 'final', 'amended' }
      and O.effective during \"Measurement Period\"
    sort by effective descending

define \"Latest Weight\":
  First(\"Weights in Term\").value as Quantity

define \"Heavy Adult\":
  AgeInYears() >= 18 and ";

fn functions(_: &str, before: &str) -> Vec<CodeCompletion> {
    let known = [
        ("where", "(criteria)", "The items the criteria hold for."),
        (
            "exists",
            "(criteria)",
            "Whether any item is there, or any the criteria hold for.",
        ),
        ("ofType", "(type)", "The items of that type."),
        ("first", "()", "The first item."),
        ("last", "()", "The last item."),
        ("select", "(projection)", "What the projection gives for each item."),
    ];
    if !before.ends_with('.') {
        return Vec::new();
    }
    let word = |(name, takes, info): (&'static str, &'static str, &'static str)| {
        let word = CodeCompletion::new(name)
            .kind(CompletionKind::Function)
            .detail(takes)
            .info(info);
        word.apply(format!("{name}("))
    };
    known.map(word).into()
}

fn definitions(_: &str, _: &str) -> Vec<CodeCompletion> {
    let names = ["Weights in Period", "Latest Weight", "Measurement Period"];
    let names = names.map(|name| {
        CodeCompletion::new(name)
            .kind(CompletionKind::Variable)
            .apply(format!("\"{name}\""))
    });
    let words = ["exists", "where", "with", "within", "without"]
        .map(|word| CodeCompletion::new(word).kind(CompletionKind::Keyword));
    names.into_iter().chain(words).collect()
}

fn fhirpath(window: &mut Window, cx: &mut App) -> AnyView {
    register_plugins(cx, [fhir()]);
    let draw = |states: &[Entity<CodeEditorState>], window: &mut Window, cx: &mut App| {
        let field = |label, finding, cx: &App| Expression {
            label,
            help: None,
            language: CodeLanguage::for_media_type("text/fhirpath", cx),
            offer: functions,
            finding,
            line_numbers: true,
        };
        let weight = field("Expression", None, cx);
        let name = field("Name", Some(("exist()", "FHIRPath has no function exist")), cx);
        column()
            .child(weight.draw(&states[0], window, cx))
            .child(name.draw(&states[1], window, cx))
    };
    page(&[WEIGHT, NAME], draw, window, cx)
}

fn cql(window: &mut Window, cx: &mut App) -> AnyView {
    register_plugins(cx, [fhir()]);
    let draw = |states: &[Entity<CodeEditorState>], _: &mut Window, cx: &mut App| {
        let unknown = ("\"Weights in Term\"", "The library defines no \"Weights in Term\"");
        let marks = mark(&states[0], unknown, cx).into_iter().map(|(_, mark)| mark);
        column().h(px(560.0)).child(
            CodeEditor::new(&states[0], "Library")
                .language(CodeLanguage::Plugin(CQL))
                .variant(CodeVariant::Pane)
                .size(CodeSize::Sm)
                .bracket_colors(true)
                .complete(definitions)
                .marks(marks.collect()),
        )
    };
    page(&[LIBRARY], draw, window, cx)
}

pub(super) fn stories() -> Vec<Story> {
    vec![
        Story::new("FHIR", "FHIRPath", (608.0, 408.0), fhirpath).act("functions", |s| {
            s.click("Expression");
            s.keys("cmd-down");
            s.type_text("\n  .");
            s.type_text("s");
        }),
        Story::new("FHIR", "CQL", (608.0, 608.0), cql)
            .act("definitions", |s| {
                s.click("Library");
                s.keys("cmd-down");
                s.type_text("w");
            })
            .act("mistake", |s| {
                let pane = s.find("Library");
                s.move_to(pane.origin + point(px(160.0), px(8.0 + 21.5 * 18.0)));
                s.advance(Duration::from_millis(400));
            }),
    ]
}
