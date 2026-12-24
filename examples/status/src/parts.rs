//! What several pages draw: incidents as a table, services as tiles and over their last days, a
//! person and a state in a row, and where a press goes.

use gpui::{App, ClickEvent, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    AvatarSize, Cell, Chip, Column, Columns, Empty, MetaLine, PersonAvatar, RelativeTime, RowAction, SelectOption,
    Sort, StackPlace, Stat, Table, TagChips, TextExt, Toast, ToastKind, UptimeBar, UptimeDay, Weight, col,
    format_uptime, icons, overall_uptime, row, tokens,
};
use sokkel_gpui_charts::{ChartExport, Sparkline};
use tidevann_shared::Demo as _;

use crate::board::{Board, Hand};
use crate::data::{Incident, Service, service_at};
use crate::live::Health;
use crate::words::{lasted, ms};

/// A press that goes to an address of the board.
pub fn to(hand: &Hand, path: impl Into<String>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let path = path.into();
    hand.press(move |board, _, _| board.go(&path))
}

/// A state's chip in the row of `id`.
pub fn state(id: &str, word: &str, cx: &App) -> Chip {
    Chip::status(SharedString::from(format!("{word}-{id}")), word, cx)
}

pub fn person(name: &str) -> impl IntoElement + use<> {
    row()
        .gap(px(4.0))
        .min_w_0()
        .child(PersonAvatar::new(name.to_owned()).size(AvatarSize::Xxs))
        .child(div().truncate().child(name.to_owned()))
}

/// The people a choice is made among, each with their avatar.
pub fn people(names: impl IntoIterator<Item = &'static str>) -> Vec<SelectOption> {
    let names = names.into_iter();
    names
        .map(|name| SelectOption::new(name, name).row(move || person(name)))
        .collect()
}

pub fn when(id: &str, at: i64) -> RelativeTime {
    RelativeTime::new(SharedString::from(format!("when-{id}")), at)
}

/// A row's menu: resolve or reopen the incident, or give it to the person on call.
pub fn incident_actions(incident: &Incident, on_call: &str, hand: &Hand) -> Vec<RowAction> {
    let (id, given, person) = (incident.id.clone(), incident.id.clone(), on_call.to_owned());
    let (words, icon) = match incident.open() {
        true => ("Resolve", icons::CHECK),
        false => ("Reopen", icons::ROTATE_CCW),
    };
    let turn = hand.act(move |board, window, cx| board.turn(&id, window, cx));
    let give = hand.act(move |board, window, cx| {
        board.update_incident(&given, |row| row.assignee.clone_from(&person), window, cx);
    });
    let theirs = incident.assignee == on_call;
    vec![
        RowAction::new(words, turn).icon(icon),
        RowAction::new(format!("Assign to {on_call}"), give)
            .icon(icons::PHONE_CALL)
            .reason(theirs.then(|| format!("It is {on_call}\u{2019}s already.").into())),
    ]
}

/// Incidents as a table, or with fewer columns as a short list where they share a page; a row
/// opens its incident.
pub fn incident_table(rows: Vec<Incident>, short: bool, now: i64, empty: Empty, hand: &Hand) -> Table<Incident> {
    let took = move |row: &Incident| row.resolved.unwrap_or(now) - row.opened;
    let mut columns = vec![
        Column::new("title", "Incident", |row: &Incident| row.title.clone())
            .share(px(224.0), 1.0)
            .sort(|row| row.title.clone()),
        Column::new("code", "Code", |row: &Incident| Cell::code(row.code.clone()))
            .width(px(88.0))
            .sort(|row| row.code[4..].parse().unwrap_or(0.0))
            .stack(StackPlace::Secondary),
        Column::drawn("state", "State", |row: &Incident, _, cx| {
            Cell::element(state(&row.id, row.state.word(), cx))
        })
        .width(px(136.0))
        .sort(|row| row.state.word())
        .stack(StackPlace::Secondary),
        Column::drawn("severity", "Severity", |row: &Incident, _, cx| {
            Cell::element(state(&row.id, row.severity.word(), cx))
        })
        .width(px(104.0))
        .sort(|row| -(row.severity as i32))
        .stack(StackPlace::Secondary),
    ];
    if !short {
        columns.extend([
            Column::new("touches", "Touches", |row: &Incident| {
                Cell::element(TagChips::new("touches", row.touches()))
            })
            .share(px(144.0), 0.6),
            Column::new("assignee", "Assignee", |row: &Incident| {
                Cell::element(person(&row.assignee))
            })
            .width(px(136.0))
            .sort(|row| row.assignee.clone()),
        ]);
    }
    columns.push(
        Column::new("opened", "Opened", |row: &Incident| {
            Cell::element(when(&row.id, row.opened))
        })
        .width(px(128.0))
        .sort(|row| row.opened)
        .stack(StackPlace::Secondary),
    );
    if !short {
        columns.push(
            Column::new("lasted", "Lasted", move |row: &Incident| lasted(took(row)))
                .width(px(104.0))
                .end()
                .sort(took),
        );
    }
    let opens = hand.clone();
    let id = if short { "open-incidents" } else { "incidents" };
    let table = Table::new(id, "Incidents", rows, |row| row.id.clone().into(), columns)
        .named(|row| row.title.clone())
        .min_width(None)
        .default_sort(Sort::down("opened"))
        .on_open(move |row, window, cx| opens.go(format!("incidents/{}", row.id))(window, cx))
        .empty_element(empty);
    if short { table.list().unframed() } else { table }
}

fn overall(board: &Board, at: usize) -> Option<String> {
    overall_uptime(&board.uptime[at]).map(format_uptime)
}

/// A service's uptime over its ninety days, or a dash.
pub fn uptime(board: &Board, at: usize) -> String {
    overall(board, at).unwrap_or_else(|| "-".into())
}

/// Each service as a tile, in the person's order: its state, its latency now with its last minutes
/// as a line, and its uptime.
pub fn service_tiles(board: &Board, hand: &Hand, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let tiles = board.services().into_iter().filter_map(|service| {
        let at = service_at(service.id)?;
        let (health, readings) = (board.live.health[at], &board.live.readings[at]);
        let last = readings.last()?;
        let ink = match health {
            Health::Maintenance => "muted-foreground",
            health => health.color(),
        };
        let line = Sparkline::new(readings.iter().map(|reading| reading.p95))
            .ink(t.color(ink))
            .label(format!("{} latency, the last {} readings", service.id, readings.len()));
        let over = overall(board, at).unwrap_or_else(|| "no data".into());
        let tile = Stat::new(service.id, service.id, format!("{}", last.p95.round()))
            .tile()
            .unit("ms p95")
            .dot(t.color(health.color()))
            .note(format!("{} \u{b7} {over} over 90 days", health.words()))
            .trend(line)
            .on_select(to(hand, format!("services/{}", service.id)));
        Some(if health == Health::Operational {
            tile
        } else {
            tile.emphasis()
        })
    });
    let tiles: Vec<Stat> = tiles.collect();
    Columns::fitting("tiles", 4, px(160.0)).gap(px(12.0)).children(tiles)
}

/// Each service over its last ninety days: its name and what it is, its state now, and a bar a day
/// under them. A day pressed is told to `on_day`.
pub fn uptime_list(
    board: &Board,
    services: &[&'static Service],
    on_day: Option<&Hand>,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let rows = services.iter().copied().filter_map(|service| {
        let at = service_at(service.id)?;
        let mut bar = UptimeBar::new(
            service.id,
            format!("{}, the last 90 days", service.id),
            board.uptime[at].clone(),
        );
        if let Some(hand) = on_day {
            bar = bar.on_select(hand.hear(|board, day: &UptimeDay, _, _| {
                board.go(&format!("services/{}/{}", service.id, day.day));
            }));
        }
        let head = row()
            .justify_between()
            .gap(px(12.0))
            .child(
                row()
                    .gap(px(8.0))
                    .min_w_0()
                    .flex_1()
                    .child(div().flex_none().weight(&t, Weight::Medium).child(service.id))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(MetaLine::new().item(div().truncate().child(service.description))),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .child(state(service.id, board.live.health[at].word(), cx)),
            );
        Some(col().gap(px(6.0)).child(head).child(bar))
    });
    col().w_full().gap(px(24.0)).children(rows.collect::<Vec<_>>())
}

/// A round trip or a latency over the last minutes, as a table's cell draws it.
pub fn trend(values: Vec<f64>, size: (f32, f32), health: Health, label: String, window: &Window, cx: &App) -> Cell {
    let ink = if health == Health::Operational {
        "primary"
    } else {
        "critical"
    };
    Cell::element(
        Sparkline::new(values)
            .size(px(size.0), px(size.1))
            .ink(tokens(window, cx).color(ink))
            .label(label),
    )
}

/// Keeps a chart as a picture, and says where it could not.
pub fn export(name: &'static str) -> impl Fn(&ChartExport, &mut Window, &mut App) + 'static {
    move |export, window, cx| {
        let saved = export.save(name, cx);
        window
            .spawn(cx, async move |cx| {
                let Err(error) = saved.await else { return };
                let failed = Toast::new(format!("The chart was not saved: {error}")).kind(ToastKind::Error);
                cx.update(|window, cx| failed.show(window, cx)).ok();
            })
            .detach();
    }
}

/// A service's host, copied.
pub fn copy_host(host: &'static str) -> impl Fn(&mut Window, &mut App) + 'static {
    move |_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(host.to_owned()))
}

/// A usual figure beside the one now.
pub fn usually(figure: f64) -> String {
    format!("usually {}", ms(figure))
}

/// A page's app and its handle, for what draws with both.
pub type Cx<'a> = Context<'a, Board>;
