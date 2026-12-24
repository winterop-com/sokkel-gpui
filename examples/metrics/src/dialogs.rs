//! What stands over a page: the link to a view, a dashboard's title and description, a panel's data
//! as a table, a rule's form, and the questions before something goes.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::dates::write_instant;
use sokkel_gpui::files::save_file;
use sokkel_gpui::{
    Cell, Column, ControlField, CopyButton, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded, InputEvent,
    InputState, SelectField, SelectOption, SettingRow, Switch, Table, TextField, TextareaState, Toast, ToastKind, Zone,
    col, icons, row,
};
use sokkel_gpui_charts::data::format_value;
use tidevann_shared::Frame;

use crate::app::{Hand, Metrics};
use crate::choice::Choice;
use crate::model::{Dashboard, Panel, PanelKind};
use crate::panel_data::{log_filter, query_of};
use crate::place::link;
use crate::query::{Range, bounds, clock_of, coarse, read_series, span_of, time_label};
use crate::rule_form::{self, RuleForm};
use crate::source::{LogEntry, Variables, logs_until, metric_of};
use crate::{alerts, board};

/// The one thing that stands over the page.
pub enum Over {
    Share(Share),
    Details(Details),
    Inspect(Inspecting),
    DeletePanel(String),
    DeleteBoard(String),
    Rule(RuleForm),
    DeleteRule(String),
    ClearResolved,
}

const EMPTY: &str = "empty";

pub struct Share {
    link: Entity<InputState>,
    /// The link keeps the times the range covers now.
    locked: bool,
}

/// A new dashboard, or one's title and description.
pub struct Details {
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    /// The dashboard a new one is a copy of.
    from: SharedString,
    editing: Option<String>,
}

impl Details {
    fn title(&self, cx: &App) -> String {
        self.title.read(cx).value().trim().to_owned()
    }
}

/// A panel whose data is shown as a table, and that as it was last read.
pub struct Inspecting {
    panel: Panel,
    read: RefCell<Option<(f64, Rc<Data>)>>,
}

impl Inspecting {
    pub fn new(panel: Panel) -> Self {
        Self {
            panel,
            read: RefCell::default(),
        }
    }
}

/// A row of a panel's data: the time and each series' value then.
#[derive(Clone, Debug, PartialEq)]
struct Step {
    second: f64,
    time: String,
    values: Vec<f64>,
}

/// A panel's data, the newest first.
#[derive(Debug, PartialEq)]
enum Data {
    Series {
        names: Vec<String>,
        steps: Rc<Vec<Step>>,
        unit: String,
        decimals: usize,
    },
    Lines(Rc<Vec<(String, LogEntry)>>),
}

fn data(panel: &Panel, vars: &Variables, range: &Range, at: f64, zone: &Zone) -> Data {
    if panel.kind == PanelKind::Logs {
        let (start, end) = bounds(range, at);
        let lines = log_filter(panel, vars).map(|filter| logs_until(end, start, &filter, 200));
        let lines = lines.unwrap_or_default().into_iter().rev();
        return Data::Lines(Rc::new(lines.map(|line| (clock_of(line.second, zone), line)).collect()));
    }
    let span = span_of(range, at, 150.0);
    let span = match panel.kind {
        PanelKind::Bar => coarse(&span, 20.0),
        PanelKind::Heatmap => coarse(&span, 30.0),
        _ => span,
    };
    let series = read_series(&query_of(panel, vars), &span);
    let steps = span.times.iter().enumerate().rev().map(|(at, second)| Step {
        second: *second,
        time: time_label(*second, &span, zone),
        values: series.iter().map(|one| one.values[at]).collect(),
    });
    let metric = metric_of(panel.metric);
    let unit = panel.unit.as_deref().unwrap_or(metric.unit);
    Data::Series {
        steps: Rc::new(steps.collect()),
        names: series.iter().map(|one| one.name.clone()).collect(),
        unit: unit.trim().to_owned(),
        decimals: panel.decimals.unwrap_or(metric.decimals),
    }
}

impl Data {
    fn csv(&self) -> String {
        match self {
            Self::Series {
                names, steps, decimals, ..
            } => {
                let head = std::iter::once("time".to_owned()).chain(names.iter().cloned());
                let rows = steps.iter().map(|step| {
                    let time = write_instant((step.second * 1000.0) as i64);
                    let values = step.values.iter().map(|value| format!("{value:.decimals$}"));
                    std::iter::once(time).chain(values).collect::<Vec<_>>().join(",")
                });
                let head = head.collect::<Vec<_>>().join(",");
                std::iter::once(head).chain(rows).collect::<Vec<_>>().join("\n")
            }
            Self::Lines(lines) => {
                let rows = lines.iter().map(|(time, line)| {
                    let text = line.text.replace('"', "\"\"");
                    format!("{time},{},{},\"{text}\"", line.level.key(), line.host)
                });
                let head = "time,level,host,line".to_owned();
                std::iter::once(head).chain(rows).collect::<Vec<_>>().join("\n")
            }
        }
    }

    fn table(&self) -> AnyElement {
        match self {
            Self::Series {
                names,
                steps,
                unit,
                decimals,
            } => {
                let time = Column::new("time", "Time", |step: &Step| Cell::code(step.time.clone()))
                    .width(px(128.0))
                    .sort(|step| step.second);
                let decimals = *decimals;
                let values = names.iter().enumerate().map(|(at, name)| {
                    let head = if unit.is_empty() {
                        name.clone()
                    } else {
                        format!("{name} ({unit})")
                    };
                    Column::new(name.clone(), head, move |step: &Step| {
                        Cell::text(format_value(step.values[at], Some(decimals)))
                    })
                    .share(px(112.0), 1.0)
                    .end()
                    .sort(move |step| step.values[at])
                });
                let columns: Vec<_> = std::iter::once(time).chain(values).collect();
                Table::new(
                    "data",
                    "Data",
                    steps.clone(),
                    |step: &Step| step.second.to_string().into(),
                    columns,
                )
                .fill()
                .into_any_element()
            }
            Self::Lines(lines) => {
                type Line = (usize, String, LogEntry);
                let text = |id: &'static str, head: &'static str, read: fn(&Line) -> String| {
                    Column::new(id, head, move |line: &Line| Cell::code(read(line))).sort(read)
                };
                let columns = [
                    text("time", "Time", |(_, time, _)| time.clone()).width(px(96.0)),
                    text("level", "Level", |(_, _, line)| line.level.key().to_owned()).width(px(96.0)),
                    text("host", "Host", |(_, _, line)| line.host.to_owned()).width(px(128.0)),
                    Column::new("text", "Line", |(_, _, line): &Line| Cell::text(line.text.clone()))
                        .share(px(256.0), 1.0)
                        .sort(|(_, _, line)| line.text.clone()),
                ];
                let rows: Vec<Line> = lines
                    .iter()
                    .enumerate()
                    .map(|(at, (time, line))| (at, time.clone(), line.clone()))
                    .collect();
                Table::new("data", "Data", rows, |(at, ..): &Line| at.to_string().into(), columns)
                    .fill()
                    .into_any_element()
            }
        }
    }
}

/// A file's name of a title: its letters and digits in lowercase, the rest one dash.
fn file_name(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() {
        "panel.csv".into()
    } else {
        format!("{}.csv", words.join("-"))
    }
}

/// Hands the person a table to keep, where they say.
fn download(name: String, csv: String, window: &mut Window, cx: &mut App) {
    let saved = save_file(&name, csv.into_bytes(), cx);
    window
        .spawn(cx, async move |cx| {
            let Err(error) = saved.await else { return };
            let failed = Toast::new(format!("{name} was not saved: {error}")).kind(ToastKind::Error);
            cx.update(|window, cx| failed.show(window, cx)).ok();
        })
        .detach();
}

impl Metrics {
    fn share_link(&self, locked: bool) -> Option<String> {
        let locked_at = locked.then_some(self.at);
        let board = self.board()?;
        Some(link(&board.id, &self.range(), self.every(), &self.view.vars, locked_at))
    }

    pub fn share(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let share = Share {
            link: Frame::input(window, cx),
            locked: false,
        };
        self.over = Some(Over::Share(share));
    }

    /// Keeps the link shown the view's own, whose times go on while it is open.
    pub fn write_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Over::Share(share)) = &self.over else { return };
        let link = self.share_link(share.locked).unwrap_or_default();
        if *share.link.read(cx).value() != link {
            share.link.update(cx, |input, cx| input.set_value(link, window, cx));
        }
    }

    /// Asks what a new dashboard is called, or changes the shown one's title and description.
    pub fn ask_details(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        let editing = self.board().filter(|_| shown).cloned();
        let now = editing.clone().unwrap_or_else(|| Dashboard {
            id: String::new(),
            title: String::new(),
            description: String::new(),
            panels: Vec::new(),
        });
        let title = cx.new(|cx| InputState::new(window, cx).default_value(now.title));
        title.update(cx, |title, cx| title.focus(window, cx));
        cx.subscribe_in(&title, window, |app, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => app.keep_details(window, cx),
            _ => {}
        })
        .detach();
        let description = cx.new(|cx| TextareaState::new(window, cx).default_value(now.description));
        self.over = Some(Over::Details(Details {
            title,
            description,
            from: EMPTY.into(),
            editing: editing.map(|board| board.id),
        }));
    }

    fn keep_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Over::Details(form)) = &self.over else { return };
        let title = form.title(cx);
        if title.is_empty() {
            return;
        }
        let description = form.description.read(cx).value().trim().to_owned();
        let copied = self.boards.iter().find(|board| *board.id == *form.from);
        let panels = copied.map(|board| board.panels.clone()).unwrap_or_default();
        let editing = form.editing.clone();
        self.over = None;
        cx.notify();
        match self.boards.iter_mut().find(|board| Some(&board.id) == editing.as_ref()) {
            Some(board) => (board.title, board.description) = (title, description),
            None => self.make_board(title, description, &panels, window, cx),
        }
    }
}

fn closes(hand: &Hand) -> impl Fn(&DialogClose, &mut Window, &mut App) + 'static {
    hand.hear(|app, _: &DialogClose, _, _| app.over = None)
}

fn share(app: &Metrics, share: &Share, hand: &Hand) -> Option<Dialog> {
    let board = app.board()?;
    let link = app.share_link(share.locked)?;
    let lock = match app.range() {
        Range::Between { .. } => "The range is already its own times, and the link keeps them.".to_owned(),
        range @ Range::Last(preset) => {
            let ((from, to), zone) = (bounds(&range, app.at), app.zone());
            format!(
                "Pins {} to the times it covers now, {} to {}, so the link shows the same data later.",
                preset.word().to_lowercase(),
                clock_of(from, &zone),
                clock_of(to, &zone)
            )
        }
    };
    let turn = hand.hear(|app, on: &bool, _, _| {
        if let Some(Over::Share(share)) = &mut app.over {
            share.locked = *on;
        }
    });
    let field = TextField::new(&share.link, "Link").hide_label().mono().read_only(true);
    let copy = CopyButton::new("copy", link)
        .words("Copy link", "Copied")
        .labeled(icons::COPY);
    let field = row()
        .w_full()
        .gap(px(8.0))
        .child(div().flex_1().min_w_0().child(field))
        .child(copy);
    let lock = SettingRow::new("lock", "Lock the time range")
        .description(SharedString::from(lock))
        .control(
            Switch::new("lock", "Lock the time range")
                .checked(share.locked)
                .on_change(turn),
        );
    Some(
        Dialog::new("share", "Share this view")
            .description(format!(
                "A link to {} with its range, refresh and variables.",
                board.title
            ))
            .cancel_label("Close")
            .on_close(closes(hand))
            .child(
                col()
                    .gap(px(16.0))
                    .child(ControlField::new("link", "Link", field))
                    .child(lock),
            ),
    )
}

fn details(app: &Metrics, form: &Details, hand: &Hand, cx: &App) -> Dialog {
    let (title, act) = match form.editing {
        Some(_) => ("Dashboard details", "Save"),
        None => ("New dashboard", "Create"),
    };
    let missing = form.title(cx).is_empty();
    let why = missing.then(|| SharedString::from("A dashboard needs a title."));
    let start = form.editing.is_none().then(|| {
        let copies = app
            .boards
            .iter()
            .map(|board| SelectOption::new(board.id.clone(), format!("A copy of {}", board.title)));
        SelectField::new(
            "from",
            "Start from",
            std::iter::once(SelectOption::new(EMPTY, "Empty")).chain(copies),
        )
        .description("An empty dashboard, or a copy of one's panels.")
        .value(form.from.clone())
        .on_change(hand.hear(|app, from: &SharedString, _, _| {
            if let Some(Over::Details(form)) = &mut app.over {
                form.from = from.clone();
            }
        }))
    });
    Dialog::new("details", title)
        .confirm(DialogConfirm::new(act, hand.press(Metrics::keep_details)).reason(why))
        .on_close(closes(hand))
        .child(
            col()
                .gap(px(16.0))
                .child(TextField::new(&form.title, "Title"))
                .child(TextField::area(&form.description, "Description").rows(2))
                .children(start),
        )
}

fn inspect(app: &Metrics, inspecting: &Inspecting, hand: &Hand) -> Dialog {
    let panel = &inspecting.panel;
    let mut read = inspecting.read.borrow_mut();
    let data = match &*read {
        Some((at, data)) if *at == app.at => data.clone(),
        _ => {
            let fresh = Rc::new(data(panel, &app.view.vars, &app.range(), app.at, &app.zone()));
            *read = Some((app.at, fresh.clone()));
            fresh
        }
    };
    let says = match &*data {
        Data::Lines(lines) => format!("The newest {} lines in the range, newest first.", lines.len()),
        Data::Series { steps, .. } => {
            let by = panel
                .group_by
                .map_or(String::new(), |label| format!(" by {}", label.word()));
            format!(
                "{}, {}{by}: {} steps, newest first.",
                panel.metric.word(),
                panel.aggregation.key(),
                steps.len()
            )
        }
    };
    let (kept, name) = (data.clone(), file_name(&panel.title));
    let save = DialogConfirm::new("Download CSV", move |_, window, cx| {
        download(name.clone(), kept.csv(), window, cx);
    });
    Dialog::new("inspect", format!("Inspect {}", panel.title))
        .width(DialogWidth::Xl)
        .description(says)
        .cancel_label("Close")
        .confirm(save)
        .on_close(closes(hand))
        .child(div().flex().flex_col().h(px(384.0)).child(data.table()))
}

pub fn draw(app: &Metrics, hand: &Hand, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let board = |id: &str| app.boards.iter().find(|board| board.id == id);
    Some(match app.over.as_ref()? {
        Over::Share(form) => share(app, form, hand)?.into_any_element(),
        Over::Details(form) => details(app, form, hand, cx).into_any_element(),
        Over::Inspect(inspecting) => inspect(app, inspecting, hand).into_any_element(),
        Over::DeletePanel(id) => board::deleting_panel(app.board()?.panel(id)?, hand).into_any_element(),
        Over::DeleteBoard(id) => board::deleting_board(board(id)?, hand).into_any_element(),
        Over::Rule(form) => rule_form::draw(app, form, hand, window, cx).into_any_element(),
        Over::DeleteRule(id) => {
            let rule = app.alerting.rules.iter().find(|rule| rule.id == *id)?;
            alerts::deleting(rule, hand).into_any_element()
        }
        Over::ClearResolved => alerts::clearing(app, hand).into_any_element(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::seed_dashboards;
    use crate::query::Preset;

    const AT: f64 = 1_794_992_400.0;

    fn csv(board: usize, title: &str) -> String {
        let board = seed_dashboards().remove(board);
        let panel = board.panels.iter().find(|panel| panel.title == title);
        let range = Range::Last(Preset::QuarterHour);
        data(
            panel.expect("a seeded panel"),
            &Variables::default(),
            &range,
            AT,
            &Zone::utc(),
        )
        .csv()
    }

    #[test]
    fn a_panel_s_steps_are_written_newest_first() {
        let csv = csv(0, "Requests by service");
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "time,api,worker,scheduler");
        assert!(lines[1].starts_with("2026-11-18T09:00:00Z,"), "{}", lines[1]);
        assert_eq!(lines.len(), 92, "a head, and both ends of ninety steps");
    }

    #[test]
    fn a_log_s_lines_are_quoted() {
        let csv = csv(1, "Worker logs");
        let first = csv.lines().nth(1).expect("a line");
        assert!(first.starts_with("0") && first.ends_with('"'), "{first}");
    }

    #[test]
    fn a_file_is_named_for_its_panel() {
        assert_eq!(file_name("Latency p95, by service"), "latency-p95-by-service.csv");
        assert_eq!(file_name("?"), "panel.csv");
    }
}
