//! Every pull: those under way with their progress, speed and time left, then those that ended.

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Cell, Chip, Column, Columns, ControlSize, DownloadButton, DownloadProgress, DownloadState as Kept, PageHeader,
    ProgressBar, RowAction, StackPlace, Stat, Table, TableGroup, Tooltip, icons, row, tokens,
};

use super::{code, small};
use crate::app::{Hand, Models};
use crate::data::catalog::model_id;
use crate::data::format::{bytes, counted, remaining, speed};
use crate::data::model::{Download, DownloadState};

fn chip(pull: &Download, cx: &App) -> Chip {
    let (key, said) = match pull.state {
        DownloadState::Running => ("running", "pulling"),
        DownloadState::Queued => ("queued", "queued"),
        DownloadState::Paused => ("paused", "paused"),
        DownloadState::Done => ("succeeded", "in library"),
        DownloadState::Failed => ("failed", "failed"),
        DownloadState::Cancelled => ("cancelled", "cancelled"),
    };
    Chip::status("state", key, cx).label(said)
}

/// The library's page of what a pull brought.
fn page(pull: &Download) -> String {
    format!("library/{}", model_id(&pull.name, &pull.quant))
}

/// Does something to a pull, by its id.
fn act(
    hand: &Hand,
    pull: &Download,
    act: fn(&mut crate::engine::Engine, &str),
) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
    let id = pull.id.clone();
    hand.act(move |app, window, cx| app.run(window, cx, |engine| act(engine, &id)))
}

/// A pull's button while it is under way: its share with pause and cancel, or resume.
pub fn going_button(id: &'static str, pull: &Download, hand: &Hand) -> DownloadButton {
    let share = DownloadProgress::Share((pull.done / pull.size) as f32);
    let state = match pull.state {
        DownloadState::Paused => Kept::Paused(share),
        _ => Kept::Running(share),
    };
    let button = DownloadButton::new(id, state).size(ControlSize::Sm);
    let button = match pull.state {
        DownloadState::Queued => button.share_words("Queued"),
        _ => button,
    };
    let (pause, resume, cancel) = (
        act(hand, pull, |engine, id| engine.pause_pull(id)),
        act(hand, pull, |engine, id| engine.resume_pull(id)),
        act(hand, pull, |engine, id| engine.cancel_pull(id)),
    );
    button
        .on_pause(move |_, window, cx| pause(window, cx))
        .on_resume(move |_, window, cx| resume(window, cx))
        .on_cancel(move |_, window, cx| cancel(window, cx))
}

fn control(pull: &Download, hand: &Hand) -> DownloadButton {
    if pull.state.going() {
        return going_button("control", pull, hand);
    }
    if pull.state == DownloadState::Done {
        let open = hand.go(page(pull));
        return DownloadButton::new("control", Kept::Kept)
            .size(ControlSize::Sm)
            .words("", "Open")
            .on_open(move |_, window, cx| open(window, cx));
    }
    let again = act(hand, pull, |engine, id| engine.retry_pull(id));
    DownloadButton::new("control", Kept::Idle)
        .size(ControlSize::Sm)
        .words("Pull again", "")
        .error(pull.error.clone().map(Into::into))
        .on_download(move |_, window, cx| again(window, cx))
}

fn progress(pull: &Download, window: &mut Window, cx: &mut App) -> AnyElement {
    if pull.state == DownloadState::Failed {
        let ink = tokens(window, cx).color("critical-ink");
        let problem = SharedString::from(pull.error.clone().unwrap_or_default());
        let line = div().min_w_0().truncate().text_color(ink).child(problem.clone());
        return Tooltip::new(problem)
            .on("problem", false, line, window, cx)
            .into_any_element();
    }
    ProgressBar::new("progress", pull.done / pull.size)
        .label(format!("{} of {}", bytes(pull.done), bytes(pull.size)))
        .quiet()
        .sm()
        .into_any_element()
}

/// Seconds a pull still takes; none while it stands still.
fn left(pull: &Download) -> Option<f64> {
    (pull.speed > 0.0).then_some((pull.size - pull.done) / pull.speed)
}

fn columns(hand: &Hand) -> [Column<Download>; 7] {
    let hand = hand.clone();
    [
        Column::drawn("name", "Model", |pull: &Download, window, cx| {
            let muted = tokens(window, cx).color("muted-foreground");
            Cell::element(
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(code(pull.name.clone(), window, cx))
                    .child(code(pull.quant.clone(), window, cx).flex_none().text_color(muted)),
            )
        })
        .share(px(192.0), 1.6)
        .sort(|pull| pull.name.clone()),
        Column::new("source", "From", |pull: &Download| pull.source.label())
            .width(px(128.0))
            .sort(|pull| pull.source.key()),
        Column::drawn("state", "State", |pull: &Download, _, cx| Cell::element(chip(pull, cx)))
            .width(px(112.0))
            .sort(|pull| pull.state.key()),
        Column::drawn("progress", "Progress", |pull: &Download, window, cx| {
            Cell::element(progress(pull, window, cx))
        })
        .share(px(176.0), 1.4)
        .sort(|pull| pull.done / pull.size)
        .stack(StackPlace::Primary),
        Column::new("speed", "Speed", |pull: &Download| match pull.state {
            DownloadState::Running => speed(pull.speed),
            _ => "-".to_owned(),
        })
        .width(px(112.0))
        .end()
        .sort(|pull| pull.speed)
        .stack(StackPlace::Secondary),
        Column::new("left", "Time left", |pull: &Download| {
            let running = pull.state == DownloadState::Running;
            let left = left(pull).filter(|_| running);
            Cell::text(left.map_or_else(|| "-".to_owned(), remaining)).muted()
        })
        .width(px(120.0))
        .end()
        .sort(|pull| left(pull).unwrap_or(f64::INFINITY))
        .stack(StackPlace::Secondary),
        Column::new("control", "", move |pull: &Download| {
            Cell::element(control(pull, &hand))
        })
        .width(px(192.0))
        .fixed(),
    ]
}

fn actions(pull: &Download, hand: &Hand) -> Vec<RowAction> {
    let act = |label: &'static str, icon, does| RowAction::new(label, act(hand, pull, does)).icon(icon);
    let mut offered = Vec::new();
    match pull.state {
        DownloadState::Running | DownloadState::Queued => {
            offered.push(act("Pause", icons::PAUSE, |engine, id| engine.pause_pull(id)));
        }
        DownloadState::Paused => offered.push(act("Resume", icons::PLAY, |engine, id| engine.resume_pull(id))),
        DownloadState::Failed | DownloadState::Cancelled => {
            offered.push(act("Pull again", icons::ROTATE_CCW, |engine, id| engine.retry_pull(id)));
        }
        DownloadState::Done => {
            offered.push(RowAction::new("Open in the library", hand.go(page(pull))).icon(icons::EXTERNAL_LINK));
        }
    }
    offered.push(match pull.state.going() {
        true => act("Cancel", icons::X, |engine, id| engine.cancel_pull(id)).destructive(),
        false => act("Remove from the list", icons::TRASH_2, |engine, id| {
            engine.downloads.remove(id).ok();
        }),
    });
    offered
}

pub fn draw(app: &Models, hand: &Hand, window: &Window, cx: &Context<Models>) -> Vec<AnyElement> {
    let gap = tokens(window, cx).density("inspector-gap");
    let (pulls, prefs) = (app.engine.downloads.rows(), &app.engine.prefs);
    let going: Vec<&Download> = pulls.iter().filter(|pull| pull.state.going()).collect();
    let running = pulls.iter().filter(|pull| pull.state == DownloadState::Running);
    let (count, rate) = running.fold((0, 0.0), |(count, rate), pull| (count + 1, rate + pull.speed));
    let owed: f64 = going.iter().map(|pull| pull.size - pull.done).sum();
    let limit = match prefs.bandwidth {
        0.0 => "with no bandwidth limit".to_owned(),
        limit => format!("at most {limit} MB/s together"),
    };
    let discover = hand.go("discover");
    let header = PageHeader::new("header", "Downloads")
        .count(format!("{} under way", counted(going.len() as f64, "pull")))
        .description(format!("{} at a time, {limit}. Change it in Settings.", prefs.parallel))
        .action(
            small("clear", "Clear ended")
                .outline()
                .icon(icons::TRASH_2)
                .disabled(going.len() == pulls.len())
                .on_click(hand.press(|app, window, cx| app.run(window, cx, |engine| engine.clear_ended()))),
        )
        .action(
            small("discover", "Discover")
                .icon(icons::SEARCH)
                .on_click(move |_, window, cx| discover(window, cx)),
        );
    let pace = if count == 0 { "-".to_owned() } else { speed(rate) };
    let time = if rate > 0.0 {
        remaining(owed / rate)
    } else {
        "-".to_owned()
    };
    let tiles = Columns::fitting("tiles", 3, px(160.0)).gap(gap).children([
        Stat::new("speed", "Speed", pace)
            .note(format!("{} pulling", counted(f64::from(count), "pull")))
            .tile(),
        Stat::new("owed", "Left to pull", bytes(owed))
            .note(counted(going.len() as f64, "model"))
            .tile(),
        Stat::new("time", "Time left", time).note("at the speed now").tile(),
    ]);

    let mut rows = pulls.to_vec();
    rows.sort_by_key(|pull| std::cmp::Reverse(pull.started));
    let (menus, opens) = (hand.clone(), hand.clone());
    let table = Table::new(
        "pulls",
        "Downloads",
        rows,
        |pull: &Download| pull.id.clone().into(),
        columns(hand),
    )
    .named(|pull| format!("{} {}", pull.name, pull.quant))
    .fill()
    .auto_rows()
    .min_width(px(960.0))
    .group_by(|pull| if pull.state.going() { "going" } else { "ended" })
    .groups([TableGroup::new("going", "Under way"), TableGroup::new("ended", "Ended")])
    .row_words(|rows| counted(rows as f64, "pull"))
    .empty("Nothing has been pulled yet. Find a model in Discover.")
    .actions(move |pull| actions(pull, &menus))
    .on_open(move |pull, window, cx| {
        if pull.state == DownloadState::Done {
            opens.go(page(pull))(window, cx);
        }
    });
    vec![
        header.into_any_element(),
        tiles.into_any_element(),
        table.into_any_element(),
    ]
}
