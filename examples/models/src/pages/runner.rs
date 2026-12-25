//! The local runner: whether it runs, the models it holds in memory and what they take, its health
//! and its log.

use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Cell, CheckItem, CheckList, CheckVerdict, Chip, Column, Columns, LogLevel, LogLine, LogView, PageHeader,
    ProgressBar, RelativeTime, RowAction, Section, Segment, Segmented, StackPlace, Stat, Table, Zone, icons, now, row,
    tokens, zone,
};

use super::{model_select, small, state_chip};
use crate::app::{Hand, Models};
use crate::data::disk::{usage_of, valid_root};
use crate::data::format::{GB, bytes, clock_seconds, counted, uptime};
use crate::data::model::{Level, LoadState, Loaded, LogSource, RunnerStatus};
use crate::engine::{Engine, MACHINE_MEMORY};

/// Lines of the log shown at most.
const LINES: usize = 400;

/// The log's sources offered, each by what it says.
const SOURCES: [(LogSource, &str); 4] = [
    (LogSource::Runner, "Runner"),
    (LogSource::Loader, "Loads"),
    (LogSource::Chat, "Answers"),
    (LogSource::Pull, "Pulls"),
];

fn columns(keep_alive: f64, now: i64) -> [Column<Loaded>; 7] {
    [
        Column::new("model", "Model", |one: &Loaded| Cell::code(one.model.clone()))
            .share(px(176.0), 1.4)
            .sort(|one| one.model.clone()),
        Column::drawn("state", "State", |one: &Loaded, _, cx| {
            Cell::element(state_chip(one, "ready", cx))
        })
        .width(px(136.0))
        .sort(|one| i32::from(one.state == LoadState::Ready)),
        Column::new("memory", "Memory", |one: &Loaded| bytes(one.memory))
            .width(px(104.0))
            .end()
            .sort(|one| one.memory),
        Column::new("context", "Context", |one: &Loaded| locale_number(one.context))
            .width(px(96.0))
            .end()
            .sort(|one| one.context),
        Column::new("answers", "Answers", |one: &Loaded| one.answers.to_string())
            .width(px(88.0))
            .end()
            .sort(|one| one.answers as f64)
            .stack(StackPlace::Secondary),
        Column::drawn("used", "Last used", move |one: &Loaded, window, cx| {
            let muted = tokens(window, cx).color("muted-foreground");
            let used = RelativeTime::new("used", one.used_at).now(now);
            Cell::element(div().text_color(muted).child(used))
        })
        .width(px(120.0))
        .sort(|one| one.used_at as f64),
        Column::new("unloads", "Unloads in", move |one: &Loaded| {
            if keep_alive == 0.0 || one.state != LoadState::Ready {
                return Cell::text("-").muted();
            }
            let left = one.used_at as f64 + keep_alive * 60_000.0 - now as f64;
            Cell::text(uptime(left.max(0.0) + 60_000.0)).muted()
        })
        .width(px(112.0))
        .stack(StackPlace::Secondary),
    ]
}

fn checks(engine: &Engine, used: f64, now: i64) -> Vec<CheckItem> {
    let (runner, prefs) = (&engine.runner, &engine.prefs);
    let limit = prefs.memory * GB;
    let disk = usage_of(&prefs.root, engine.models.rows(), engine.downloads.rows());
    let check = |name: &'static str, verdict, detail: String, hint: Option<&'static str>| {
        let check = CheckItem::new(name, verdict).detail(detail);
        match hint {
            Some(hint) => check.hint(hint),
            None => check,
        }
    };
    let warned = |warned: bool, hint: &'static str| match warned {
        true => (CheckVerdict::Warn, Some(hint)),
        false => (CheckVerdict::Ok, None),
    };
    let (up, up_hint) = match runner.status {
        RunnerStatus::Up => (CheckVerdict::Ok, None),
        RunnerStatus::Down => (CheckVerdict::Fail, Some("Start it with the button above.")),
        _ => (CheckVerdict::Warn, None),
    };
    let answers = match runner.status {
        RunnerStatus::Up => format!(
            "Answering on runner.example.org:8400 for {}",
            uptime((now - runner.since) as f64)
        ),
        status => format!("The runner is {}", status.key()),
    };
    let (memory, memory_hint) = warned(used > limit * 0.9, "Unload a model, or raise the limit in Settings.");
    let (root, root_hint) = match valid_root(&prefs.root) {
        true => (CheckVerdict::Ok, None),
        false => (CheckVerdict::Fail, Some("Set a folder path in Settings.")),
    };
    let (room, room_hint) = warned(
        disk.free < 50.0 * GB,
        "Delete models kept twice on the Disk usage page.",
    );
    let keeps = match prefs.keep_alive {
        0.0 => "Models stay loaded until unloaded".to_owned(),
        minutes => format!("Idle models unload after {minutes} min"),
    };
    let held = format!(
        "{} of the {} the runner may use ({} in this machine)",
        bytes(used),
        bytes(limit),
        bytes(MACHINE_MEMORY)
    );
    vec![
        check("Runner", up, answers, up_hint),
        check("Memory", memory, held, memory_hint),
        check(
            "Library root",
            root,
            format!("{} on {}", prefs.root, disk.disk.name),
            root_hint,
        ),
        check("Disk room", room, format!("{} free", bytes(disk.free)), room_hint),
        check("Keep-alive", CheckVerdict::Ok, keeps, None),
    ]
}

/// The log's last lines from a source, the oldest first.
fn lines(engine: &Engine, source: Option<LogSource>, zone: &Zone) -> Vec<LogLine> {
    let mut events: Vec<_> = engine
        .events
        .rows()
        .iter()
        .filter(|event| source.is_none_or(|source| event.source == source))
        .take(LINES)
        .collect();
    events.reverse();
    events.sort_by_key(|event| event.time);
    let line = |event: &crate::data::model::LogEvent| {
        let level = match event.level {
            Level::Info => LogLevel::Info,
            Level::Warn => LogLevel::Warning,
            Level::Error => LogLevel::Error,
        };
        LogLine::new(event.text.clone())
            .at(clock_seconds(event.time, zone))
            .level(level)
            .source(event.source.key())
    };
    events.into_iter().map(line).collect()
}

pub fn draw(app: &Models, hand: &Hand, window: &Window, cx: &Context<Models>) -> Vec<AnyElement> {
    let gap = tokens(window, cx).density("inspector-gap");
    let (engine, now) = (&app.engine, now(cx));
    let (runner, prefs, loaded) = (&engine.runner, &engine.prefs, engine.loaded.rows());
    let status = runner.status;
    let used: f64 = loaded.iter().map(|one| one.memory).sum();
    let limit = prefs.memory * GB;
    let since = uptime((now - runner.since) as f64);

    let turn = match status {
        RunnerStatus::Up => small("stop", "Stop")
            .outline()
            .icon(icons::POWER_OFF)
            .on_click(hand.press(|app, window, cx| app.run(window, cx, Engine::stop_runner))),
        status => small(
            "start",
            match status {
                RunnerStatus::Starting => "Starting",
                RunnerStatus::Stopping => "Stopping",
                _ => "Start",
            },
        )
        .icon(icons::POWER)
        .disabled(status != RunnerStatus::Down)
        .on_click(hand.press(|app, window, cx| app.run(window, cx, Engine::start_runner))),
    };
    let header = PageHeader::new("header", "Runner")
        .code(format!("runner.example.org:8400 \u{b7} {}", runner.version))
        .description("Loads models into memory and answers with them. Chats and comparisons load what they need.")
        .action(turn);

    let state = Stat::new("state", "State", status.key())
        .value_element(Chip::status("status", status.key(), cx))
        .tile();
    let state = match status {
        RunnerStatus::Up | RunnerStatus::Down => state.note(format!("for {since}")),
        _ => state,
    };
    let ready = loaded.iter().filter(|one| one.state == LoadState::Ready).count();
    let keeps = match prefs.keep_alive {
        0.0 => "off".to_owned(),
        minutes => format!("{minutes} min"),
    };
    let on_disk = counted(engine.models.rows().len() as f64, "model");
    let tiles = Columns::fitting("tiles", 4, px(160.0)).gap(gap).children([
        state,
        Stat::new("loaded", "Loaded", ready.to_string())
            .note(format!("{on_disk} on disk"))
            .tile(),
        Stat::new("memory", "Memory", bytes(used))
            .note(format!("of {}", bytes(limit)))
            .good(used <= limit * 0.9)
            .tile(),
        Stat::new("keep-alive", "Keep-alive", keeps)
            .note("idle models unload after it")
            .tile(),
    ]);

    let takes: Vec<String> = loaded
        .iter()
        .map(|one| format!("{} {}", one.model, bytes(one.memory)))
        .collect();
    let takes = match takes.is_empty() {
        true => "Nothing loaded".to_owned(),
        false => takes.join(", "),
    };
    let memory = Section::new("memory-section", "Memory")
        .meta(format!("{} of {}", bytes(used), bytes(limit)))
        .child(ProgressBar::new("taken", used / limit).label(takes).quiet());

    let pick = &app.runner.pick;
    let may = status == RunnerStatus::Up && engine.model(pick).is_some() && app.held(pick).is_none();
    let choose = row()
        .gap(px(4.0))
        .child(model_select(
            "pick",
            "Model to load",
            pick,
            engine.models.rows(),
            hand.hear(|app, model: &SharedString, _, _| app.runner.pick = model.to_string()),
        ))
        .child(
            small("load", "Load")
                .outline()
                .icon(icons::CPU)
                .disabled(!may)
                .on_click(hand.press(|app, window, cx| {
                    let pick = app.runner.pick.clone();
                    app.load(&pick, window, cx);
                })),
        );
    let menus = hand.clone();
    let table = Table::new(
        "loaded",
        "Loaded models",
        loaded.to_vec(),
        |one: &Loaded| one.id.clone().into(),
        columns(prefs.keep_alive, now),
    )
    .named(|one| one.model.clone())
    .list()
    .unframed()
    .fixed_columns()
    .min_width(px(736.0))
    .empty(match status {
        RunnerStatus::Up => "Nothing is loaded. A chat loads its model, or load one here.",
        _ => "The runner is stopped.",
    })
    .actions(move |one| {
        let (chat, unload) = (one.id.clone(), one.id.clone());
        vec![
            RowAction::new(
                "Chat with it",
                menus.act(move |app, window, cx| app.chat_with(&chat, window, cx)),
            )
            .icon(icons::MESSAGE_SQUARE_PLUS),
            RowAction::new(
                "Unload",
                menus.act(move |app, window, cx| app.unload(&unload, window, cx)),
            )
            .icon(icons::POWER_OFF)
            .inline(),
        ]
    });
    let holds = Section::new("loaded-section", "Loaded models")
        .meta(loaded.len().to_string())
        .flush()
        .action(choose)
        .child(table);
    let health = Section::new("health", "Health").child(CheckList::new("checks", checks(engine, used, now)));

    let lines = lines(engine, app.runner.source, &zone(cx));
    let sources = SOURCES.map(|(source, label)| Segment::new(source.key(), label));
    let chosen = SharedString::from(app.runner.source.map_or("all", LogSource::key));
    let log = Section::new("log", "Log")
        .meta(lines.len().to_string())
        .action(
            Segmented::new(
                "source",
                "Source",
                std::iter::once(Segment::new("all", "All")).chain(sources),
            )
            .value(Some(chosen))
            .on_change(hand.hear(|app, key: &SharedString, _, _| {
                let known = SOURCES.iter().find(|(source, _)| source.key() == key.as_ref());
                app.runner.source = known.map(|(source, _)| *source);
            })),
        )
        .child(
            div().h(px(320.0)).child(
                LogView::new("lines", Rc::new(lines))
                    .follow(true)
                    .filter()
                    .search(&app.runner.search),
            ),
        );
    vec![
        header.into_any_element(),
        tiles.into_any_element(),
        memory.into_any_element(),
        holds.into_any_element(),
        health.into_any_element(),
        log.into_any_element(),
    ]
}
