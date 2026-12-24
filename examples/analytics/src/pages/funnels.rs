//! The funnels people saved, and one built from steps, its preview drawn as the steps change.

use std::rc::Rc;

use gpui::{AnyElement, Context, Entity, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    AsideWidth, Button, Cell, Column, ControlField, ControlSize, Fielded, IconButton, InputState, PageHeader, Section,
    Select, SelectOption, Split, Table, TextField, Toast, ToastKind, col, icons, now,
};
use sokkel_gpui_charts::{ChartKind, ChartPanel, DashboardGrid, DashboardPanel, PanelLegend, PanelSpan};
use tidevann_shared::{Demo as _, Frame};

use super::{Chosen, saved_list};
use crate::app::{Analytics, Hand, ME};
use crate::days::{counted, day_of, short_day};
use crate::dialogs::Asked;
use crate::metrics::Stage;
use crate::model::{Funnel, STEPS, Step};
use crate::order;
use crate::panels::{save, stages_chart};
use crate::parts::view_bar;
use crate::reads::Reads;

/// How long after signing up a team may take to come through, in days.
const WINDOWS: [i64; 6] = [7, 14, 30, 60, 90, 365];

fn within(days: i64) -> String {
    if days == 365 {
        "A year".to_owned()
    } else {
        format!("{days} days")
    }
}

/// A funnel as it is built: of the one saved under this id, or a new one.
pub struct FunnelDraft {
    of: Option<String>,
    name: Entity<InputState>,
    steps: Vec<Step>,
    window: i64,
}

impl FunnelDraft {
    fn new(of: Option<&Funnel>, window: &mut Window, cx: &mut Context<Analytics>) -> Self {
        let name = Frame::input(window, cx);
        name.update(cx, |input, cx| {
            input.set_value(of.map_or("", |of| &of.name).to_owned(), window, cx);
        });
        Self {
            of: of.map(|of| of.id.clone()),
            name,
            steps: of.map_or_else(|| vec![Step::SignedUp, Step::Project], |of| of.steps.clone()),
            window: of.map_or(30, |of| of.window),
        }
    }
}

pub fn draw(
    app: &mut Analytics,
    reads: &Rc<Reads>,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Analytics>,
) -> [AnyElement; 3] {
    let chosen = Chosen::of(app.second(), app.funnels.rows());
    let new = hand.go("funnels/new");
    let header = PageHeader::new("header", "Funnels")
        .description("How far teams get, step by step, from the day they sign up.")
        .action(
            Button::new("new", "New")
                .icon(icons::PLUS)
                .on_click(move |_, window, cx| new(window, cx)),
        );
    let rows = app.funnels.rows().iter();
    let rows = rows.map(|one| (one.id.clone(), one.name.clone(), counted(one.steps.len(), "step")));
    let open = chosen.saved().map(|one| one.id.as_str());
    let list = saved_list("funnels", "Funnel", "Steps", "No funnel saved yet.", rows, open, hand);
    let page = if let Chosen::Missing(id) = &chosen {
        let why = format!("No saved funnel has the id {id}. It may have been deleted.");
        Section::new("missing", "No such funnel")
            .description(why)
            .into_any_element()
    } else {
        let saved = chosen.saved();
        let kept = app
            .funnel
            .take()
            .filter(|draft| draft.of.as_ref() == saved.map(|one| &one.id));
        let draft = kept.unwrap_or_else(|| FunnelDraft::new(saved, window, cx));
        let builder = builder(&draft, saved, reads, hand, cx);
        app.funnel = Some(draft);
        builder
    };
    [
        header.into_any_element(),
        view_bar(reads, hand).into_any_element(),
        Split::new("funnels", page, list)
            .at_start()
            .width(AsideWidth::Sm)
            .into_any_element(),
    ]
}

/// A funnel's name, steps and window, and its preview over the range and the segment.
fn builder(
    draft: &FunnelDraft,
    saved: Option<&Funnel>,
    reads: &Rc<Reads>,
    hand: &Hand,
    cx: &mut Context<Analytics>,
) -> AnyElement {
    let name = draft.name.read(cx).value().trim().to_owned();
    let stages = reads
        .draft
        .read((draft.steps.clone(), draft.window), |(steps, within)| {
            let (figures, segment) = (reads.figures(), reads.view.segment);
            let of = |span: &crate::view::Span| figures.funnel(segment, span.from, span.to, steps, *within);
            let before = if reads.view.compare {
                of(&reads.previous)
            } else {
                Vec::new()
            };
            Rc::new([of(&reads.span), before])
        });
    let unchanged = saved.is_some_and(|one| one.name == name && one.window == draft.window && one.steps == draft.steps);
    let why = if name.is_empty() {
        Some("A funnel needs a name.")
    } else if draft.steps.len() < 2 {
        Some("A funnel needs two steps or more.")
    } else {
        unchanged.then_some("Nothing has changed since it was saved.")
    };
    let keep = Button::new("save", "Save")
        .size(ControlSize::Sm)
        .icon(icons::SAVE)
        .reason(why.map(SharedString::from))
        .on_click(hand.press(Analytics::save_funnel));
    let (title, says) = match saved {
        None => ("New funnel".to_owned(), "Not saved yet.".to_owned()),
        Some(one) => {
            let day = short_day(day_of(one.updated, &reads.world.zone));
            (one.name.clone(), format!("Saved by {}, {day}.", one.by.name()))
        }
    };
    let section = Section::new("builder", title).description(says);
    let section = match saved {
        Some(one) => {
            let id = one.id.clone();
            let delete = IconButton::new("delete", icons::TRASH_2, "Delete funnel")
                .size(ControlSize::Sm)
                .on_click(hand.press(move |app, _, _| app.asked = Some(Asked::DeleteFunnel(id.clone()))));
            section.action(delete)
        }
        None => section,
    };

    let steps = draft.steps.iter().enumerate().map(|(at, step)| {
        let reached = stages[0].get(at).map_or(0, |stage| stage.count);
        (step.name(), locale_number(reached as f64))
    });
    let moves = hand.clone();
    let steps = order::list(
        "Step",
        Some("Reached"),
        steps,
        "No steps yet. Add the first below.",
        move |change, window, cx| moves.act(move |app, window, cx| app.reorder_steps(change, window, cx))(window, cx),
    );
    let left = STEPS.into_iter().filter(|step| !draft.steps.contains(step));
    let add = order::add(
        "Add step",
        left.map(|step| (step, step.name())),
        |app, step| {
            if let Some(draft) = &mut app.funnel {
                // nobody signs up before they visit
                let at = if step == Step::Visited { 0 } else { draft.steps.len() };
                draft.steps.insert(at, step);
            }
        },
        hand,
    );
    let steps = col().w_full().gap(px(8.0)).child(steps).child(add);
    let windows = WINDOWS.map(|days| SelectOption::new(days.to_string(), within(days)));
    let window = Select::new("within", "Within", windows)
        .value(SharedString::from(draft.window.to_string()))
        .on_change(hand.hear(|app, days: &SharedString, _, _| {
            if let (Some(draft), Ok(days)) = (&mut app.funnel, days.parse()) {
                draft.window = days;
            }
        }));
    let form = col()
        .gap(px(16.0))
        .child(TextField::new(&draft.name, "Name").placeholder("Sign-up to paid"))
        .child(
            ControlField::new("steps", "Steps", steps)
                .description("Each step counts the teams that took it after the step before."),
        )
        .child(
            ControlField::new("window", "Within", div().w(px(112.0)).child(window))
                .description("How long after signing up a team has to take every step."),
        );

    let file = match name.as_str() {
        "" => "funnel".to_owned(),
        name => name.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-"),
    };
    let named = stages[0].iter().map(|stage| (stage.name, stage.count));
    let preview = ChartPanel::new("preview", "Preview", ChartKind::Funnel, stages_chart(named))
        .subtitle(format!("teams that signed up, {}", reads.view.range.said()))
        .legend(PanelLegend::None)
        .height(px(256.0))
        .empty(draft.steps.is_empty())
        .on_export(save(file));
    let through = DashboardPanel::new("through", "Steps").flush();
    let through = match stages[0].last() {
        None => through.empty(true),
        Some(last) => through
            .subtitle(format!(
                "{:.1}% made it through, within {}",
                last.of_first,
                within(draft.window).to_lowercase()
            ))
            .child(table(&stages, reads.view.compare)),
    };
    let grid = DashboardGrid::new("figures")
        .panel(PanelSpan::Full, preview)
        .panel(PanelSpan::Full, through);
    col()
        .w_full()
        .gap(px(24.0))
        .child(section.action(keep).child(form))
        .child(grid)
        .into_any_element()
}

/// Each step's figures, beside those of the period before.
fn table(stages: &Rc<[Vec<Stage>; 2]>, compare: bool) -> Table<Stage> {
    let share = |value: f64| format!("{value:.1}%");
    let before = compare.then(|| {
        let stages = stages.clone();
        Column::new("before", "Period before", move |stage: &Stage| {
            let then = stages[1].iter().find(|one| one.step == stage.step);
            Cell::text(then.map_or_else(|| "-".to_owned(), |then| share(then.of_first))).muted()
        })
        .width(px(128.0))
        .end()
    });
    let columns = [
        Column::new("stage", "Step", |stage: &Stage| stage.name).share(px(160.0), 1.0),
        Column::new("count", "Reached", |stage: &Stage| locale_number(stage.count as f64))
            .width(px(96.0))
            .end(),
        Column::new("previous", "Of the step before", move |stage: &Stage| {
            share(stage.of_previous)
        })
        .width(px(144.0))
        .end(),
        Column::new("first", "Of the first", move |stage: &Stage| share(stage.of_first))
            .width(px(112.0))
            .end(),
    ];
    let columns: Vec<_> = columns.into_iter().chain(before).collect();
    Table::new(
        "stages",
        "Steps",
        stages[0].clone(),
        |stage: &Stage| stage.name.into(),
        columns,
    )
    .list()
    .unframed()
}

impl Analytics {
    /// Puts the steps in another order, unless a team would visit after it signed up.
    fn reorder_steps(&mut self, change: order::Reorder, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.funnel else { return };
        let steps = change.apply(&draft.steps);
        if let (order::Reorder::Move { from, .. }, Some(1..)) =
            (change, steps.iter().position(|step| *step == Step::Visited))
        {
            Toast::new(format!("{} stays where it was", draft.steps[from].name()))
                .kind(ToastKind::Warning)
                .description("Visiting the site comes first.")
                .show(window, cx);
            return;
        }
        draft.steps = steps;
    }

    fn save_funnel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.funnel else { return };
        let (of, at) = (draft.of.clone(), now(cx));
        let fields = |id: String| Funnel {
            id,
            name: draft.name.read(cx).value().trim().to_owned(),
            steps: draft.steps.clone(),
            window: draft.window,
            by: ME,
            updated: at,
        };
        let kept = match &of {
            Some(id) => {
                let row = fields(id.clone());
                self.funnels.upsert(row)
            }
            None => self.funnels.create(fields),
        };
        let Ok(kept) = kept else { return };
        if of.is_none() {
            self.go(&format!("funnels/{}", kept.id));
        }
        Toast::new(format!("{} saved", kept.name))
            .kind(ToastKind::Success)
            .description(counted(kept.steps.len(), "step"))
            .show(window, cx);
    }
}
