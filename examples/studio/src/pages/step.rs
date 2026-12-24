//! The chosen step's settings, drawn from the pipeline's schema and written back into the YAML as
//! they change.

use gpui::{AnyElement, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ControlSize, Empty, Fielded as _, PropertyGroup, PropertyRow, SchemaForm, SchemaFormLayout, TextExt, TextField,
    TextRole, col, row, scroll_area, tokens,
};

use super::canvas::kind_icon;
use crate::app::Studio;
use crate::desk::StepForm;
use crate::pipeline::{Pipeline, kind_docs};
use crate::pipeline_edit::is_step_id;

/// Why a step cannot take an id.
pub fn refusal(pipeline: &Pipeline, id: &str, next: &str) -> Option<SharedString> {
    if !is_step_id(next) {
        return Some("Lowercase letters, digits and dashes, starting with a letter.".into());
    }
    let taken = next != id && pipeline.steps.iter().any(|step| step.id == next);
    taken.then(|| format!("Another step is named {next}.").into())
}

pub fn draw(pipeline: &Pipeline, held: Option<&StepForm>, window: &mut Window, cx: &mut Context<Studio>) -> AnyElement {
    let Some(held) = held else {
        return Empty::new("no-step", "No step chosen")
            .description("Choose a step on the graph to set it here.")
            .into_any_element();
    };
    let t = tokens(window, cx);
    let refused = refusal(pipeline, &held.step, &held.id.read(cx).value());
    let about = row()
        .items_start()
        .gap(px(8.0))
        .children(kind_icon(&held.kind).map(|icon| {
            let icon = icon.size(px(16.0)).ink(t.color("muted-foreground"));
            div().flex_none().mt(px(2.0)).child(icon)
        }))
        .child(
            col()
                .min_w_0()
                .gap(px(2.0))
                .child(div().code_role(&t, TextRole::Body).child(held.kind.clone()))
                .child(
                    div()
                        .text_role(&t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .child(kind_docs(&held.kind).unwrap_or_default()),
                ),
        );
    let id = TextField::new(&held.id, "Id")
        .hide_label()
        .mono()
        .size(ControlSize::Sm)
        .error(refused);
    let id = PropertyRow::new("step-id", "Id")
        .explain(Some(
            "What needs and references name the step by; renaming it renames them too.".into(),
        ))
        .child(id);
    let settings = col()
        .gap(px(8.0))
        .child(PropertyGroup::new().child(id))
        .child(SchemaForm::new(&held.form).layout(SchemaFormLayout::Inline));
    let scroll = SharedString::from(format!("step-{}", held.step));
    scroll_area(scroll, window, cx, |area| {
        area.child(col().p(px(12.0)).gap(px(12.0)).child(about).child(settings))
    })
    .size_full()
    .into_any_element()
}
