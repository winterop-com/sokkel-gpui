//! The panel beside a conversation: the model it asks and how that answers.

use gpui::{Context, Window, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, DescriptionList, Fact, Fielded, NumberField, PaneTab, PanelSection, SidePanel, SliderField,
    TermWidth, TextField, Typed, col, icons,
    numbers::{locale_number, to_fixed},
    row,
};

use super::{help, memory_chip, model_select, small};
use crate::app::{Hand, Models, PromptOf};
use crate::data::format::{bytes, context};
use crate::data::model::{Conversation, Model, Sampling};
use crate::data::seed::model_memory;
use crate::engine::generate::rate_of;
use crate::js::round;

/// System prompts a person reaches for often, each by its first words.
const PRESETS: [(&str, &str); 3] = [
    ("Answer briefly", "Answer briefly, in one short paragraph."),
    (
        "You review code",
        "You review code. Point at the line, say what is wrong and how to fix it.",
    ),
    (
        "You are a helpful assistant",
        "You are a helpful assistant. Answer plainly and say when you are not sure.",
    ),
];

fn facts(app: &Models, model: &Model, window: &Window, cx: &Context<Models>) -> DescriptionList {
    DescriptionList::new([
        Fact::element("Runner", memory_chip(app.held(&model.id), window, cx)),
        Fact::new("Size", bytes(model.size)).numeric(),
        Fact::new("Memory", bytes(model_memory(model))).numeric(),
        Fact::new("Context", format!("{} tokens", context(model.context))).numeric(),
        Fact::new("Pace", format!("about {} tok/s", round(rate_of(model)))).numeric(),
    ])
    .term_width(TermWidth::Fixed(px(104.0)))
}

pub fn panel(
    app: &mut Models,
    talk: &Conversation,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Models>,
) -> SidePanel {
    let settings = &talk.settings;
    app.write_prompt(PromptOf::Talk(talk.id.clone()), &settings.system, window, cx);
    let model = app.engine.model(&talk.model);
    let set = |change: fn(&mut Sampling, f64)| {
        let id = talk.id.clone();
        hand.hear(move |app, value: &f64, _, _| {
            app.engine.set_settings(&id, |settings| change(settings, *value));
        })
    };
    let slider = |id: &'static str, label: &'static str| {
        SliderField::new(id, label)
            .editable()
            .step(0.05)
            .format(|value| to_fixed(value, 2))
    };

    let id = talk.id.clone();
    let choose = model_select(
        "panel-model",
        "Model",
        &talk.model,
        app.engine.models.rows(),
        hand.hear(move |app, model: &gpui::SharedString, _, _| {
            app.engine.set_model(&id, model);
        }),
    )
    .full();
    let about = match model {
        Some(model) => facts(app, model, window, cx).into_any_element(),
        None => help("This model is no longer in the library. Pick another.", window, cx).into_any_element(),
    };
    let sampling = col()
        .gap(px(16.0))
        .child(
            slider("temperature", "Temperature")
                .value(settings.temperature)
                .max(2.0)
                .help("Higher is more varied, lower more literal. At 0 asking again gives the same answer.")
                .on_change(set(|settings, value| settings.temperature = value)),
        )
        .child(
            slider("top-p", "Top p")
                .value(settings.top_p)
                .max(1.0)
                .help("Only the likeliest tokens up to this share are drawn from.")
                .on_change(set(|settings, value| settings.top_p = value)),
        );
    let length = set(|settings, value| settings.max_tokens = value);
    let mut most = NumberField::new("max-tokens", "Max tokens")
        .help("An answer stops here, its usage line saying so.")
        .integer()
        .step(64.0)
        .min(1.0)
        .value(settings.max_tokens)
        .on_change(move |value: &Option<f64>, window, cx| {
            if let Some(value) = value.filter(|value| *value >= 1.0) {
                length(&value, window, cx);
            }
        });
    if let Some(model) = model {
        most = most
            .max(model.context)
            .hint(format!("up to {}", locale_number(model.context)));
    }
    let presets = PRESETS.map(|(label, preset)| {
        let id = talk.id.clone();
        Button::new(label, label)
            .size(ControlSize::Xs)
            .outline()
            .on_click(hand.press(move |app, window, cx| {
                app.set_prompt(preset, window, cx);
                app.engine
                    .set_settings(&id, |settings| preset.clone_into(&mut settings.system));
            }))
    });
    let system = col()
        .gap(px(8.0))
        .child(
            TextField::area(&app.prompt, "System prompt")
                .rows(5)
                .help("Said to the model before the conversation. Asking it to be brief keeps answers to a paragraph."),
        )
        .child(row().flex_wrap().gap(px(4.0)).children(presets));

    let mut sections = col()
        .child(PanelSection::new("Model").child(col().gap(px(12.0)).child(choose).child(about)))
        .child(PanelSection::new("Sampling").child(sampling))
        .child(PanelSection::new("Length").child(most))
        .child(PanelSection::new("System prompt").last(model.is_none()).child(system));
    if let Some(model) = model {
        let (id, defaults) = (talk.id.clone(), model.defaults.clone());
        let back = small("defaults", format!("Back to {}'s defaults", model.name))
            .outline()
            .icon(icons::ROTATE_CCW)
            .on_click(hand.press(move |app, window, cx| {
                app.set_prompt(&defaults.system, window, cx);
                app.engine.set_settings(&id, |settings| settings.clone_from(&defaults));
            }));
        sections = sections.child(PanelSection::new("Defaults").last(true).child(row().child(back)));
    }
    SidePanel::new("settings", [PaneTab::new("settings", "Settings").content(sections)])
}
