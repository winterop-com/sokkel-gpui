//! Making or changing an alert rule, with a live chart of what it reads against its threshold.

use gpui::{App, Context, Entity, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Chip, Columns, ControlField, Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded, InputEvent, InputState,
    NumberField, Segment, Segmented, SelectField, SelectOption, SwitchField, TextExt, TextField, TextRole, Typed, col,
    row, tokens,
};
use sokkel_gpui_charts::{ChartStep, Fill, PanelLegend, PanelSeries, TimeSeriesPanel};
use tidevann_shared::Demo as _;

use crate::alerting::{AlertRule, Condition, Severity, crosses, written};
use crate::app::{Hand, Metrics, say};
use crate::choice::{Choice, options, segments};
use crate::dialogs::Over;
use crate::query::{Preset, Query, Range, read_series, span_of, time_label};
use crate::source::{ALL, Aggregation, Filter, HOSTS, Label, MetricId, SERVICES, metric_of};

/// How long a value must stay over, in seconds.
const HOLDS: [(&str, &str); 6] = [
    ("0", "At once"),
    ("10", "10s"),
    ("15", "15s"),
    ("30", "30s"),
    ("60", "1m"),
    ("300", "5m"),
];

pub struct RuleForm {
    draft: AlertRule,
    name: Entity<InputState>,
    /// The name of the rule being changed; without it, a new one is made.
    editing: Option<String>,
}

fn fresh() -> AlertRule {
    AlertRule {
        id: String::new(),
        name: String::new(),
        metric: MetricId::LatencyP95,
        aggregation: Aggregation::Avg,
        filter: vec![(Label::Service, "api".into())],
        condition: Condition::Above,
        threshold: 200.0,
        for_seconds: 15.0,
        severity: Severity::Warning,
        enabled: true,
    }
}

/// The value a filter holds a label to, or that of any.
pub fn filtered(filter: &Filter, label: Label) -> SharedString {
    let held = filter.iter().find(|(one, _)| *one == label);
    held.map_or(ALL.into(), |(_, value)| value.clone().into())
}

/// Holds a label to a value, or lets any through.
pub fn hold(filter: &mut Filter, label: Label, value: &str) {
    filter.retain(|(one, _)| *one != label);
    if value != ALL {
        filter.push((label, value.to_owned()));
    }
}

/// "Any host", then each.
pub fn any_or(any: &'static str, values: impl IntoIterator<Item = &'static str>) -> Vec<SelectOption> {
    let values = values.into_iter().map(|value| SelectOption::new(value, value));
    std::iter::once(SelectOption::new(ALL, any)).chain(values).collect()
}

/// The aggregation kept where the metric takes it, else its first.
pub fn aggregation_for(metric: MetricId, now: Aggregation) -> Aggregation {
    let takes = metric_of(metric).aggregations;
    if takes.contains(&now) { now } else { takes[0] }
}

impl Metrics {
    /// Opens the form for a new rule, or for one there is.
    pub fn ask_rule(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let rule = id.and_then(|id| self.alerting.rules.iter().find(|rule| rule.id == id));
        let editing = rule.map(|rule| rule.name.clone());
        let draft = rule.cloned().unwrap_or_else(fresh);
        let name = cx.new(|cx| InputState::new(window, cx).default_value(draft.name.clone()));
        name.update(cx, |name, cx| name.focus(window, cx));
        cx.subscribe_in(
            &name,
            window,
            |app, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let name = input.read(cx).value().to_string();
                    app.draft_rule(|draft| draft.name = name);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => app.keep_rule(window, cx),
                _ => {}
            },
        )
        .detach();
        self.over = Some(Over::Rule(RuleForm { draft, name, editing }));
    }

    fn draft_rule(&mut self, change: impl FnOnce(&mut AlertRule)) {
        if let Some(Over::Rule(form)) = &mut self.over {
            change(&mut form.draft);
        }
    }

    fn keep_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Over::Rule(form)) = &self.over else { return };
        let name = form.draft.name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let (mut rule, new) = (form.draft.clone(), form.editing.is_none());
        rule.name = name.clone();
        self.over = None;
        cx.notify();
        if new {
            rule.id = self.alerting.next_id("rule");
            self.alerting.rules.push(rule);
            say(format!("{name} added"), window, cx);
            self.go("alerts");
        } else {
            if let Some(was) = self.alerting.rules.iter_mut().find(|one| one.id == rule.id) {
                *was = rule;
            }
            say(format!("{name} saved"), window, cx);
        }
        self.evaluate(window, cx);
    }
}

/// The last quarter hour of what the rule reads, its threshold drawn across it, and where the value
/// stands now.
fn preview(app: &Metrics, rule: &AlertRule, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let span = span_of(&Range::Last(Preset::QuarterHour), app.scraped, 90.0);
    let query = Query {
        metric: rule.metric,
        aggregation: rule.aggregation,
        group_by: None,
        filters: vec![rule.filter.clone()],
    };
    let series = read_series(&query, &span);
    let now = series.first().and_then(|one| one.values.last().copied());
    let metric = metric_of(rule.metric);
    let (below, over) = match rule.condition {
        Condition::Above => ("good", rule.severity.status()),
        Condition::Below => (rule.severity.status(), "good"),
    };
    let zone = app.zone();
    let chart = TimeSeriesPanel::new(
        "preview",
        "The last 15 minutes",
        span.times.iter().map(|time| time_label(*time, &span, &zone)),
        series
            .iter()
            .map(|one| PanelSeries::new(one.name.clone(), one.values.iter().copied()).color("chart-2")),
    )
    .subtitle(metric.label)
    .unit(metric.unit)
    .decimals(metric.decimals)
    .thresholds([
        ChartStep::new(None).color(below),
        ChartStep::new(Some(rule.threshold)).color(over),
    ])
    .fill(Fill::Gradient)
    .legend(PanelLegend::None)
    .height(px(160.0))
    .empty(series.is_empty());
    let (state, then) = match (crosses(rule, now), rule.for_seconds) {
        (false, _) => ("normal", "within the threshold.".to_owned()),
        (true, 0.0) => ("firing", "so the rule would fire.".to_owned()),
        (true, held) => ("pending", format!("so it fires if it stays over for {held}s.")),
    };
    let says = gpui::div()
        .min_w_0()
        .text_role(&t, TextRole::Body)
        .text_color(t.color("muted-foreground"))
        .child(format!("Now {}, {then}", written(rule.metric, now)));
    col()
        .gap(px(8.0))
        .child(chart)
        .child(row().gap(px(8.0)).child(Chip::status("state", state, cx)).child(says))
}

pub fn draw(
    app: &Metrics,
    form: &RuleForm,
    hand: &Hand,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let rule = &form.draft;
    let metric = metric_of(rule.metric);
    let title = match &form.editing {
        Some(name) => format!("Edit {name}"),
        None => "New alert rule".into(),
    };
    let act = if form.editing.is_some() { "Save" } else { "Add" };
    let nameless = rule.name.trim().is_empty();
    let why = nameless.then(|| SharedString::from("A rule needs a name."));

    let reads = SelectField::new("metric", "Metric", options(MetricId::ALL))
        .value(SharedString::from(rule.metric.word()))
        .on_change(hand.hear(|app, word: &SharedString, _, _| {
            let Some(metric) = MetricId::named(word) else { return };
            app.draft_rule(|draft| {
                draft.metric = metric;
                draft.aggregation = aggregation_for(metric, draft.aggregation);
            });
        }));
    let across = segments(
        "Across series",
        metric.aggregations,
        rule.aggregation,
        hand,
        |app, aggregation, _, _| {
            app.draft_rule(|draft| draft.aggregation = aggregation);
        },
    );
    let service = filtered(&rule.filter, Label::Service);
    let hosts = HOSTS
        .iter()
        .filter(|host| service == ALL || service == host.service)
        .map(|host| host.id);
    let hosts = SelectField::new("host", "Host", any_or("Any host", hosts))
        .value(filtered(&rule.filter, Label::Host))
        .on_change(hand.hear(|app, host: &SharedString, _, _| {
            app.draft_rule(|draft| hold(&mut draft.filter, Label::Host, host));
        }));
    let services = SelectField::new("service", "Service", any_or("Any service", SERVICES))
        .value(service)
        .on_change(hand.hear(|app, service: &SharedString, _, _| {
            app.draft_rule(|draft| {
                hold(&mut draft.filter, Label::Service, service);
                hold(&mut draft.filter, Label::Host, ALL);
            });
        }));
    let condition = segments(
        "Fires when the value is",
        Condition::ALL,
        rule.condition,
        hand,
        |app, condition, _, _| app.draft_rule(|draft| draft.condition = condition),
    );
    let threshold = NumberField::new("threshold", "Threshold")
        .suffix(metric.unit.trim())
        .value(rule.threshold)
        .on_change(hand.hear(|app, value: &Option<f64>, _, _| {
            app.draft_rule(|draft| draft.threshold = value.unwrap_or(0.0));
        }));
    let holds = Segmented::new("for", "For", HOLDS.map(|(value, label)| Segment::new(value, label)))
        .value(SharedString::from(rule.for_seconds.to_string()))
        .on_change(hand.hear(|app, seconds: &SharedString, _, _| {
            app.draft_rule(|draft| draft.for_seconds = seconds.parse().unwrap_or(0.0));
        }));
    let severity = segments("Severity", Severity::ALL, rule.severity, hand, |app, severity, _, _| {
        app.draft_rule(|draft| draft.severity = severity);
    });
    let enabled = SwitchField::new("enabled", "Evaluate this rule")
        .checked(rule.enabled)
        .on_change(hand.hear(|app, on: &bool, _, _| app.draft_rule(|draft| draft.enabled = *on)));

    let field = |label: &'static str, control: Segmented| ControlField::new(label, label, control.fill());
    let pair = |id: &'static str| Columns::fitting(id, 2, px(192.0)).fields();
    let form = col()
        .gap(px(16.0))
        .child(TextField::new(&form.name, "Name"))
        .child(pair("reads").child(reads).child(field("Across series", across)))
        .child(pair("where").child(services).child(hosts))
        .child(
            pair("when")
                .child(field("Fires when the value is", condition))
                .child(threshold),
        )
        .child(field("For", holds).description("How long the value must stay over before the rule fires."))
        .child(pair("how").child(field("Severity", severity)).child(enabled))
        .child(preview(app, rule, window, cx));
    Dialog::new("rule", title)
        .width(DialogWidth::Lg)
        .description(
            "A rule fires when its value crosses the threshold for as long as it says, and resolves once it is back.",
        )
        .confirm(DialogConfirm::new(act, hand.press(Metrics::keep_rule)).reason(why))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.over = None))
        .child(form)
}
