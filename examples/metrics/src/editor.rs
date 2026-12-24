//! Editing one panel, or making a new one: its options beside a live preview that moves with the
//! source, saved back to the dashboard.

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, Columns, ConfirmDialog, ControlField, ControlSize, DialogClose, EditPreview, Fielded, FormBar, IconButton,
    InputEvent, InputState, NumberField, PageHeader, PageState, Section, Segment, Segmented, Select, SelectField,
    SelectOption, SwitchField, TextExt, TextField, TextRole, Toolbar, Typed, col, icons, row, scroll_area, tokens,
};
use sokkel_gpui_charts::PanelSpan;
use tidevann_shared::Demo as _;

use crate::app::{Hand, Metrics, say};
use crate::choice::{Choice, options, segments};
use crate::controls::time_controls;
use crate::model::{COLORS, Dashboard, Panel, PanelFill, PanelKind, Threshold, TileColor};
use crate::panels;
use crate::query::{Range, Reduce, bounds, span_of};
use crate::rule_form::{aggregation_for, any_or, filtered, hold};
use crate::source::{Label, MetricId, PROJECTS, SERVICES, labels_of, metric_of};

const AUTO: &str = "auto";

/// The units offered beside the metric's own.
const UNITS: [(&str, &str); 6] = [
    ("", "None"),
    ("%", "Percent (%)"),
    (" ms", "Milliseconds (ms)"),
    (" s", "Seconds (s)"),
    (" req/s", "Requests per second"),
    (" GB", "Gigabytes (GB)"),
];

/// The panel being edited, as it is filled in.
pub struct Editor {
    /// The id of the one on the dashboard; none for a new one.
    panel: Option<String>,
    draft: Panel,
    title: Entity<InputState>,
}

impl Editor {
    /// Whether leaving would lose something: a new panel, or a change to one.
    pub fn unsaved(&self, app: &Metrics) -> bool {
        match &self.panel {
            None => true,
            Some(id) => {
                let kept = app.board().and_then(|board| board.panel(id));
                kept.is_some_and(|kept| *kept != self.draft)
            }
        }
    }
}

impl Metrics {
    /// Sets the editor up for the panel the address names, or puts it away on another page.
    pub fn open_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.editing().map(|panel| panel.map(str::to_owned));
        let Some(panel) = wanted else {
            self.editor = None;
            return;
        };
        if self.editor.as_ref().is_some_and(|editor| editor.panel == panel) {
            return;
        }
        let draft = match &panel {
            Some(id) => self.board().and_then(|board| board.panel(id)).cloned(),
            None => Some(Panel::fresh()),
        };
        self.editor = draft.map(|draft| {
            let title = cx.new(|cx| InputState::new(window, cx).default_value(draft.title.clone()));
            cx.subscribe(&title, |app, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let title = input.read(cx).value().to_string();
                    app.set(|draft| draft.title = title);
                    cx.notify();
                }
            })
            .detach();
            Editor { panel, draft, title }
        });
    }

    fn set(&mut self, change: impl FnOnce(&mut Panel)) {
        if let Some(editor) = &mut self.editor {
            change(&mut editor.draft);
        }
    }

    fn save_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let mut panel = editor.draft.clone();
        panel.title = panel.title.trim().to_owned();
        if panel.title.is_empty() || !editor.unsaved(self) {
            return;
        }
        if editor.panel.is_none() {
            panel.id = self.next_panel_id();
        }
        let (id, title) = (panel.id.clone(), panel.title.clone());
        let Some(board) = self.board_mut() else { return };
        match board.panels.iter_mut().find(|one| one.id == id) {
            Some(was) => *was = panel,
            None => board.panels.push(panel),
        }
        let to = format!("d/{}?focus={id}", board.id);
        say(format!("{title} saved to {}", board.title), window, cx);
        self.editor = None;
        self.go(&to);
    }
}

/// The question before the changes to a panel are left behind.
pub fn leaving(hand: &Hand, cx: &App) -> ConfirmDialog {
    ConfirmDialog::leaving("leaving", hand.press(|app, window, _| app.leave(window)), cx)
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.stay()))
}

/// What the preview reads, in a sentence: the metric, how its series combine, the range and its
/// steps.
fn reads_line(panel: &Panel, range: &Range, at: f64) -> String {
    if panel.kind == PanelKind::Logs {
        return "The newest lines the hosts wrote in the range, under the variables and the panel\u{2019}s filter."
            .into();
    }
    let span = span_of(range, at, 150.0);
    let covers = match range {
        Range::Last(preset) => preset.word().to_lowercase(),
        Range::Between { .. } => {
            let (from, to) = bounds(range, at);
            format!("{} minutes", ((to - from) / 60.0).round())
        }
    };
    let one = matches!(panel.kind, PanelKind::Stat | PanelKind::Gauge);
    let by = panel
        .group_by
        .filter(|_| !one)
        .map_or(String::new(), |label| format!(" by {}", label.word()));
    // a name in capitals, such as CPU, keeps them
    let name = panel.metric.word();
    let name = if name.chars().nth(1).is_some_and(char::is_lowercase) {
        name.to_lowercase()
    } else {
        name.to_owned()
    };
    format!(
        "Reads {name}, {}{by}, over the {covers} in {} steps of {}s.",
        panel.aggregation.word().to_lowercase(),
        span.times.len(),
        span.step
    )
}

fn capital(word: &str) -> String {
    let (first, rest) = word.split_at(1);
    format!("{}{rest}", first.to_uppercase())
}

fn field(label: &'static str, control: Segmented) -> ControlField {
    ControlField::new(label, label, control.fill())
}

fn panel_section(editor: &Editor, hand: &Hand) -> Section {
    let draft = &editor.draft;
    let missing = draft.title.trim().is_empty().then_some("A panel needs a title.");
    let kind = segments("Visualization", PanelKind::ALL, draft.kind, hand, |app, kind, _, _| {
        app.set(|draft| draft.kind = kind);
    });
    let span = segments(
        "Width",
        <PanelSpan as Choice>::ALL,
        draft.span,
        hand,
        |app, span, _, _| {
            app.set(|draft| draft.span = span);
        },
    );
    Section::new("panel", "Panel").child(
        col()
            .gap(px(16.0))
            .child(TextField::new(&editor.title, "Title").error(missing))
            .child(field("Visualization", kind))
            .child(
                field("Width", span)
                    .description("Of the dashboard\u{2019}s width on a wide screen; panels stack on a phone."),
            ),
    )
}

fn query_section(draft: &Panel, hand: &Hand) -> Section {
    let logs = draft.kind == PanelKind::Logs;
    let one = matches!(draft.kind, PanelKind::Stat | PanelKind::Gauge);
    let metric = metric_of(draft.metric);
    let reads = SelectField::new("metric", "Metric", options(MetricId::ALL))
        .help(metric.description)
        .value(SharedString::from(draft.metric.word()))
        .on_change(hand.hear(|app, word: &SharedString, _, _| {
            let Some(metric) = MetricId::named(word) else { return };
            app.set(|draft| {
                draft.metric = metric;
                draft.aggregation = aggregation_for(metric, draft.aggregation);
                draft.group_by = draft.group_by.filter(|label| labels_of(metric).contains(label));
            });
        }));
    let aggregation = segments(
        "Aggregation",
        metric.aggregations,
        draft.aggregation,
        hand,
        |app, aggregation, _, _| app.set(|draft| draft.aggregation = aggregation),
    );
    let groups = std::iter::once(Segment::new("none", "None")).chain(
        labels_of(draft.metric)
            .into_iter()
            .map(|label| Segment::new(label.word(), capital(label.word()))),
    );
    let group = Segmented::new("group", "Group by", groups)
        .value(SharedString::from(draft.group_by.map_or("none", Label::word)))
        .on_change(hand.hear(|app, word: &SharedString, _, _| {
            app.set(|draft| draft.group_by = Label::named(word));
        }));
    let reduce = segments("Value", Reduce::ALL, draft.reduce, hand, |app, reduce, _, _| {
        app.set(|draft| draft.reduce = reduce);
    });
    let only = |id: &'static str, label: Label, name: &'static str, all: Vec<SelectOption>| {
        SelectField::new(id, name, all)
            .value(filtered(&draft.filter, label))
            .on_change(hand.hear(move |app, value: &SharedString, _, _| {
                app.set(|draft| hold(&mut draft.filter, label, value));
            }))
    };
    let service = only("service", Label::Service, "Service", any_or("Any service", SERVICES));
    let project = only("project", Label::Project, "Project", any_or("Any project", PROJECTS));
    Section::new("query", "Query").child(
        col()
            .gap(px(16.0))
            .when(!logs, |query| {
                query.child(reads).child(
                    field("Aggregation", aggregation).description("How the series in a group combine at each step."),
                )
            })
            .when(!logs && !one, |query| {
                query.child(field("Group by", group).description("One series for each, or one for all."))
            })
            .when(one || draft.kind == PanelKind::BarGauge, |query| {
                query.child(field("Value", reduce).description("How each series over the range reads as one value."))
            })
            .child(
                Columns::fitting("only", 2, px(160.0))
                    .fields()
                    .child(service)
                    .child(project),
            ),
    )
}

fn display_section(draft: &Panel, hand: &Hand, window: &Window, cx: &App) -> Section {
    use PanelKind::{Bar, BarGauge, Gauge, Stat, TimeSeries};
    let t = tokens(window, cx);
    let kind = draft.kind;
    let suffix = draft.unit.as_deref().unwrap_or(metric_of(draft.metric).unit).trim();
    let units = std::iter::once((AUTO, "The metric\u{2019}s own"))
        .chain(UNITS)
        .map(|(value, label)| SelectOption::new(value, label));
    let unit = SelectField::new("unit", "Unit", units)
        .value(SharedString::from(draft.unit.clone().unwrap_or(AUTO.into())))
        .on_change(hand.hear(|app, unit: &SharedString, _, _| {
            app.set(|draft| draft.unit = (unit != AUTO).then(|| unit.to_string()));
        }));
    let decimals = std::iter::once(Segment::new(AUTO, "Auto")).chain((0..4).map(|n: usize| n.to_string().into()));
    let decimals = Segmented::new("decimals", "Decimals", decimals)
        .value(SharedString::from(
            draft.decimals.map_or(AUTO.to_owned(), |n| n.to_string()),
        ))
        .on_change(hand.hear(|app, decimals: &SharedString, _, _| {
            app.set(|draft| draft.decimals = decimals.parse().ok());
        }));
    let fill = segments("Fill", PanelFill::ALL, draft.fill, hand, |app, fill, _, _| {
        app.set(|draft| draft.fill = fill);
    });
    let stacked = SwitchField::new("stacked", "Stack the series")
        .checked(draft.stacked)
        .on_change(hand.hear(|app, on: &bool, _, _| app.set(|draft| draft.stacked = *on)));
    let tile = segments(
        "Threshold color on",
        TileColor::ALL,
        draft.tile_color,
        hand,
        |app, on, _, _| app.set(|draft| draft.tile_color = on),
    );
    let end = |id: &'static str, label: &'static str, now: f64, put: fn(&mut Panel, Option<f64>)| {
        NumberField::new(id, label)
            .suffix(suffix.to_owned())
            .value(now)
            .on_change(hand.hear(move |app, value: &Option<f64>, _, _| app.set(|draft| put(draft, *value))))
    };
    let colors = COLORS.map(|(token, label)| Segment::dot_alone(token, t.color(token), label));
    let color = Segmented::new("color", "Color", colors)
        .value(SharedString::from(draft.color.clone()))
        .on_change(hand.hear(|app, color: &SharedString, _, _| {
            app.set(|draft| draft.color = color.to_string());
        }));
    let grouped = draft.group_by.is_some() && !matches!(kind, Stat | Gauge | BarGauge);
    let says = if grouped {
        "Grouped series take the theme\u{2019}s colors in turn; this one draws a single series."
    } else {
        "The series, the tile or the dial where no threshold colors it."
    };
    Section::new("display", "Display").child(
        col()
            .gap(px(16.0))
            .child(unit)
            .child(field("Decimals", decimals))
            .when(kind == TimeSeries, |display| display.child(field("Fill", fill)))
            .when(matches!(kind, TimeSeries | Bar), |display| display.child(stacked))
            .when(kind == Stat, |display| display.child(field("Threshold color on", tile)))
            .when(matches!(kind, Gauge | BarGauge), |display| {
                let ends = Columns::fitting("ends", 2, px(128.0)).fields();
                display.child(
                    ends.child(end("min", "Min", draft.min, |draft, value| {
                        draft.min = value.unwrap_or(0.0);
                    }))
                    .child(end("max", "Max", draft.max, |draft, value| {
                        draft.max = value.unwrap_or(100.0);
                    })),
                )
            })
            .child(ControlField::new("color", "Color", color).description(says)),
    )
}

/// The base color for everything below the first step, then each step from its value up.
fn thresholds_section(draft: &Panel, hand: &Hand, window: &Window, cx: &App) -> Section {
    let t = tokens(window, cx);
    let suffix = draft.unit.as_deref().unwrap_or(metric_of(draft.metric).unit).trim();
    let rows = draft.thresholds.iter().enumerate().map(|(at, step)| {
        let colors = COLORS.map(|(token, label)| SelectOption::new(token, label).dot(t.color(token)));
        let color = Select::new(("color", at), format!("Color of step {}", at + 1), colors)
            .width(px(144.0))
            .value(SharedString::from(step.color.clone()))
            .on_change(hand.hear(move |app, color: &SharedString, _, _| {
                app.set(|draft| draft.thresholds[at].color = color.to_string());
            }));
        let from = if at == 0 {
            div()
                .text_role(&t, TextRole::Body)
                .text_color(t.color("muted-foreground"))
                .child("Base, below every step")
                .into_any_element()
        } else {
            NumberField::new(("from", at), format!("From, step {}", at + 1))
                .hide_label()
                .suffix(suffix.to_owned())
                .value(step.from.unwrap_or(0.0))
                .on_change(hand.hear(move |app, value: &Option<f64>, _, _| {
                    app.set(|draft| draft.thresholds[at].from = Some(value.unwrap_or(0.0)));
                }))
                .into_any_element()
        };
        let label = if at == 0 {
            "Remove every step".to_owned()
        } else {
            format!("Remove step {}", at + 1)
        };
        let remove = IconButton::new(("remove", at), icons::TRASH_2, label)
            .size(ControlSize::Sm)
            .on_click(hand.press(move |app, _, _| {
                app.set(|draft| {
                    if at == 0 {
                        draft.thresholds.clear();
                    } else {
                        draft.thresholds.remove(at);
                    }
                });
            }));
        row()
            .w_full()
            .gap(px(8.0))
            .child(color)
            .child(div().flex_1().min_w_0().child(from))
            .child(remove)
    });
    let add = if draft.thresholds.is_empty() {
        "Add thresholds"
    } else {
        "Add step"
    };
    let add = Button::new("add-step", add)
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::PLUS)
        .on_click(hand.press(|app, _, _| {
            app.set(|draft| match draft.thresholds.last().map(|last| last.from) {
                None => draft.thresholds = vec![Threshold::base("good"), Threshold::step(80.0, "critical")],
                Some(last) => draft
                    .thresholds
                    .push(Threshold::step(last.unwrap_or(0.0) + 10.0, "critical")),
            });
        }));
    let says = match draft.kind {
        PanelKind::TimeSeries => "Drawn as dashed lines across the chart.",
        PanelKind::Heatmap => "Their colors make the heatmap\u{2019}s scale.",
        _ => "Color the value by the step it reaches.",
    };
    Section::new("thresholds", "Thresholds")
        .description(says)
        .child(col().gap(px(8.0)).children(rows).child(div().flex().child(add)))
}

/// A half of the page that scrolls what runs past it.
fn pane(id: &'static str, content: gpui::Div, window: &mut Window, cx: &mut App) -> gpui::Div {
    scroll_area(id, window, cx, |area| area.child(content.p(px(4.0)))).size_full()
}

pub fn draw(app: &Metrics, board: &Dashboard, hand: &Hand, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let back = format!("d/{}", board.id);
    let Some(editor) = &app.editor else {
        let panel = app.editing().flatten().unwrap_or_default();
        let why = format!("{} has no panel `{panel}`. It may have been deleted.", board.title);
        let leave = hand.go(back);
        let leave = Button::new("back", format!("Back to {}", board.title))
            .outline()
            .size(ControlSize::Sm)
            .on_click(move |_, window, cx| leave(window, cx));
        return vec![
            PageState::failed("missing", why).into_any_element(),
            div().flex().child(leave).into_any_element(),
        ];
    };
    let t = tokens(window, cx);
    let draft = &editor.draft;
    let logs = draft.kind == PanelKind::Logs;
    let data = app.read(draft);
    let view = panels::View {
        hand,
        loading: app.refreshing,
        expanded: app.viewing.as_ref() == Some(&draft.id),
        menu: Vec::new(),
        preview: true,
    };
    let [range, refresh] = time_controls(app, hand);
    let times = row().flex_wrap().justify_end().gap(px(8.0)).child(range).child(refresh);
    let preview = col()
        .gap(px(12.0))
        .child(Toolbar::new("times", []).pane().end(times))
        .child(panels::draw(draft, &data, view))
        .child(
            div()
                .text_role(&t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .child(reads_line(draft, &app.range(), app.at)),
        );
    let mut sections = col()
        .gap(px(16.0))
        .child(panel_section(editor, hand))
        .child(query_section(draft, hand));
    if !logs {
        sections = sections
            .child(display_section(draft, hand, window, cx))
            .child(thresholds_section(draft, hand, window, cx));
    }
    let options = pane("options", sections, window, cx);
    let preview = pane("preview", preview, window, cx);
    let both = EditPreview::new("metrics-editor", options, preview)
        .pane()
        .edit_label("Options")
        .flush_preview();

    let (new, unsaved) = (editor.panel.is_none(), editor.unsaved(app));
    let kept = editor.panel.as_ref().and_then(|id| board.panel(id));
    let title = kept.map_or("New panel".to_owned(), |kept| format!("Edit {}", kept.title));
    let (leave, discard) = (hand.go(back.clone()), hand.go(back));
    let note = match (new, unsaved) {
        (true, _) => "A new panel, not yet on the dashboard",
        (_, true) => "Unsaved changes",
        _ => "No changes",
    };
    let why = if draft.title.trim().is_empty() {
        Some("A panel needs a title.")
    } else {
        (!unsaved).then_some("Nothing has changed yet.")
    };
    let bar = FormBar::new()
        .note(note)
        .child(
            Button::new("discard", "Discard")
                .outline()
                .size(ControlSize::Sm)
                .on_click(move |_, window, cx| discard(window, cx)),
        )
        .child(
            Button::new("save", if new { "Add to dashboard" } else { "Save" })
                .size(ControlSize::Sm)
                .reason(why.map(SharedString::from))
                .on_click(hand.press(Metrics::save_panel)),
        );
    vec![
        PageHeader::new("header", title)
            .on_back(move |_, window, cx| leave(window, cx))
            .into_any_element(),
        div().flex_1().min_h_0().child(both).into_any_element(),
        bar.into_any_element(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::Preset;

    #[test]
    fn what_a_preview_reads_is_said() {
        let at = 1_794_992_400.0;
        let quarter = Range::Last(Preset::QuarterHour);
        let mut panel = Panel::fresh();
        assert_eq!(
            reads_line(&panel, &quarter, at),
            "Reads requests, sum by service, over the last 15 minutes in 91 steps of 10s."
        );
        (panel.metric, panel.kind) = (MetricId::Cpu, PanelKind::Stat);
        let between = Range::Between {
            from: at - 600.0,
            to: at,
        };
        assert_eq!(
            reads_line(&panel, &between, at),
            "Reads CPU, sum, over the 10 minutes in 121 steps of 5s."
        );
    }
}
