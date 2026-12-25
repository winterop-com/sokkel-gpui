//! One prompt sent to two, three or four models side by side, each column streaming its answer
//! with its usage under it.

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::numbers::{locale_number, to_fixed};
use sokkel_gpui::{
    AnswerColumn, AnswerStage, Columns, Composer, ControlSize, Empty, IconButton, Moved, NumberField, PageHeader,
    Section, Select, SelectOption, ShowMore, SliderField, Sorting, TextExt, TextRole, Typed, Zone, col, icons, row,
    tokens, zone,
};

use super::chat::usage_line;
use super::{model_select, small};
use crate::app::{Draft, Hand, Models};
use crate::data::format::{bytes, clock, day};
use crate::data::model::{ColumnState, CompareColumn, Comparison};
use crate::engine::{Phase, compare_key, usage_of};
use crate::js::slice16;

/// The most models one prompt goes to.
const MOST: usize = 4;

/// What stands for a comparison's address before it is asked.
pub const NEW: &str = "new";

/// Each chosen model's key: its id, with how many times it was chosen before when it is chosen
/// twice.
fn keys(models: &[String]) -> Vec<String> {
    let key = |(at, model): (usize, &String)| {
        let before = models[..at].iter().filter(|one| *one == model).count();
        match before {
            0 => model.clone(),
            before => format!("{model}:{before}"),
        }
    };
    models.iter().enumerate().map(key).collect()
}

fn when(comparison: &Comparison, zone: &Zone) -> String {
    format!("{} {}", day(comparison.time, zone), clock(comparison.time, zone))
}

fn header(app: &Models, shown: Option<&Comparison>, hand: &Hand, zone: &Zone) -> PageHeader {
    let mut sorted: Vec<&Comparison> = app.engine.comparisons.rows().iter().collect();
    sorted.sort_by_key(|one| std::cmp::Reverse(one.time));
    let mut header = PageHeader::new("header", "Compare");
    if let Some(shown) = shown {
        header = header.count(format!("{} models", shown.columns.len()));
    }
    if !sorted.is_empty() {
        let options = sorted
            .iter()
            .map(|one| SelectOption::new(one.id.clone(), when(one, zone)).detail(slice16(&one.prompt, 40)));
        let opens = hand.clone();
        let earlier = Select::new("earlier", "Earlier comparisons", options.collect::<Vec<_>>())
            .value(shown.map(|one| one.id.clone().into()))
            .placeholder("Earlier")
            .size(ControlSize::Sm)
            .on_change(move |id: &SharedString, window, cx| opens.go(format!("compare/{id}"))(window, cx));
        header = header.action(div().max_w(px(224.0)).child(earlier));
    }
    if let Some(shown) = shown {
        let id = shown.id.clone();
        header = header.action(
            IconButton::new("delete", icons::TRASH_2, "Delete this comparison").on_click(hand.press(
                move |app, window, cx| {
                    app.run(window, cx, |engine| {
                        engine.stop_comparison(&id);
                        engine.comparisons.remove(&id).ok();
                    });
                    app.frame.go(&format!("compare/{NEW}"));
                },
            )),
        );
    }
    header
}

/// The models asked, in the order their columns stand, each with a grip.
fn models(app: &Models, hand: &Hand, window: &mut Window, cx: &mut Context<Models>) -> impl IntoElement + use<> {
    let (engine, chosen) = (&app.engine, &app.desk.compare.models);
    let named = |id: &String| match engine.model(id) {
        Some(model) => format!("{} {}", model.name, model.quant),
        None => id.clone(),
    };
    let items = keys(chosen).into_iter().zip(chosen);
    let items: Vec<(SharedString, SharedString)> = items.map(|(key, id)| (key.into(), named(id).into())).collect();
    let sorting = Sorting::new("models", items, window, cx)
        .grid()
        .on_move(hand.hear(|app, moved: &Moved, _, _| {
            let models = &mut app.desk.compare.models;
            let model = models.remove(moved.from);
            models.insert(moved.to, model);
        }));
    let mut line = row().flex_wrap().gap(px(8.0));
    for at in sorting.order(cx) {
        let select = model_select(
            "model",
            format!("Model {}", at + 1),
            &chosen[at],
            engine.models.rows(),
            hand.hear(move |app, model: &SharedString, _, _| {
                app.desk.compare.models[at] = model.to_string();
            }),
        );
        let away = (chosen.len() > 2).then(|| {
            IconButton::new("away", icons::X, format!("Take model {} away", at + 1)).on_click(hand.press(
                move |app, _, _| {
                    app.desk.compare.models.remove(at);
                },
            ))
        });
        let item = row()
            .gap(px(2.0))
            .when(sorting.moving(at, cx), |item| item.opacity(0.5))
            .child(sorting.grip(at, window, cx))
            .child(div().id(("model", at)).child(select))
            .child(div().id(("away", at)).children(away));
        line = line.child(sorting.item(at, item));
    }
    let free = engine.models.rows().iter().find(|model| !chosen.contains(&model.id));
    if let Some(free) = free.filter(|_| chosen.len() < MOST) {
        let id = free.id.clone();
        line = line.child(
            small("add", "Add a model")
                .outline()
                .icon(icons::PLUS)
                .on_click(hand.press(move |app, _, _| app.desk.compare.models.push(id.clone()))),
        );
    }
    sorting.area(line, cx)
}

/// The models chosen that the library still has.
fn picked(app: &Models) -> Vec<String> {
    let chosen = app.desk.compare.models.iter();
    chosen.filter(|id| app.engine.model(id).is_some()).cloned().collect()
}

fn ask(
    app: &Models,
    shown: Option<&Comparison>,
    running: bool,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Models>,
) -> Section {
    let draft = &app.desk.compare;
    let picked = picked(app).len();
    let settings = Columns::fitting("settings", 2, px(224.0))
        .gap(px(24.0))
        .child(
            SliderField::new("temperature", "Temperature")
                .editable()
                .value(draft.temperature)
                .max(2.0)
                .step(0.05)
                .format(|value| to_fixed(value, 2))
                .on_change(hand.hear(|app, value: &f64, _, _| app.desk.compare.temperature = *value)),
        )
        .child(
            NumberField::new("max-tokens", "Max tokens")
                .integer()
                .step(64.0)
                .min(1.0)
                .max(8192.0)
                .value(draft.max_tokens)
                .on_change(hand.hear(|app, value: &Option<f64>, _, _| {
                    if let Some(value) = value.filter(|value| *value >= 1.0) {
                        app.desk.compare.max_tokens = value;
                    }
                })),
        );
    let placeholder = match picked {
        0 | 1 => "Choose two models first".to_owned(),
        picked => format!("Prompt for the {picked} models"),
    };
    let stops = shown.map(|one| one.id.clone());
    let composer = Composer::new(&app.compare)
        .placeholder(placeholder)
        .send_label("Run")
        .busy(running)
        .disabled(picked < 2)
        .on_change(hand.hear(|app, text: &SharedString, _, _| app.desk.compare.prompt = text.to_string()))
        .on_send(hand.hear(|app, _: &SharedString, window, cx| app.compare_drafted(window, cx)))
        .on_stop(hand.press(move |app, window, cx| {
            if let Some(id) = &stops {
                app.run(window, cx, |engine| engine.stop_comparison(id));
            }
        }));
    Section::new("prompt", "Prompt")
        .description(
            "Sent to every model chosen, each answering on its own at the same settings, in columns in the order the \
             models stand here.",
        )
        .child(
            col()
                .gap(px(16.0))
                .child(models(app, hand, window, cx))
                .child(settings)
                .child(composer),
        )
}

/// One column: what is being written while it streams, else what was kept.
fn answer(
    app: &Models,
    comparison: &Comparison,
    at: usize,
    column: &CompareColumn,
    running: bool,
    hand: &Hand,
) -> AnswerColumn {
    let engine = &app.engine;
    let live = engine.live_of(&compare_key(&comparison.id, at));
    let model = engine.model(&column.model);
    let stage = match live.map(|live| live.phase) {
        Some(Phase::Loading | Phase::Waiting) => AnswerStage::Waiting,
        Some(Phase::Done) => AnswerStage::Done,
        Some(Phase::Stopped) => AnswerStage::Stopped,
        Some(Phase::Failed) => AnswerStage::Failed,
        Some(_) => AnswerStage::Streaming,
        None => match column.state {
            ColumnState::Waiting => AnswerStage::Waiting,
            ColumnState::Streaming => AnswerStage::Streaming,
            ColumnState::Done => AnswerStage::Done,
            ColumnState::Stopped => AnswerStage::Stopped,
            ColumnState::Failed => AnswerStage::Failed,
        },
    };
    let detail = match model {
        None => "not in the library".to_owned(),
        Some(model) => {
            let loading = live.is_some_and(|live| live.phase == Phase::Loading);
            let loading = if loading { " \u{b7} loading" } else { "" };
            format!("{} \u{b7} {}{loading}", model.quant, bytes(model.size))
        }
    };
    let (text, reasoning, problem) = match live {
        Some(live) => (&live.text, Some(&live.reasoning), live.problem.as_ref()),
        None => (&column.text, column.reasoning.as_ref(), column.problem.as_ref()),
    };
    let usage = match live.filter(|live| live.first.is_some()) {
        Some(live) => Some(usage_of(live, engine.now())),
        None => column.usage.clone(),
    };
    let act = |act: fn(&mut Models, &str, usize, &mut Window, &mut Context<Models>)| {
        let id = comparison.id.clone();
        hand.press(move |app, window, cx| act(app, &id, at, window, cx))
    };
    let mut answer = AnswerColumn::new(
        ("answer", at),
        engine.name_of(&column.model).to_owned(),
        stage,
        text.clone(),
    )
    .detail(Some(detail.into()))
    .usage(usage.map(|usage| usage_line(&usage, false)))
    .problem(problem.cloned().map(Into::into))
    .on_stop(act(|app, id, at, window, cx| {
        app.run(window, cx, |engine| engine.stop_column(id, at));
    }))
    .on_retry(act(|app, id, at, window, cx| {
        app.run(window, cx, |engine| engine.rerun_column(id, at));
    }));
    if let Some(reasoning) = reasoning.filter(|reasoning| !reasoning.is_empty()) {
        answer = answer.reasoning(reasoning.clone());
    }
    if comparison.columns.len() > 1 && !running {
        answer = answer.on_remove(act(|app, id, at, window, cx| {
            app.run(window, cx, |engine| engine.remove_column(id, at));
        }));
    }
    answer
}

fn asked(
    app: &Models,
    shown: &Comparison,
    running: bool,
    hand: &Hand,
    zone: &Zone,
    window: &Window,
    cx: &Context<Models>,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let draft = Draft {
        prompt: shown.prompt.clone(),
        models: shown.columns.iter().map(|column| column.model.clone()).collect(),
        temperature: shown.temperature,
        max_tokens: shown.max_tokens,
    };
    let (id, count) = (shown.id.clone(), shown.columns.len());
    let turn = match running {
        true => small("stop", "Stop all")
            .icon(icons::SQUARE)
            .on_click(hand.press(move |app, window, cx| {
                app.run(window, cx, |engine| engine.stop_comparison(&id));
            })),
        false => small("again", "Run all again")
            .icon(icons::ROTATE_CCW)
            .on_click(hand.press(move |app, window, cx| {
                app.run(window, cx, |engine| {
                    for at in 0..count {
                        engine.rerun_column(&id, at);
                    }
                });
            })),
    };
    let question = Section::new("asked", "Asked")
        .description(format!(
            "{}, temperature {}, at most {} tokens",
            when(shown, zone),
            to_fixed(shown.temperature, 2),
            locale_number(shown.max_tokens)
        ))
        .action(
            small("edit", "Edit")
                .ghost()
                .icon(icons::PENCIL)
                .on_click(hand.press(move |app, window, cx| {
                    app.desk.compare = draft.clone();
                    let prompt = draft.prompt.clone();
                    app.compare
                        .update(cx, |composer, cx| composer.set_text(prompt, window, cx));
                })),
        )
        .action(turn.outline())
        .child(div().text_role(&t, TextRole::Sm).child(ShowMore::new(
            SharedString::from(format!("asked-{}", shown.id)),
            shown.prompt.clone(),
        )));
    let columns = shown.columns.iter().enumerate();
    let columns = columns.map(|(at, column)| {
        div()
            .min_h(px(320.0))
            .flex()
            .flex_col()
            .child(answer(app, shown, at, column, running, hand))
    });
    col()
        .id(SharedString::from(shown.id.clone()))
        .gap(px(16.0))
        .child(question)
        .child(
            Columns::fitting("answers", count.clamp(2, MOST) as u16, px(288.0))
                .gap(t.density("inspector-gap"))
                .children(columns),
        )
}

pub fn draw(
    app: &Models,
    id: Option<&str>,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Models>,
) -> Vec<AnyElement> {
    let (zone, comparisons) = (zone(cx), &app.engine.comparisons);
    let shown = match id {
        Some(id) => comparisons.get(id),
        None => comparisons.rows().iter().max_by_key(|one| one.time),
    };
    let running = shown.is_some_and(|one| app.engine.writing(&format!("cmp:{}:", one.id)));
    let below = match shown {
        Some(shown) => asked(app, shown, running, hand, &zone, window, cx).into_any_element(),
        None => Empty::new("nothing", "Nothing compared yet")
            .icon(icons::COLUMNS_3)
            .description("Choose the models, write a prompt, and press Enter: each answers in a column of its own.")
            .into_any_element(),
    };
    vec![
        header(app, shown, hand, &zone).into_any_element(),
        ask(app, shown, running, hand, window, cx).into_any_element(),
        below,
    ]
}
