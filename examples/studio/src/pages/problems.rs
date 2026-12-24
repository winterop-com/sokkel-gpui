//! What the editor's checks found, a row each; pressing one goes to it in the editor.

use std::rc::Rc;

use gpui::{Context, SharedString, Window, px};
use sokkel_gpui::{Cell, CodeProblem, Column, MarkTone, StackPlace, Table, dot, tokens};

use crate::app::{Hand, Studio};
use crate::model::counted;

pub fn draw(
    id: &'static str,
    problems: Rc<[CodeProblem]>,
    empty: &'static str,
    reveal: impl Fn(&mut Studio, &CodeProblem, &mut Window, &mut Context<Studio>) + 'static,
    hand: &Hand,
) -> Table<CodeProblem> {
    let columns = [
        Column::drawn("tone", "Kind", |problem: &CodeProblem, window, cx| {
            let ink = match problem.tone {
                MarkTone::Error => "critical",
                MarkTone::Warning => "warning",
                MarkTone::Info => "info",
            };
            Cell::element(dot(px(8.0), tokens(window, cx).color(ink)))
        })
        .width(px(40.0))
        .stack(StackPlace::Lead),
        Column::new("message", "Problem", |problem: &CodeProblem| {
            Cell::text(problem.message.clone())
        })
        .share(px(192.0), 1.0)
        .stack(StackPlace::Primary),
        Column::new("where", "Line", |problem: &CodeProblem| {
            Cell::text(format!("line {}", problem.line))
        })
        .width(px(96.0))
        .end()
        .stack(StackPlace::Secondary),
    ];
    let key = |problem: &CodeProblem| {
        SharedString::from(format!(
            "{}-{}-{}",
            problem.range.start, problem.range.end, problem.message
        ))
    };
    Table::new(id, "Problems", problems.to_vec(), key, columns)
        .list()
        .bar(false)
        .no_heads()
        .unframed()
        .fill()
        .min_width(None)
        .fixed_columns()
        .row_words(|count| counted(count as f64, "problem", None))
        .empty(empty)
        .on_open(hand.hear(move |app, problem: &CodeProblem, window, cx| reveal(app, problem, window, cx)))
}
