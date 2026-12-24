//! The dashboards' panels, each reading the range, the comparison and the segment of the view, so
//! the overview, the revenue page and a report draw the same panel the same way.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ActivityItem, ActivityList, ActivityTone, Button, Cell, Column, ControlSize, IconButton, Table, Toast, ToastKind,
};
use sokkel_gpui_charts::data::{Cell as Value, Row};
use sokkel_gpui_charts::{
    BarPanel, ChartExport, ChartKind, ChartPanel, ChartSpec, ChartWords, DashboardPanel, Fill, PanelLegend,
    PanelSeries, PanelSpan, StatPanel, TimeSeriesPanel,
};
use sokkel_gpui_maps::{
    Basemap, BoundaryLayer, ColorScale, MapControls, MapFeature, MapLegend, MapPopup, MapState, MapView, PointLayer,
    world_countries,
};

use crate::app::Hand;
use crate::metrics::{CountryFigure, Kpis, TopCustomer};
use crate::model::{BEFORE_COLOR, Kpi, PAID, PanelId, Plan, REGIONS, REPORT_KPIS, Widget};
use crate::parts::{self, Tone, change, describe, plan_column, points};
use crate::reads::Reads;
use crate::stream::StreamState;

/// How many changes the live feed lists.
const FEED: usize = 7;

/// The chart's height in a panel of an ordinary dashboard row.
const CHART: gpui::Pixels = px(256.0);

/// Saves a chart under a name, where the person says.
pub fn save(name: impl Into<SharedString>) -> impl Fn(&ChartExport, &mut Window, &mut App) + 'static {
    let name = name.into();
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

fn part(of: &str, part: &str) -> SharedString {
    format!("{of}-{part}").into()
}

/// What the feed shows beside the figures: which of its rows were read, and how the stream goes.
#[derive(Clone)]
pub struct Feed {
    /// The changes after this moment are new.
    pub seen: i64,
    pub read: Rc<[String]>,
    pub streaming: StreamState,
    /// What the button does to the stream: its words and its icon.
    pub turn: (&'static str, sokkel_gpui::Icon),
}

/// Draws a dashboard's widget under its id there.
pub fn draw(
    id: SharedString,
    widget: Widget,
    reads: &Rc<Reads>,
    feed: &Feed,
    hand: &Hand,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match widget {
        Widget::Kpi(kpi) => tile(id, kpi, reads).into_any_element(),
        Widget::Plans => plans(id, reads).into_any_element(),
        Widget::Feed => live(id, reads, feed, hand).into_any_element(),
        // a dashboard has a tile for each key figure in this one's place
        Widget::Panel(PanelId::Kpis) => gpui::Empty.into_any_element(),
        Widget::Panel(PanelId::Revenue) => revenue(id, reads).into_any_element(),
        Widget::Panel(PanelId::Funnel) => funnel(id, reads).into_any_element(),
        Widget::Panel(PanelId::Countries) => countries(id, reads, window, cx).into_any_element(),
        Widget::Panel(PanelId::Customers) => customers(id, reads, hand).into_any_element(),
        Widget::Panel(PanelId::Movements) => movements(id, reads, cx).into_any_element(),
        Widget::Panel(PanelId::Regions) => regions(id, reads).into_any_element(),
        Widget::Panel(PanelId::Cohorts) => cohorts(id, reads).into_any_element(),
    }
}

/// A report's panel, each with the room it takes there.
pub fn report(
    panel: PanelId,
    reads: &Rc<Reads>,
    feed: &Feed,
    hand: &Hand,
    window: &mut Window,
    cx: &mut App,
) -> Vec<(PanelSpan, AnyElement)> {
    let span = match panel {
        PanelId::Kpis => {
            let tiles = REPORT_KPIS.map(|kpi| {
                let id = SharedString::from(format!("kpi-{}", kpi.name()));
                (PanelSpan::Sixth, tile(id, kpi, reads).into_any_element())
            });
            return tiles.into();
        }
        PanelId::Revenue | PanelId::Cohorts => PanelSpan::Full,
        PanelId::Countries => PanelSpan::TwoThirds,
        PanelId::Funnel => PanelSpan::Third,
        PanelId::Customers | PanelId::Movements | PanelId::Regions => PanelSpan::Half,
    };
    let drawn = draw(panel.name().into(), Widget::Panel(panel), reads, feed, hand, window, cx);
    vec![(span, drawn)]
}

/// One key figure, with its trend over the range and its change from the period before.
fn tile(id: SharedString, kpi: Kpi, reads: &Reads) -> StatPanel {
    let (now, before, money) = (reads.kpis(), reads.kpis_before(), reads.money);
    let whole = move |value: f64| money.whole(value);
    let short = move |value: f64| money.short(value);
    let stat = |value: f64, color: &'static str| StatPanel::new(id.clone(), kpi.name(), value).color(color);
    let versus = |stat: StatPanel, of: &dyn Fn(&Kpis) -> f64| {
        let Some(before) = before else { return stat };
        let (a, b) = (of(now), of(before));
        let stat = stat.good(a >= b);
        match change(a, b) {
            Some(change) => stat.change(change),
            None => stat,
        }
    };
    match kpi {
        Kpi::Revenue => {
            let stat = stat(now.revenue as f64, "chart-2").format(short);
            versus(stat, &|of| of.revenue as f64)
                .sparkline(now.trend.revenue.iter().copied())
                .info("Invoices paid in the range, less refunds.")
        }
        Kpi::Mrr => {
            let stat = stat(now.mrr as f64, "chart-1").format(short);
            versus(stat, &|of| of.mrr as f64)
                .sparkline(now.trend.mrr.iter().copied())
                .info("What the paying teams pay each month, at the end of the range.")
        }
        Kpi::Arr => stat(now.mrr as f64 * 12.0, "chart-1")
            .format(short)
            .note("MRR times twelve"),
        Kpi::Active => versus(stat(now.active as f64, "chart-3"), &|of| of.active as f64)
            .sparkline(now.trend.active.iter().copied()),
        Kpi::Paying => versus(stat(now.paying as f64, "chart-2"), &|of| of.paying as f64),
        Kpi::Arpa => {
            let arpa = |of: &Kpis| match of.paying {
                0 => 0.0,
                paying => of.mrr as f64 / paying as f64,
            };
            versus(stat(arpa(now), "chart-3").format(whole), &arpa)
                .info("Average revenue per account: MRR over the paying teams.")
        }
        Kpi::Signups => versus(stat(now.signups as f64, "chart-4"), &|of| of.signups as f64)
            .sparkline(now.trend.signups.iter().copied()),
        Kpi::Conversion => {
            let stat = stat(now.conversion, "good").unit("%").decimals(1);
            let stat = stat.sparkline(now.trend.conversion.iter().copied());
            match before {
                Some(before) => stat
                    .change(points(now.conversion, before.conversion))
                    .good(now.conversion >= before.conversion),
                None => stat,
            }
        }
        Kpi::Churn => {
            let stat = stat(now.churn, "critical")
                .unit("%")
                .decimals(1)
                .sparkline(now.trend.churn.iter().copied())
                .info("Paying teams that left in the range, as a share of those paying at its start.");
            match before {
                Some(before) => stat
                    .change(points(now.churn, before.churn))
                    .good(now.churn <= before.churn),
                None => stat,
            }
        }
        Kpi::Refunded => {
            let ((count, amount), before) = reads.refunds();
            let invoices = if count == 1 { "invoice" } else { "invoices" };
            let stat = stat(amount as f64, "warning")
                .format(whole)
                .note(format!("{count} {invoices}"));
            let Some((_, before)) = before else { return stat };
            let stat = stat.good(amount <= before);
            match change(amount as f64, before as f64) {
                Some(change) => stat.change(change),
                None => stat,
            }
        }
    }
}

/// Revenue over the range, by plan, with the period before as a dashed line.
fn revenue(id: SharedString, reads: &Reads) -> TimeSeriesPanel {
    let money = reads.money;
    let (team, business, before) = reads.revenue();
    let plan = reads.view.segment.plan;
    let values = |values: &[Option<i64>]| {
        values
            .iter()
            .map(|value| value.map(|value| value as f64))
            .collect::<Vec<_>>()
    };
    let paid = |plan: Plan, of: &[Option<i64>]| {
        PanelSeries::new(plan.name(), values(of))
            .color(plan.color())
            .stack("paid")
    };
    let team = (plan != Some(Plan::Business)).then(|| paid(Plan::Team, team));
    let business = (plan != Some(Plan::Team)).then(|| paid(Plan::Business, business));
    let before = before.map(|before| {
        PanelSeries::new("Period before", values(before))
            .color(BEFORE_COLOR)
            .dashed()
    });
    let times = reads.span.buckets.iter().map(|bucket| bucket.label.clone());
    TimeSeriesPanel::new(id, "Revenue", times, [team, business, before].into_iter().flatten())
        .subtitle(format!("by plan, {}", reads.view.range.said()))
        .info(
            "Invoices paid in each step of the range, stacked by plan. The dashed line is the same step of the period \
             before.",
        )
        .stacked()
        .fill(Fill::Solid)
        .format(move |value| money.whole(value))
        .height(CHART)
        .empty(reads.free())
        .on_export(save("revenue"))
}

/// Visitors to paying teams, over the teams that signed up in the range.
fn funnel(id: SharedString, reads: &Reads) -> ChartPanel {
    let stages = reads.funnel();
    let paid = |stages: &[crate::metrics::Stage]| stages.last().map_or(0.0, |stage| stage.of_first);
    let before = reads.funnel_before();
    let before = before.map_or_else(String::new, |before| format!(", {:.1}% before", paid(before)));
    let named = stages.iter().map(|stage| (stage.name, stage.count));
    ChartPanel::new(id, "Sign-up funnel", ChartKind::Funnel, stages_chart(named))
        .subtitle(format!("{:.1}% paid{before}", paid(stages)))
        .info(
            "The teams that signed up in the range, and how far each got within 90 days: a project, a teammate \
             invited, a paid plan.",
        )
        .legend(PanelLegend::None)
        .height(CHART)
        .on_export(save("signup-funnel"))
}

/// A funnel's stages, in their order.
pub fn stages_chart<'a>(stages: impl Iterator<Item = (&'a str, i64)>) -> ChartSpec {
    let stages: Vec<_> = stages.collect();
    let rows = stages
        .iter()
        .map(|(stage, teams)| Row::of([("stage", Value::from(*stage)), ("teams", Value::from(*teams as f64))]));
    let rows: Vec<Row> = rows.collect();
    ChartSpec::new(rows)
        .x("stage")
        .y("teams")
        .order(stages.iter().map(|(stage, _)| *stage))
}

/// Paid revenue by country, each country filled by it, or a point for one the world's outlines are
/// too coarse to hold; a press opens its figures.
fn countries(id: SharedString, reads: &Reads, window: &mut Window, cx: &mut App) -> DashboardPanel {
    let map = window.use_keyed_state(part(&id, "state"), cx, |_, _| MapState::new());
    let (figures, money, compare) = (reads.countries(), reads.money, reads.view.compare);
    let most = figures.iter().map(|one| one.revenue).max().unwrap_or(0).max(1) as f64;
    let scale = ColorScale::sequential([0.1, 0.25, 0.5, 0.75].map(|share| (most * share).round()), "chart-2")
        .format(move |value| money.short(value));
    let world = world_countries();
    let drawn = |figure: &&CountryFigure| world.iter().any(|one| one.id == figure.country.code);
    let (areas, small): (Vec<&CountryFigure>, Vec<_>) = figures.iter().partition(drawn);
    let areas = areas.iter().map(|one| (one.country.code, one.revenue as f64));
    let small: Rc<[MapFeature]> = small
        .iter()
        .map(|one| {
            MapFeature::point(one.country.code, one.country.at)
                .label(one.country.name)
                .value(one.revenue as f64)
        })
        .collect();
    let total: i64 = figures.iter().map(|one| one.revenue).sum();
    let chosen = map.read(cx).selected().and_then(|code| {
        let figure = figures.iter().find(|one| code == one.country.code)?;
        let feature = world.iter().chain(small.iter()).find(|one| one.id == *code)?;
        let revenue = figure.revenue as f64;
        let popup = MapPopup::of(figure.country.name, feature).description(figure.country.region.name());
        let popup = match scale.color_of(&revenue.into()) {
            Some(color) => popup.keyed_row("Revenue", money.whole(revenue), color),
            None => popup.row("Revenue", money.whole(revenue)),
        };
        let popup = if compare {
            let before = figure.before as f64;
            popup
                .row("Period before", money.whole(before))
                .row("Change", change(revenue, before).unwrap_or("new".into()))
        } else {
            popup
        };
        let share = if total == 0 {
            0.0
        } else {
            revenue / total as f64 * 100.0
        };
        let map = map.clone();
        Some(
            popup
                .row("Share of all", format!("{share:.1}%"))
                .on_close(move |_, cx| map.update(cx, |map, cx| map.select(None, cx))),
        )
    });
    let legend = MapLegend::new()
        .title("Revenue")
        .description(reads.view.range.name())
        .scale(scale.clone())
        .captions("Less", "More");
    let view = MapView::new(&map, "Paid revenue by country")
        .basemap(Basemap::world())
        .framed(false)
        .controls(MapControls {
            export: true,
            ..MapControls::default()
        })
        .file("revenue-by-country")
        .with(
            BoundaryLayer::countries()
                .values(areas)
                .scale(scale.clone())
                .unvalued(false),
        )
        .with(PointLayer::new(small).scale(scale))
        .with(legend);
    let view = match chosen {
        Some(popup) => view.with(popup),
        None => view,
    };
    DashboardPanel::new(id, "Revenue by country")
        .subtitle(format!("{}, {}", money.short(total as f64), reads.view.range.said()))
        .flush()
        .child(div().relative().flex_grow_1().min_h(px(320.0)).child(view))
}

/// The teams paying most, with what they paid at the range's start.
fn customers(id: SharedString, reads: &Rc<Reads>, hand: &Hand) -> DashboardPanel {
    let all = hand.go("customers");
    let all = Button::new("all", "All customers")
        .size(ControlSize::Xs)
        .ghost()
        .on_click(move |_, window, cx| all(window, cx));
    let panel = DashboardPanel::new(id.clone(), "Top customers")
        .subtitle("by MRR")
        .flush()
        .action(all);
    let top = reads.top();
    if top.is_empty() {
        return panel.empty("No paying team in this segment.");
    }
    let money = reads.money;
    let name = |reads: &Reads, row: &TopCustomer| SharedString::from(reads.world.teams[row.team].name.clone());
    let named = reads.clone();
    let columns = vec![
        Column::new("team", "Team", move |row: &TopCustomer| Cell::text(name(&named, row))).share(px(144.0), 1.0),
        plan_column(|row: &TopCustomer| row.plan),
        Column::new("seats", "Seats", |row: &TopCustomer| Cell::text(row.seats.to_string()))
            .width(px(64.0))
            .end(),
        Column::new("mrr", "MRR", move |row: &TopCustomer| {
            Cell::text(money.whole(row.mrr as f64))
        })
        .width(px(88.0))
        .end(),
    ];
    let moved = Column::new("change", "Change", |row: &TopCustomer| {
        if row.before == 0 {
            return Cell::text("new").muted();
        }
        let said = Cell::text(change(row.mrr as f64, row.before as f64).unwrap_or_else(|| "-".to_owned()));
        if row.mrr >= row.before {
            said.muted()
        } else {
            said.ink("critical-ink")
        }
    });
    let moved = reads.view.compare.then(|| moved.width(px(88.0)).end());
    let (keyed, named, opened, hand) = (reads.clone(), reads.clone(), reads.clone(), hand.clone());
    let table = Table::new(
        part(&id, "teams"),
        "Top customers",
        top,
        move |row: &TopCustomer| keyed.world.teams[row.team].id.clone().into(),
        columns.into_iter().chain(moved).collect::<Vec<_>>(),
    )
    .named(move |row| named.world.teams[row.team].name.clone())
    .list()
    .unframed()
    .stack_below(px(420.0))
    .on_open(move |row, window, cx| {
        let team = &opened.world.teams[row.team].id;
        hand.go(format!("customers/{team}"))(window, cx);
    });
    panel.child(table)
}

/// The latest sign-ups, upgrades, orders and teams leaving, those since it was last read marked new.
fn live(id: SharedString, reads: &Reads, feed: &Feed, hand: &Hand) -> DashboardPanel {
    let money = reads.money;
    let mut unread = 0;
    let items: Vec<ActivityItem> = reads
        .feed(FEED)
        .into_iter()
        .map(|(change, team)| {
            let said = describe(change, team);
            let mrr = match said.mrr {
                0 => String::new(),
                mrr => format!(", {} MRR", signed(mrr, |value| money.whole(value))),
            };
            let tone = match said.tone {
                Tone::Good => ActivityTone::Good,
                Tone::Info => ActivityTone::Info,
                Tone::Warning => ActivityTone::Warning,
                Tone::Critical => ActivityTone::Critical,
            };
            let when = parts::ago(change.at, reads.world.now);
            let item = ActivityItem::new(change.id.clone(), format!("{}{mrr}", said.text), when)
                .icon(said.icon)
                .tone(tone);
            let item = if change.at > feed.seen && !feed.read.contains(&change.id) {
                unread += 1;
                item.unread(true)
            } else {
                item
            };
            match team {
                Some(team) => {
                    let open = hand.go(format!("customers/{}", team.id));
                    item.action("Open", move |_, window, cx| open(window, cx))
                }
                None => item,
            }
        })
        .collect();
    let subtitle = match feed.streaming {
        StreamState::Live => format!("{unread} new"),
        StreamState::Off => "paused".to_owned(),
        StreamState::Hidden => "waiting for the window".to_owned(),
        StreamState::Full => "stopped at the limit".to_owned(),
    };
    let mark = Button::new("read-all", "Mark all read")
        .ghost()
        .size(ControlSize::Xs)
        .disabled(unread == 0)
        .on_click(hand.press(|app, _, cx| app.prefs.feed_seen = sokkel_gpui::now(cx)));
    let (words, icon) = feed.turn;
    let turn = IconButton::new("turn", icon, words)
        .size(ControlSize::Xs)
        .on_click(hand.press(|app, _, _| app.toggle_stream()));
    let list = ActivityList::new(part(&id, "list"), items)
        .no_head()
        .empty("Nothing has happened in this segment yet.")
        .on_read(hand.hear(|app, id: &SharedString, _, _| app.feed_read.push(id.to_string())));
    DashboardPanel::new(id, "Live")
        .subtitle(subtitle)
        .flush()
        .action(mark)
        .action(turn)
        .child(list)
}

/// A sum with its sign before it: `+$40`, `-$40`.
pub fn signed(sum: i64, write: impl Fn(f64) -> String) -> String {
    let sign = if sum < 0 { '-' } else { '+' };
    format!("{sign}{}", write(sum.abs() as f64))
}

/// Paid revenue over the range, by plan.
fn plans(id: SharedString, reads: &Reads) -> ChartPanel {
    let money = reads.money;
    let paid = reads.revenue_of_plans();
    let rows: Vec<Row> = PAID
        .iter()
        .zip(paid)
        .map(|(plan, paid)| {
            Row::of([
                ("plan", Value::from(plan.name())),
                ("revenue", Value::from(*paid as f64)),
            ])
        })
        .collect();
    let spec = ChartSpec::new(rows)
        .x("plan")
        .y("revenue")
        .total("revenue")
        .color(Plan::Team.name(), Plan::Team.color())
        .color(Plan::Business.name(), Plan::Business.color())
        .format(move |value| money.short(value));
    ChartPanel::new(id, "Revenue by plan", ChartKind::Donut, spec)
        .subtitle(reads.view.range.said())
        .height(CHART)
        .empty(paid.iter().all(|paid| *paid == 0))
        .on_export(save("revenue-by-plan"))
}

/// Where MRR went over the range: what new teams added, what teams paying more and less changed,
/// what teams leaving took, and the net change.
fn movements(id: SharedString, reads: &Reads, cx: &App) -> ChartPanel {
    let money = reads.money;
    let (start, flow) = reads.movements();
    let steps = [
        ("New", flow.new_mrr),
        ("Expansion", flow.expansion),
        ("Contraction", -flow.contraction),
        ("Churn", -flow.churn_mrr),
    ];
    let net: i64 = steps.iter().map(|(_, mrr)| mrr).sum();
    let rows = steps.map(|(step, mrr)| Row::of([("step", Value::from(step)), ("mrr", Value::from(mrr as f64))]));
    let spec = ChartSpec::new(Vec::from(rows))
        .x("step")
        .y("mrr")
        .order(steps.map(|(step, _)| step))
        .words(ChartWords {
            total: "Net".into(),
            ..ChartWords::read(cx)
        })
        .format(move |value| money.short(value));
    ChartPanel::new(id, "MRR movements", ChartKind::Waterfall, spec)
        .subtitle(format!(
            "{} to {}",
            money.short(start as f64),
            money.short((start + net) as f64)
        ))
        .info(
            "What teams starting to pay added to MRR over the range, what teams paying more or less changed, what \
             teams leaving took, and the net change.",
        )
        .legend(PanelLegend::None)
        .height(CHART)
        .empty(reads.free())
        .on_export(save("mrr-movements"))
}

/// Paid revenue by region, beside the period before.
fn regions(id: SharedString, reads: &Reads) -> BarPanel {
    let money = reads.money;
    let (now, before) = reads.regions();
    let there = |region| reads.view.segment.region.is_none_or(|only| only == region);
    let shown: Vec<_> = REGIONS.into_iter().filter(|region| there(*region)).collect();
    let series = |name, of: &std::collections::BTreeMap<_, i64>, color| {
        PanelSeries::new(name, shown.iter().map(|region| of[region] as f64)).color(color)
    };
    let this = series("This period", now, "chart-2");
    let before = before.map(|before| series("Period before", before, BEFORE_COLOR));
    let names = shown.iter().map(|region| region.name());
    BarPanel::new(
        id,
        "Revenue by region",
        names,
        [Some(this), before].into_iter().flatten(),
    )
    .subtitle(reads.view.range.said())
    .horizontal()
    .format(move |value| money.whole(value))
    .height(CHART)
    .empty(reads.free())
    .on_export(save("revenue-by-region"))
}

/// The share of each month's new paying teams still paying each month after.
fn cohorts(id: SharedString, reads: &Reads) -> ChartPanel {
    let grid = reads.cohorts();
    let rows = grid.cells.iter().map(|cell| {
        Row::of([
            ("cohort", Value::from(cell.cohort.as_str())),
            ("month", Value::from(cell.month.as_str())),
            ("retained", Value::from(cell.retained)),
        ])
    });
    let spec = ChartSpec::new(rows.collect::<Vec<_>>())
        .x("month")
        .y("retained")
        .series("cohort")
        .order(grid.months.iter().cloned())
        .series_order(grid.order.iter().cloned())
        .unit("%")
        .show_scale(true);
    ChartPanel::new(id, "Retention by cohort", ChartKind::Heatmap, spec)
        .subtitle("paying teams, by the month they first paid")
        .info(
            "Each row is the teams that first paid in a month; each cell the share of them still paying that many \
             months later.",
        )
        .legend(PanelLegend::None)
        .height(px(320.0))
        .empty(grid.cells.is_empty())
        .on_export(save("retention-by-cohort"))
}
