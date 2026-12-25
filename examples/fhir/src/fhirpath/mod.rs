//! FHIRPath as the npm package `fhirpath` 5.2.3 evaluates it against R4, for what the workbench's
//! server keeps: read by its grammar with ANTLR's errors, and evaluated with its functions, its
//! rules for what is the same, and its messages.

mod eval;
mod functions;
mod lex;
mod math;
mod model;
mod moment;
mod number;
mod parse;
mod quantity;
mod same;
mod text;
mod units;
mod value;

use std::sync::atomic::AtomicBool;

use serde_json::Value;
use sokkel_gpui::dates::Zone;

use eval::Engine;
pub use parse::{Expr, parse};

/// Evaluates an expression that was read against a resource, with variables bound to texts, on
/// the clock of `zone` at `now`. `stop` ends it early.
pub fn evaluate(
    expr: &Expr,
    subject: &Value,
    vars: &[(&'static str, &str)],
    now: i64,
    zone: &Zone,
    stop: &AtomicBool,
) -> Result<Vec<Value>, String> {
    let found = Engine::new(subject, vars, now, zone, stop).run(expr)?;
    let mut answer = Vec::new();
    let mut held = 0;
    for value in found.iter().map(value::Item::data).filter(|value| !value.is_null()) {
        let value = value.json();
        held += parts(&value);
        if held > MAX_ANSWER {
            return Err(eval::STOPPED.to_owned());
        }
        answer.push(value);
    }
    Ok(answer)
}

/// The most values an answer holds, those within others counted too: the whole server some times
/// over.
const MAX_ANSWER: usize = 1_000_000;

fn parts(value: &Value) -> usize {
    1 + match value {
        Value::Array(items) => items.iter().map(parts).sum(),
        Value::Object(fields) => fields.values().map(parts).sum(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn ask(expression: &str) -> Result<Vec<Value>, String> {
        let subject = json!({
            "resourceType": "Patient",
            "id": "p1",
            "birthDate": "1950-01-31",
            "name": [{ "given": ["Ada", "Bo"], "family": "Harbor" }],
        });
        let stop = AtomicBool::new(false);
        evaluate(
            &parse(expression)?,
            &subject,
            &[],
            1_794_992_400_000,
            &Zone::utc(),
            &stop,
        )
    }

    #[test]
    fn a_path_and_its_functions() {
        assert_eq!(ask("Patient.name.given.first()"), Ok(vec![json!("Ada")]));
        assert_eq!(
            ask("name.where(family = 'Harbor').given.count() + 1"),
            Ok(vec![json!(3)])
        );
        assert_eq!(ask("birthDate + 1 month"), Ok(vec![json!("1950-02-28")]));
        assert_eq!(ask("5 'kg' > 4000 'g'"), Ok(vec![json!(true)]));
        assert_eq!(ask("nope()"), Err("Not implemented: nope".to_owned()));
    }

    #[test]
    fn what_never_ends_is_stopped() {
        assert_eq!(ask("(1).repeat($this + 1)"), Err(eval::STOPPED.to_owned()));
        let doubled = format!("'{}'{}", "a".repeat(1000), ".select($this & $this)".repeat(40));
        assert!(ask(&doubled).is_err());
    }

    #[test]
    fn a_deep_expression_fits_a_small_stack() {
        let run = || {
            let nested = format!("{}1{}", "iif(true, ".repeat(60), ")".repeat(60));
            assert_eq!(ask(&nested), Ok(vec![json!(1)]));
            let sums = format!("{}1{}", "(1 + ".repeat(30), ")".repeat(30));
            assert_eq!(ask(&sums), Ok(vec![json!(31)]));
            let deep = (0..120).fold(json!("x"), |inner, _| json!({ "a": inner }));
            let stop = AtomicBool::new(false);
            let expr = parse("descendants().count() + (%resource = %context).toInteger()").unwrap();
            assert!(evaluate(&expr, &deep, &[], 0, &Zone::utc(), &stop).is_ok());
        };
        let small = std::thread::Builder::new().stack_size(512 * 1024);
        small.spawn(run).unwrap().join().unwrap();
    }
}
