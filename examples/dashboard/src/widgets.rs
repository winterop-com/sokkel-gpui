//! Every kind of widget a dashboard can hold, each drawn from the live source with its options.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ActivityItem, ActivityList, ActivityTone, AvatarSize, BarItem, BarList, Button, Cell, CheckboxField, Chip, Column,
    ControlSize, InputState, ListInset, ListRow, ListRows, LogView, MarkdownScale, MarkdownView, PersonAvatar,
    QuickAdd, StackPlace, StatusLook, Table, TextExt, TextRole, Toast, ToastKind, Tooltip, UptimeBar, Zone, col, icons,
    status_look, tokens,
};
use sokkel_gpui_charts::data::{Cell as Value, Row};
use sokkel_gpui_charts::{
    ChartExport, ChartKind, ChartPanel, ChartSpec, ChartStep, DashboardPanel, Fill, GaugePanel, PanelLegend,
    PanelSeries, StatPanel, TimeSeriesPanel,
};

use crate::app::Hand;
use crate::live::{Live, Run, RunState, Tone, ago, clock_of, on_call, upcoming, within};
use crate::model::{Group, Metric, Service, Style, Todo, Widget, WidgetKind};
use crate::sites;

/// What a widget reads besides its own options.
pub struct Reads {
    pub live: Rc<Live>,
    /// Every to-do, oldest first.
    pub todos: Vec<Todo>,
    pub twelve_hour: bool,
    pub zone: Zone,
    /// The dashboard is being arranged, so a widget can offer its options.
    pub editing: bool,
    pub hand: Hand,
}

impl Reads {
    fn clock(&self, at: i64) -> String {
        clock_of(at, self.twelve_hour, false, &self.zone)
    }
}

fn steps(metric: Metric) -> Option<[ChartStep; 3]> {
    let steps = metric.steps()?;
    Some(steps.map(|(from, color)| ChartStep::new(from).color(color)))
}

/// An id for a part inside a widget or a row.
fn part(of: &str, part: &str) -> SharedString {
    format!("{of}-{part}").into()
}

/// Saves a chart under its widget's name, where the person says.
fn save(name: SharedString) -> impl Fn(&ChartExport, &mut Window, &mut App) + 'static {
    move |export, window, cx| {
        let saved = export.save(&name, cx);
        window
            .spawn(cx, async move |cx| {
                let Err(error) = saved.await else { return };
                let failed = Toast::new(format!("The chart was not saved: {error}")).kind(ToastKind::Error);
                cx.update(|window, cx| failed.show(window, cx)).ok();
            })
            .detach();
    }
}

pub fn draw(widget: &Widget, reads: &Rc<Reads>, window: &mut Window, cx: &mut App) -> AnyElement {
    let (id, title) = (SharedString::from(widget.id.clone()), widget.title());
    let (live, options) = (&reads.live, &widget.options);
    let panel = || DashboardPanel::new(id.clone(), title.clone());
    match widget.kind {
        WidgetKind::Stat => stat(id, title, options.metric, live).into_any_element(),
        WidgetKind::Gauge => gauge(id, title, options.metric, live).into_any_element(),
        WidgetKind::Trend => trend(id, title, widget, reads).into_any_element(),
        WidgetKind::Bars => bars(id, title, options.group, live).into_any_element(),
        WidgetKind::Runs => {
            let runs = live.runs.iter();
            let runs = runs.filter(|run| !options.failed_only || run.state == RunState::Failed);
            let shown: Vec<Run> = runs.take(options.rows).cloned().collect();
            let panel = panel().subtitle("live").flush();
            if shown.is_empty() {
                let none = if options.failed_only {
                    "Nothing has failed lately."
                } else {
                    "No run yet."
                };
                return panel.empty(none).into_any_element();
            }
            panel.child(runs_table(id, shown, reads)).into_any_element()
        }
        WidgetKind::Activity => {
            let happenings = live.happenings.iter().take(options.rows);
            let items = happenings.map(|one| {
                let tone = match one.tone {
                    Tone::Critical => ActivityTone::Critical,
                    Tone::Warning => ActivityTone::Warning,
                    Tone::Info => ActivityTone::Info,
                    Tone::Good => ActivityTone::Good,
                    Tone::Quiet => ActivityTone::Quiet,
                };
                ActivityItem::new(one.id.clone(), one.text.clone(), ago(one.at, live.at)).tone(tone)
            });
            let list = ActivityList::new(part(&id, "list"), items).no_head();
            panel().subtitle("live").flush().child(list).into_any_element()
        }
        WidgetKind::Log => {
            let log = LogView::new(part(&id, "log"), live.log(options.service));
            let log = div().flex_grow_1().h(px(288.0)).child(log.follow(true).unframed());
            panel().subtitle("following").flush().child(log).into_any_element()
        }
        WidgetKind::Map => {
            let map = sites::draw(id.clone(), &live.sites, window, cx);
            let map = div().relative().flex_grow_1().h(sites::LEAST).child(map);
            panel()
                .subtitle("round trips, live")
                .flush()
                .child(map)
                .into_any_element()
        }
        WidgetKind::Note => {
            let empty = options.text.trim().is_empty();
            if empty && !reads.editing {
                return panel().empty("This note is empty.").into_any_element();
            }
            if empty {
                let own = widget.id.clone();
                let write = Button::new("write", "Write the note")
                    .outline()
                    .size(ControlSize::Sm)
                    .on_click(reads.hand.press(move |app, window, cx| app.configure(&own, window, cx)));
                return panel().child(div().flex().child(write)).into_any_element();
            }
            let text = MarkdownView::new(part(&id, "text"), options.text.clone()).scale(MarkdownScale::Message);
            panel().child(text).into_any_element()
        }
        WidgetKind::Todo => todo(panel(), widget, reads, window, cx).into_any_element(),
        WidgetKind::Upcoming => {
            let fires = upcoming(live.at, options.rows).into_iter().enumerate();
            let rows = fires.map(|(at, fire)| {
                let when = div().tabular().child(reads.clock(fire.at));
                let when = Tooltip::new(within(fire.at, live.at)).on(("in", at), false, when, window, cx);
                ListRow::new(("fire", at), fire.job)
                    .mono()
                    .icon(icons::CALENDAR_CLOCK.size(px(16.0)))
                    .detail(format!("{}, {}", fire.project, fire.what))
                    .aside(when)
            });
            let rows = rows.collect::<Vec<_>>();
            let rows = ListRows::new(part(&id, "fires"), rows).flush(ListInset::Panel);
            panel()
                .subtitle("on the schedules")
                .flush()
                .child(rows)
                .into_any_element()
        }
        WidgetKind::Uptime => {
            let t = tokens(window, cx);
            let services = Service::ALL.map(|service| {
                let name = service.word();
                let days = UptimeBar::new(name, format!("{name}, the last 90 days"), live.uptime(service));
                col()
                    .w_full()
                    .gap(px(4.0))
                    .child(div().code_role(&t, TextRole::Sm).child(name))
                    .child(days.min_bar_width(px(3.0)))
            });
            panel()
                .subtitle("the last 90 days")
                .child(col().w_full().gap(px(16.0)).children(services))
                .into_any_element()
        }
        WidgetKind::Oncall => {
            let rota = on_call(live.at, &reads.zone);
            let person = |id: &'static str, name: &'static str| {
                ListRow::new(id, name).icon(PersonAvatar::new(name).size(AvatarSize::Sm))
            };
            let look = StatusLook {
                label: "now".into(),
                ..status_look("running", cx)
            };
            let now = person("now", rota.now)
                .detail(format!("On call until {} tomorrow", reads.clock(rota.until)))
                .aside(Chip::look("state", look));
            let next = options.show_next.then(|| {
                person("next", rota.next)
                    .detail("Next on call")
                    .aside(within(rota.until, live.at))
            });
            let rows = ListRows::new(part(&id, "rota"), [Some(now), next].into_iter().flatten());
            panel()
                .subtitle("hands over at 09:00")
                .flush()
                .child(rows.flush(ListInset::Panel))
                .into_any_element()
        }
        WidgetKind::Projects => {
            let counts = live.counts(Group::Project);
            let total: u32 = counts.iter().map(|(_, runs)| runs).sum();
            let bars = counts.into_iter().map(|(project, runs)| {
                let share = f64::from(runs) / f64::from(total.max(1));
                BarItem::new(project, share).note(SharedString::from(format!("{runs} runs")))
            });
            panel()
                .subtitle("share of today's runs")
                .child(BarList::new(part(&id, "bars"), "Runs by project", bars))
                .into_any_element()
        }
    }
}

fn stat(id: SharedString, title: String, metric: Metric, live: &Live) -> StatPanel {
    let values = live.values(metric);
    let now = values.last().copied().unwrap_or(0.0);
    let before = values[values.len().saturating_sub(11)];
    let change = if before == 0.0 {
        0.0
    } else {
        (now - before) / before * 100.0
    };
    let up_is_good = matches!(metric, Metric::Runs | Metric::Success);
    let stat = StatPanel::new(id, title, now)
        .unit(metric.unit())
        .decimals(metric.decimals())
        .sparkline(values)
        .change(format!("{}{change:.0}%", if change >= 0.0 { "+" } else { "" }));
    let stat = match steps(metric) {
        Some(steps) => stat.thresholds(steps),
        None => stat.color(metric.color()),
    };
    if change.abs() < 1.0 {
        stat
    } else {
        stat.good((change > 0.0) == up_is_good)
    }
}

fn gauge(id: SharedString, title: String, metric: Metric, live: &Live) -> GaugePanel {
    let most = match metric {
        Metric::Latency => 500.0,
        Metric::Queue => 60.0,
        _ => 100.0,
    };
    let gauge = GaugePanel::new(id, title, live.values(metric).last().copied())
        .min(0.0)
        .max(most)
        .unit(metric.unit())
        .decimals(metric.decimals())
        .color(metric.color());
    match steps(metric) {
        Some(steps) => gauge.thresholds(steps),
        None => gauge,
    }
}

fn trend(id: SharedString, title: String, widget: &Widget, reads: &Reads) -> TimeSeriesPanel {
    let (metric, beside) = (widget.options.metric, widget.options.beside());
    let readings = reads.live.readings.iter();
    let times = readings.map(|reading| clock_of(reading.at, reads.twelve_hour, true, &reads.zone));
    let series = [Some(metric), beside]
        .into_iter()
        .flatten()
        .map(|metric| PanelSeries::new(metric.label(), reads.live.values(metric)).color(metric.color()));
    let one_unit = beside.is_none_or(|beside| beside.unit() == metric.unit());
    TimeSeriesPanel::new(id.clone(), title, times, series)
        .subtitle("live")
        .unit(if one_unit { metric.unit() } else { "" })
        .fill(match widget.options.style {
            Style::Line => Fill::None,
            Style::Area => Fill::Gradient,
        })
        .min(0.0)
        .label_every(15)
        .legend(match beside {
            Some(_) => PanelLegend::List,
            None => PanelLegend::None,
        })
        .on_export(save(id))
}

fn bars(id: SharedString, title: String, group: Group, live: &Live) -> ChartPanel {
    let counts = live.counts(group);
    let order: Vec<String> = counts.iter().map(|(name, _)| (*name).to_owned()).collect();
    let rows = counts.into_iter().map(|(name, runs)| {
        Row::of([
            ("name".to_owned(), Value::text(name)),
            ("runs".to_owned(), Value::from(f64::from(runs))),
        ])
    });
    let spec = ChartSpec::new(rows.collect::<Vec<_>>())
        .x("name")
        .y("runs")
        .field_name("runs", "Runs")
        .color("runs", "chart-1")
        .order(order)
        .horizontal(group != Group::Project);
    ChartPanel::new(id.clone(), title, ChartKind::Bar, spec)
        .subtitle("since midnight")
        .legend(PanelLegend::None)
        .on_export(save(id))
}

fn runs_table(id: SharedString, runs: Vec<Run>, reads: &Rc<Reads>) -> Table<Run> {
    let reads = reads.clone();
    let columns = [
        Column::new("job", "Job", |run: &Run| Cell::code(run.job))
            .share(px(128.0), 1.0)
            .stack(StackPlace::Primary),
        Column::new("project", "Project", |run: &Run| Cell::text(run.project).muted())
            .width(px(96.0))
            .stack(StackPlace::Line),
        Column::drawn("state", "State", |run: &Run, _, cx| {
            Cell::element(Chip::status(part(&run.id, "state"), run.state.word(), cx))
        })
        .width(px(112.0))
        .stack(StackPlace::Secondary),
        Column::drawn("when", "Started", move |run: &Run, window, cx| {
            let when = div().tabular().child(reads.clock(run.started));
            let words = Tooltip::new(ago(run.started, reads.live.at));
            Cell::element(words.on(part(&run.id, "ago"), false, when, window, cx)).muted()
        })
        .width(px(80.0))
        .end(),
    ];
    Table::new(
        part(&id, "runs"),
        "Runs",
        runs,
        |run: &Run| run.id.clone().into(),
        columns,
    )
    .list()
    .unframed()
    .stack_below(px(360.0))
}

fn todo(panel: DashboardPanel, widget: &Widget, reads: &Reads, window: &mut Window, cx: &mut App) -> DashboardPanel {
    let hand = &reads.hand;
    let mine: Vec<&Todo> = reads.todos.iter().filter(|todo| todo.widget == widget.id).collect();
    let open = mine.iter().filter(|todo| !todo.done).count();
    let clear = (open < mine.len()).then(|| {
        let list = widget.id.clone();
        Button::new("clear", "Clear done")
            .ghost()
            .size(ControlSize::Xs)
            .on_click(hand.press(move |app, _, _| app.clear_done(&list)))
    });
    let typed = SharedString::from(format!("{}-typed", widget.id));
    let typed = window.use_keyed_state(typed, cx, InputState::new);
    let list = widget.id.clone();
    let add = QuickAdd::new(&typed)
        .placeholder("Add a to-do")
        .on_add(hand.hear(move |app, text: &SharedString, _, cx| app.add_todo(&list, text, cx)));
    let shown: Vec<_> = mine
        .iter()
        .filter(|todo| !(todo.done && widget.options.hide_done))
        .map(|todo| {
            let id = todo.id.clone();
            CheckboxField::new(SharedString::from(todo.id.clone()), todo.text.clone())
                .checked(todo.done)
                .on_change(hand.hear(move |app, done: &bool, _, _| app.tick_todo(&id, *done)))
        })
        .collect();
    let t = tokens(window, cx);
    let list = if shown.is_empty() {
        let none = if mine.is_empty() {
            "Nothing to do yet."
        } else {
            "Everything is done."
        };
        div()
            .text_role(&t, TextRole::Sm)
            .text_color(t.color("muted-foreground"))
            .child(none)
            .into_any_element()
    } else {
        col().w_full().gap(px(8.0)).children(shown).into_any_element()
    };
    let panel = panel.subtitle(format!("{open} open"));
    let panel = match clear {
        Some(clear) => panel.action(clear),
        None => panel,
    };
    panel.child(col().w_full().gap(px(12.0)).child(add).child(list))
}
