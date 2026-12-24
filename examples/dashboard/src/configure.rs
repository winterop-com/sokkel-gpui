//! A widget's options: its title, empty for the one its options give it, and what its kind reads.
//! They go to the dashboard being edited, and are kept with the rest once Done is pressed.

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ControlField, Dialog, DialogClose, DialogConfirm, Fielded, InputEvent, InputState, Segment, Segmented, SelectField,
    SelectOption, SwitchField, TextField, TextareaState, col,
};

use crate::app::{Dashboards, Hand};
use crate::model::{Group, Metric, Service, Style, Widget, WidgetKind, WidgetOptions, keyed};

const NOTHING: &str = "Nothing";

pub struct ConfigureForm {
    /// The widget as it was opened, its options as set so far.
    widget: Widget,
    title: Entity<InputState>,
    text: Entity<TextareaState>,
}

impl Dashboards {
    /// Opens the options of a widget on the dashboard shown.
    pub fn configure(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.board() else { return };
        let mut widgets = self.edit.layout(&board.widgets).iter();
        let Some(widget) = widgets.find(|widget| widget.id == id).cloned() else {
            return;
        };
        let title = widget.title.clone().unwrap_or_default();
        let title = cx.new(|cx| InputState::new(window, cx).default_value(title));
        title.update(cx, |title, cx| title.focus(window, cx));
        cx.subscribe_in(&title, window, |app, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                app.apply(cx);
            }
        })
        .detach();
        let text = widget.options.text.clone();
        let text = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
        self.configuring = Some(ConfigureForm { widget, title, text });
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.configuring.take() else { return };
        cx.notify();
        let mut widget = form.widget;
        if widget.kind == WidgetKind::Note {
            widget.options.text = form.text.read(cx).value().to_string();
        }
        let title = form.title.read(cx).value().trim().to_owned();
        widget.title = (!title.is_empty() && title != widget.usual_title()).then_some(title);
        self.rearrange(|widgets| {
            let set = |one: &Widget| if one.id == widget.id { &widget } else { one }.clone();
            widgets.iter().map(set).collect()
        });
    }
}

/// Hears a control's value, and sets it in the options where it is one of them.
fn sets<T: 'static>(
    hand: &Hand,
    read: impl Fn(&str) -> Option<T> + 'static,
    put: fn(&mut WidgetOptions, T),
) -> impl Fn(&SharedString, &mut Window, &mut App) + 'static {
    hand.hear(move |app, value: &SharedString, _, _| {
        if let (Some(form), Some(value)) = (&mut app.configuring, read(value)) {
            put(&mut form.widget.options, value);
        }
    })
}

/// One of a short list, side by side.
fn choice<T: Copy + PartialEq + 'static, const N: usize>(
    label: &'static str,
    all: &'static [T; N],
    word: fn(T) -> &'static str,
    now: T,
    put: fn(&mut WidgetOptions, T),
    hand: &Hand,
) -> AnyElement {
    let segments = all.map(|one| Segment::new(word(one), word(one)));
    let control = Segmented::new(label, label, segments)
        .value(SharedString::from(word(now)))
        .on_change(sets(hand, move |value| keyed(all, word, value), put));
    ControlField::new(SharedString::from(format!("{label}-field")), label, control).into_any_element()
}

fn switch(label: &'static str, on: bool, put: fn(&mut WidgetOptions, bool), hand: &Hand) -> AnyElement {
    let turned = hand.hear(move |app, on: &bool, _, _| {
        if let Some(form) = &mut app.configuring {
            put(&mut form.widget.options, *on);
        }
    });
    SwitchField::new(label, label)
        .checked(on)
        .on_change(turned)
        .into_any_element()
}

fn metrics(but: Option<Metric>) -> impl Iterator<Item = SelectOption> {
    let metrics = Metric::ALL.into_iter().filter(move |metric| Some(*metric) != but);
    metrics.map(|metric| SelectOption::new(metric.label(), metric.label()))
}

fn metric(value: &str) -> Option<Metric> {
    keyed(&Metric::ALL, Metric::label, value)
}

const ROWS: [usize; 4] = [4, 6, 8, 10];

fn rows_word(rows: usize) -> &'static str {
    match rows {
        4 => "4",
        6 => "6",
        8 => "8",
        _ => "10",
    }
}

/// The controls of what a kind of widget reads.
fn controls(form: &ConfigureForm, hand: &Hand) -> Vec<AnyElement> {
    let options = &form.widget.options;
    let reads = |label: &'static str| {
        SelectField::new("metric", label, metrics(None))
            .value(SharedString::from(options.metric.label()))
            .on_change(sets(hand, metric, |options, metric| options.metric = metric))
            .into_any_element()
    };
    let rows = || {
        choice(
            "Rows",
            &ROWS,
            rows_word,
            options.rows,
            |options, rows| options.rows = rows,
            hand,
        )
    };
    match form.widget.kind {
        WidgetKind::Stat | WidgetKind::Gauge => vec![reads("Reads")],
        WidgetKind::Trend => {
            let nothing = SelectOption::new(NOTHING, NOTHING);
            let compare = options.beside().map_or(NOTHING, Metric::label);
            let compare = SelectField::new(
                "compare",
                "Beside it",
                [nothing].into_iter().chain(metrics(Some(options.metric))),
            )
            .value(SharedString::from(compare))
            .on_change(sets(
                hand,
                |value| Some(metric(value)),
                |options, compare| options.compare = compare,
            ));
            let style = choice(
                "Drawn as",
                &Style::ALL,
                Style::label,
                options.style,
                |options, style| options.style = style,
                hand,
            );
            vec![reads("Figure"), compare.into_any_element(), style]
        }
        WidgetKind::Bars => vec![choice(
            "Runs by",
            &Group::ALL,
            Group::label,
            options.group,
            |options, group| options.group = group,
            hand,
        )],
        WidgetKind::Runs => {
            let failed = switch(
                "Only failed runs",
                options.failed_only,
                |options, on| options.failed_only = on,
                hand,
            );
            vec![rows(), failed]
        }
        WidgetKind::Activity | WidgetKind::Upcoming => vec![rows()],
        WidgetKind::Log => vec![choice(
            "Service",
            &Service::ALL,
            Service::word,
            options.service,
            |options, service| options.service = service,
            hand,
        )],
        WidgetKind::Note => vec![
            TextField::area(&form.text, "Text")
                .hint("Markdown")
                .rows(8)
                .max_rows(16)
                .into_any_element(),
        ],
        WidgetKind::Todo => vec![switch(
            "Hide what is done",
            options.hide_done,
            |options, on| options.hide_done = on,
            hand,
        )],
        WidgetKind::Oncall => vec![switch(
            "Show who is next",
            options.show_next,
            |options, on| options.show_next = on,
            hand,
        )],
        WidgetKind::Map | WidgetKind::Uptime | WidgetKind::Projects => Vec::new(),
    }
}

pub fn draw(form: &ConfigureForm, hand: &Hand) -> Dialog {
    let usual = form.widget.usual_title();
    let title = TextField::new(&form.title, "Title")
        .placeholder(usual.clone())
        .fallback(format!("Empty, it is called {usual}"));
    Dialog::new(
        "configure",
        format!("Configure {}", form.widget.kind.label().to_lowercase()),
    )
    .confirm(DialogConfirm::new("Apply", hand.press(|app, _, cx| app.apply(cx))))
    .on_close(hand.hear(|app, _: &DialogClose, _, _| app.configuring = None))
    .child(col().gap(px(16.0)).child(title).children(controls(form, hand)))
}
