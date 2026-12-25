//! One model: its facts, where it is kept, its files, its card, and what a new chat with it starts
//! from.

use gpui::{AnyElement, Context, Window, prelude::*, px};
use sokkel_gpui::{
    AsideWidth, Cell, Chip, Column, CopyButton, DescriptionList, Fact, Fielded, MarkdownScale, MarkdownView,
    NumberField, PageHeader, PageState, Section, SliderField, Sort, Split, Table, TagChips, TermWidth, TextField,
    Typed, col, icons,
    numbers::{locale_number, to_fixed},
    row, tokens, zone,
};

use super::{code, memory_chip, small};
use crate::app::{Hand, Models, PromptOf};
use crate::data::catalog::quant_note;
use crate::data::disk::model_path;
use crate::data::format::{bytes, context, counted, day, params};
use crate::data::model::{FileRole, Model, ModelFile, Sampling, default_sampling};
use crate::data::seed::model_memory;

const TERM: TermWidth = TermWidth::Fixed(px(128.0));

fn columns() -> [Column<ModelFile>; 3] {
    [
        Column::new("name", "File", |file: &ModelFile| Cell::code(file.name.clone()))
            .share(px(192.0), 1.0)
            .sort(|file| file.name.clone()),
        Column::drawn("role", "Role", |file: &ModelFile, _, cx| match file.role {
            FileRole::Weights => Cell::element(Chip::status("role", "ready", cx).label("loads")),
            role => Cell::text(role.key()).muted(),
        })
        .width(px(112.0))
        .sort(|file| file.role.key()),
        Column::new("size", "Size", |file: &ModelFile| bytes(file.size))
            .width(px(104.0))
            .end()
            .sort(|file| file.size),
    ]
}

/// Changes what a new chat with the model starts from.
fn set(
    hand: &Hand,
    model: &Model,
    change: impl Fn(&mut Sampling, f64) + 'static,
) -> impl Fn(&f64, &mut Window, &mut gpui::App) + 'static {
    let id = model.id.clone();
    hand.hear(move |app, value: &f64, _, _| {
        let defaults = |model: &mut Model| change(&mut model.defaults, *value);
        app.engine.models.update(&id, defaults).ok();
    })
}

fn defaults(app: &mut Models, model: &Model, hand: &Hand, window: &mut Window, cx: &mut Context<Models>) -> Section {
    let (sampling, most) = (&model.defaults, model.context);
    app.write_prompt(PromptOf::Model(model.id.clone()), &sampling.system, window, cx);
    let temperature = SliderField::new("temperature", "Temperature")
        .editable()
        .value(sampling.temperature)
        .max(2.0)
        .step(0.05)
        .format(|value| to_fixed(value, 2))
        .help("Higher is more varied, lower more literal. 0 always answers alike.")
        .on_change(set(hand, model, |defaults, value| defaults.temperature = value));
    let top_p = SliderField::new("top-p", "Top p")
        .editable()
        .value(sampling.top_p)
        .max(1.0)
        .step(0.05)
        .format(|value| to_fixed(value, 2))
        .help("Only the likeliest tokens up to this share are drawn from.")
        .on_change(set(hand, model, |defaults, value| defaults.top_p = value));
    let change = set(hand, model, |defaults, value| defaults.max_tokens = value);
    let max_tokens = NumberField::new("max-tokens", "Max tokens")
        .hint(format!("up to {}", locale_number(most)))
        .integer()
        .step(64.0)
        .min(1.0)
        .max(most)
        .value(sampling.max_tokens)
        .on_change(move |value: &Option<f64>, window, cx| {
            if let Some(value) = value.filter(|value| (1.0..=most).contains(value)) {
                change(&value, window, cx);
            }
        });
    let system = TextField::area(&app.prompt, "System prompt")
        .rows(4)
        .help("Said to the model before every conversation with it starts.");
    let id = model.id.clone();
    let reset = small("reset", "Reset to the app's defaults")
        .outline()
        .icon(icons::ROTATE_CCW)
        .on_click(hand.press(move |app, window, cx| {
            let fresh = default_sampling();
            app.set_prompt(&fresh.system, window, cx);
            app.engine.models.update(&id, |model| model.defaults = fresh).ok();
        }));
    Section::new("defaults", "Defaults for new chats")
        .description(
            "Each new conversation with it starts from these; a conversation's own settings change only that one.",
        )
        .child(
            col()
                .gap(px(16.0))
                .child(temperature)
                .child(top_p)
                .child(max_tokens)
                .child(system)
                .child(row().child(reset)),
        )
}

fn in_use(app: &Models, model: &Model, window: &Window, cx: &Context<Models>) -> Section {
    let (held, zone) = (app.held(&model.id), zone(cx));
    let talks = app.engine.conversations.rows().iter();
    let talks = talks.filter(|talk| talk.model == model.id).count();
    let said = match talks {
        0 => "none".to_owned(),
        talks => counted(talks as f64, "conversation"),
    };
    let used = model
        .used
        .map_or_else(|| "never".to_owned(), |used| day(used as i64, &zone));
    let memory = held.map_or_else(|| model_memory(model), |held| held.memory);
    Section::new("use", "In use").child(
        DescriptionList::new([
            Fact::element("Runner", memory_chip(held, window, cx)),
            Fact::new("Memory", bytes(memory)).numeric(),
            Fact::new("Conversations", said).numeric(),
            Fact::new("Last used", used),
        ])
        .term_width(TERM),
    )
}

fn details(app: &Models, model: &Model, window: &Window, cx: &Context<Models>) -> Section {
    let mut tags: Vec<String> = model.capabilities.iter().map(|one| one.key().to_owned()).collect();
    for tag in &model.tags {
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    let path = model_path(&app.engine.prefs.root, model);
    let kept = row()
        .min_w_0()
        .gap(px(2.0))
        .child(code(path.clone(), window, cx))
        .child(
            CopyButton::new("copy", path)
                .words("Copy the path", "Copied")
                .size(sokkel_gpui::ControlSize::Xs),
        );
    let rounding = quant_note(&model.quant).unwrap_or("as published");
    let facts = DescriptionList::new([
        Fact::new("Publisher", model.publisher.clone()),
        Fact::new("Family", model.family.clone()),
        Fact::new("Parameters", params(model.params)).numeric(),
        Fact::new("Rounding", format!("{}: {rounding}", model.quant)),
        Fact::new("Format", format!("{}: {}", model.format.key(), model.format.note())),
        Fact::new("Size", bytes(model.size)).numeric(),
        Fact::new("Context", format!("{} tokens", locale_number(model.context))).numeric(),
        Fact::new("Source", model.source.label()),
        Fact::new("Added", day(model.added, &zone(cx))),
        Fact::element("Path", kept),
    ])
    .term_width(TERM);
    Section::new("details", "Details").child(
        col()
            .gap(px(16.0))
            .child(TagChips::new("tags", tags).wrap())
            .child(facts),
    )
}

pub fn draw(app: &mut Models, id: &str, hand: &Hand, window: &mut Window, cx: &mut Context<Models>) -> Vec<AnyElement> {
    let Some(model) = app.engine.model(id).cloned() else {
        let gone = format!("No model {id} is in the library. It may have been deleted.");
        return vec![PageState::empty("gone", gone).into_any_element()];
    };
    let act = |act: fn(&mut Models, &str, &mut Window, &mut Context<Models>)| {
        let id = model.id.clone();
        hand.press(move |app, window, cx| act(app, &id, window, cx))
    };
    let turn = match app.held(id) {
        None => small("load", "Load")
            .icon(icons::CPU)
            .on_click(act(|app, id, window, cx| app.load(id, window, cx))),
        Some(_) => small("unload", "Unload")
            .icon(icons::POWER_OFF)
            .on_click(act(|app, id, window, cx| app.unload(id, window, cx))),
    };
    let header = PageHeader::new("header", model.name.clone())
        .code(format!(
            "{} \u{b7} {} \u{b7} {}",
            model.publisher,
            model.quant,
            model.format.key()
        ))
        .description(format!(
            "{} parameters \u{b7} {} \u{b7} {} context",
            params(model.params),
            bytes(model.size),
            context(model.context)
        ))
        .action(
            small("delete", "Delete")
                .outline()
                .icon(icons::TRASH_2)
                .on_click(act(|app, id, window, cx| {
                    app.ask_delete(vec![id.to_owned()], window, cx)
                })),
        )
        .action(turn.outline())
        .action(
            small("chat", "Chat")
                .icon(icons::MESSAGE_SQUARE_PLUS)
                .on_click(act(|app, id, window, cx| app.chat_with(id, window, cx))),
        );

    let gap = tokens(window, cx).density("page-gap");
    let aside = col()
        .gap(gap)
        .child(defaults(app, &model, hand, window, cx))
        .child(in_use(app, &model, window, cx));
    let files = Table::new(
        "files",
        "Files",
        model.files.clone(),
        |file: &ModelFile| file.name.clone().into(),
        columns(),
    )
    .list()
    .unframed()
    .fixed_columns()
    .default_sort(Sort::down("size"));
    let main = col()
        .gap(gap)
        .child(details(app, &model, window, cx))
        .child(
            Section::new("files", "Files")
                .meta(format!("{} \u{b7} {}", model.files.len(), bytes(model.size)))
                .flush()
                .child(files),
        )
        .child(
            Section::new("card", "Card")
                .child(MarkdownView::new(("card", 0_usize), model.card.clone()).scale(MarkdownScale::Document)),
        );
    vec![
        header.into_any_element(),
        Split::new("split", main, aside)
            .width(AsideWidth::Lg)
            .into_any_element(),
    ]
}
