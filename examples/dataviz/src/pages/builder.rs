//! Building a chart: its dataset, view and columns beside a live preview that follows every change,
//! with views suggested for the columns picked, then saved, shared and downloaded.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, Button, Columns, ControlField, ControlSize, EditPreview, Fielded as _, FormBar, InputEvent, InputState,
    ItemCard, Menu, MenuItem, PageHeader, PageState, PaletteCommand, PaletteGroup, Section, Segment, Segmented,
    SelectField, SelectOption, SwitchField, TextExt as _, TextField, TextRole, Toast, ToastKind, col, icons, now,
    scroll_area, tokens,
};

use crate::app::{Hand, Visualizer, say};
use crate::chart_view::{ChartView, Drawing, Paper, reads_line};
use crate::files::{save_picture, save_table};
use crate::model::{
    Aggregate, Choice, Column, ColumnType, Dataset, DateBin, Field, LIMITS, PALETTES, SavedChart, SortOrder, Span,
    ViewKind, ViewSpec, palette_of,
};
use crate::pages::Page;
use crate::pages::charts::media;
use crate::pick::{hears, palette_option, palette_options, segments};
use crate::shape::{Suggestion, starting_spec, suggest};

/// Which columns a slot takes: names, numbers, dates, regions, or any column a chart can run along.
#[derive(Clone, Copy)]
enum Takes {
    Category,
    Number,
    Date,
    Region,
    Along,
}

impl Takes {
    fn fits(self, column: &Column) -> bool {
        use ColumnType::{Date, Number, Region, Text};
        match self {
            Self::Category => matches!(column.kind, Text | Region),
            Self::Number => column.kind == Number,
            Self::Date => column.kind == Date,
            Self::Region => column.kind == Region,
            Self::Along => true,
        }
    }

    /// Said where the dataset has no such column.
    fn none(self) -> &'static str {
        match self {
            Self::Category => "No category columns",
            Self::Number => "No number columns",
            Self::Date => "No date columns",
            Self::Region => "No region columns",
            Self::Along => "No columns",
        }
    }
}

struct Slot {
    field: Field,
    label: &'static str,
    takes: Takes,
    /// What it does, where it may be left out.
    optional: Option<&'static str>,
}

const fn needs(field: Field, label: &'static str, takes: Takes) -> Slot {
    Slot {
        field,
        label,
        takes,
        optional: None,
    }
}

const fn may(field: Field, label: &'static str, takes: Takes, does: &'static str) -> Slot {
    Slot {
        field,
        label,
        takes,
        optional: Some(does),
    }
}

/// The columns a view reads, in the words it reads them by.
fn slots(view: ViewKind) -> Vec<Slot> {
    use Field::{Color, Series, Size, X, Y};
    use Takes::{Along, Category, Date, Number, Region};
    let axes = |series| {
        vec![
            needs(X, "X axis", Along),
            needs(Y, "Y axis", Number),
            may(Series, "Series", Category, series),
        ]
    };
    match view {
        ViewKind::Bar => axes("A bar of its own for each, in its own color."),
        ViewKind::Line => axes("A line of its own for each."),
        ViewKind::Area => axes("An area of its own for each."),
        ViewKind::Scatter => vec![
            needs(X, "X axis", Number),
            needs(Y, "Y axis", Number),
            may(Color, "Color", Category, "Points colored by their name."),
            may(Size, "Size", Number, "Points as large as this figure."),
        ],
        ViewKind::Pie => vec![needs(X, "Slices", Category), needs(Y, "Value", Number)],
        ViewKind::Heatmap => vec![
            needs(X, "Across", Along),
            needs(Series, "Down", Category),
            needs(Y, "Color by", Number),
        ],
        ViewKind::Map => vec![needs(X, "Region", Region), needs(Y, "Color by", Number)],
        ViewKind::Table => vec![
            needs(X, "Rows", Along),
            may(Series, "Columns", Category, "A column of figures for each."),
            needs(Y, "Value", Number),
        ],
        ViewKind::Stat => vec![
            needs(Y, "Value", Number),
            may(
                X,
                "Trend over",
                Date,
                "Draws the figure\u{2019}s course and its change on the last step.",
            ),
        ],
    }
}

/// The view switched, keeping the columns that still fit it and picking ones that do where they do
/// not.
fn fit_view(dataset: &Dataset, spec: &ViewSpec, view: ViewKind) -> ViewSpec {
    let mut next = ViewSpec { view, ..spec.clone() };
    let slots = slots(view);
    for slot in &slots {
        let held = dataset.column(spec.field(slot.field));
        if held.is_some_and(|column| slot.takes.fits(column)) {
            continue;
        }
        let picked = if slot.optional.is_some() {
            None
        } else {
            let used = |id: &str| slots.iter().any(|one| next.field(one.field) == Some(id));
            let fitting = || dataset.columns.iter().filter(|column| slot.takes.fits(column));
            fitting().find(|column| !used(&column.id)).or_else(|| fitting().next())
        };
        next.set_field(slot.field, picked.map(|column| column.id.clone()));
    }
    if view == ViewKind::Scatter && next.x == next.y {
        let numbers: Vec<&Column> = dataset
            .columns
            .iter()
            .filter(|column| column.kind == ColumnType::Number)
            .collect();
        if numbers.len() > 1 {
            let other = numbers.iter().find(|column| Some(&column.id) != next.x.as_ref());
            next.y = other.map(|column| column.id.clone());
        }
    }
    if view == ViewKind::Pie && next.limit == 0 {
        next.limit = 10;
    }
    next
}

/// The draft being built: what it is called, the dataset it reads and how it draws it.
pub struct Builder {
    /// The saved chart being changed; none for a new one.
    chart: Option<String>,
    name: Entity<InputState>,
    /// The dataset's id and the view; none where there is no dataset to chart.
    draft: Option<(String, ViewSpec)>,
    paper: Paper,
    suggested: RefCell<Option<Suggested>>,
}

struct Suggested {
    dataset: (String, Vec<Column>),
    spec: ViewSpec,
    views: Rc<Vec<Suggestion>>,
}

impl Builder {
    fn named(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_owned()
    }

    /// Its name, or what stands for one.
    fn title(&self, cx: &App) -> String {
        match self.named(cx) {
            name if name.is_empty() => "Untitled chart".to_owned(),
            name => name,
        }
    }

    fn unsaved(&self, app: &Visualizer, cx: &App) -> bool {
        let Some((dataset, spec)) = &self.draft else {
            return false;
        };
        let Some(id) = &self.chart else { return true };
        app.charts.get(id).is_some_and(|kept| {
            (kept.dataset_id.as_str(), &kept.spec, kept.name.trim()) != (dataset, spec, &self.named(cx))
        })
    }

    fn why_not(&self, app: &Visualizer, cx: &App) -> Option<&'static str> {
        if self.draft.is_none() {
            return Some("There is no dataset to chart.");
        }
        if self.named(cx).is_empty() {
            return Some("A chart needs a name.");
        }
        (!self.unsaved(app, cx)).then_some("Nothing has changed yet.")
    }

    /// The views suggested for the columns picked, each fitted, so that one picked never leaves a
    /// column it needs empty.
    fn suggested(&self, dataset: &Dataset, spec: &ViewSpec) -> Rc<Vec<Suggestion>> {
        let mut kept = self.suggested.borrow_mut();
        let same =
            |was: &&Suggested| was.dataset.0 == dataset.id && was.dataset.1 == dataset.columns && was.spec == *spec;
        if let Some(was) = kept.as_ref().filter(same) {
            return was.views.clone();
        }
        let views = suggest(dataset, spec).into_iter().map(|one| Suggestion {
            spec: fit_view(dataset, &one.spec, one.spec.view),
            ..one
        });
        let views = Rc::new(views.collect::<Vec<_>>());
        *kept = Some(Suggested {
            dataset: (dataset.id.clone(), dataset.columns.clone()),
            spec: spec.clone(),
            views: views.clone(),
        });
        views
    }
}

impl Visualizer {
    pub fn new_chart(&self, from: Option<&str>, window: &mut Window, cx: &mut Context<Self>) -> Builder {
        let dataset = from
            .and_then(|id| self.datasets.get(id))
            .or_else(|| self.datasets.rows().first());
        let draft = dataset.map(|dataset| (dataset.id.clone(), starting_spec(dataset, &self.prefs)));
        build(None, String::new(), draft, window, cx)
    }

    pub fn saved_chart(&self, chart: SavedChart, window: &mut Window, cx: &mut Context<Self>) -> Builder {
        let draft = Some((chart.dataset_id, chart.spec));
        build(Some(chart.id), chart.name, draft, window, cx)
    }

    /// Whether leaving the page would lose something.
    pub fn unsaved(&self, cx: &App) -> bool {
        matches!(&self.page, Page::Builder(builder) if builder.unsaved(self, cx))
    }

    fn builder(&mut self) -> Option<&mut Builder> {
        match &mut self.page {
            Page::Builder(builder) => Some(builder),
            _ => None,
        }
    }

    fn set_spec(&mut self, change: impl FnOnce(&mut ViewSpec)) {
        if let Some((_, spec)) = self.builder().and_then(|builder| builder.draft.as_mut()) {
            change(spec);
        }
    }

    fn set_view(&mut self, view: ViewKind) {
        let Page::Builder(builder) = &self.page else { return };
        let Some((dataset, spec)) = &builder.draft else { return };
        let Some(dataset) = self.datasets.get(dataset) else {
            return;
        };
        let next = fit_view(dataset, spec, view);
        self.set_spec(|spec| *spec = next);
    }

    fn set_dataset(&mut self, id: &str) {
        let Some(dataset) = self.datasets.get(id) else { return };
        let draft = (dataset.id.clone(), starting_spec(dataset, &self.prefs));
        if let Some(builder) = self.builder() {
            builder.draft = Some(draft);
        }
    }

    fn save_chart(&mut self, as_new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Builder(builder) = &self.page else { return };
        let Some((dataset_id, spec)) = builder.draft.clone() else {
            return;
        };
        let name = builder.named(cx);
        if name.is_empty() {
            return;
        }
        let updated_at = now(cx);
        let made = |id| SavedChart {
            id,
            name,
            dataset_id,
            spec,
            updated_at,
        };
        let kept = builder.chart.clone().filter(|_| !as_new);
        let new = kept.is_none();
        let saved = match kept {
            Some(id) => self.charts.update(&id.clone(), |chart| *chart = made(id)),
            None => self.charts.create(made),
        };
        if let Some(saved) = self.frame.follow(saved, cx) {
            say(format!("{} saved", saved.name), window, cx);
            if new {
                self.open(&format!("charts/{}", saved.id));
            }
        }
    }

    fn discard_chart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Builder(builder) = &mut self.page else { return };
        let Some(kept) = builder.chart.as_ref().and_then(|id| self.charts.get(id)) else {
            return;
        };
        builder.draft = Some((kept.dataset_id.clone(), kept.spec.clone()));
        let name = kept.name.clone();
        builder.name.update(cx, |input, cx| input.set_value(name, window, cx));
    }

    fn share_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Builder(builder) = &self.page else { return };
        let Some((dataset, spec)) = builder.draft.clone() else {
            return;
        };
        let title = builder.title(cx);
        if let Some(dataset) = self.datasets.get(&dataset).cloned() {
            self.share(&title, &spec, &dataset, window, cx);
        }
    }

    /// The saved chart being changed, as it is kept.
    fn kept_chart(&self) -> Option<&SavedChart> {
        match &self.page {
            Page::Builder(builder) => self.charts.get(builder.chart.as_ref()?),
            _ => None,
        }
    }

    fn add_to(&mut self, board: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chart) = self.kept_chart().cloned() else {
            return;
        };
        if self.place_chart(board, &chart.id, Span::Half, cx) {
            let name = self.boards.get(board).map_or("", |board| &board.name);
            let open = Hand::new(cx).go(format!("boards/{board}"));
            Toast::new(format!("{} added to {name}", chart.name))
                .kind(ToastKind::Success)
                .action("Open", move |_, window, cx| open(window, cx))
                .show(window, cx);
        }
    }

    fn add_to_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(chart) = self.kept_chart().cloned() {
            self.ask_board(None, Some(chart), window, cx);
        }
    }
}

fn build(
    chart: Option<String>,
    name: String,
    draft: Option<(String, ViewSpec)>,
    window: &mut Window,
    cx: &mut Context<Visualizer>,
) -> Builder {
    let name = cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(name)
            .placeholder("Untitled chart")
    });
    cx.subscribe_in(&name, window, |app, _, event: &InputEvent, window, cx| match event {
        InputEvent::Change => cx.notify(),
        InputEvent::PressEnter { .. } => {
            let Page::Builder(builder) = &app.page else { return };
            if builder.why_not(app, cx).is_none() {
                app.save_chart(false, window, cx);
                cx.notify();
            }
        }
        _ => {}
    })
    .detach();
    Builder {
        chart,
        name,
        draft,
        paper: Paper::default(),
        suggested: RefCell::default(),
    }
}

/// The draft with its dataset and what it draws.
struct Drawn<'a> {
    dataset: &'a Dataset,
    spec: &'a ViewSpec,
    drawing: Rc<Drawing>,
    title: String,
}

fn drawn<'a>(app: &'a Visualizer, builder: &'a Builder, cx: &App) -> Option<Drawn<'a>> {
    let (dataset, spec) = builder.draft.as_ref()?;
    let dataset = app.datasets.get(dataset)?;
    Some(Drawn {
        dataset,
        spec,
        drawing: app.drawing("draft", dataset, spec, &[]),
        title: builder.title(cx),
    })
}

impl Drawn<'_> {
    fn save_picture(&self, paper: &Paper) -> impl Fn(&mut Window, &mut App) + 'static {
        let (drawing, title, paper) = (self.drawing.clone(), self.title.clone(), paper.clone());
        move |window, cx| {
            if let Some(picture) = drawing.picture(&title, paper.get(), window, cx) {
                save_picture(&title, &picture, window, cx);
            }
        }
    }

    fn save_figures(&self) -> impl Fn(&mut Window, &mut App) + 'static {
        let (drawing, title) = (self.drawing.clone(), self.title.clone());
        move |window, cx| save_table(&title, &drawing.shaped.table, window, cx)
    }
}

/// The page's own commands.
pub fn commands(app: &Visualizer, builder: &Builder, hand: &Hand, cx: &App) -> Option<PaletteGroup> {
    let drawn = drawn(app, builder, cx)?;
    let save = builder.why_not(app, cx).is_none().then(|| {
        let save = hand.act(|app, window, cx| app.save_chart(false, window, cx));
        PaletteCommand::new("chart-save", "Save chart", save).icon(icons::SAVE)
    });
    let share = PaletteCommand::new("chart-share", "Share chart", hand.act(Visualizer::share_draft))
        .hint("A link with its data")
        .icon(icons::SHARE_2);
    let picture = drawn.spec.view.chart().map(|_| {
        let save = drawn.save_picture(&builder.paper);
        PaletteCommand::new("chart-png", "Download chart as PNG", save).icon(icons::FILE_IMAGE)
    });
    let figures = PaletteCommand::new("chart-csv", "Download chart data as CSV", drawn.save_figures())
        .icon(icons::FILE_SPREADSHEET);
    let commands = save.into_iter().chain([share]).chain(picture).chain([figures]);
    Some(PaletteGroup::new("This chart", commands).rank(1))
}

fn slot_field(slot: &Slot, dataset: &Dataset, spec: &ViewSpec, hand: &Hand) -> SelectField {
    let fitting: Vec<SelectOption> = dataset
        .columns
        .iter()
        .filter(|column| slot.takes.fits(column))
        .map(|column| SelectOption::new(column.id.clone(), column.name.clone()).detail(column.kind.id()))
        .collect();
    let none = slot.optional.map(|_| SelectOption::new("", "None"));
    let empty = fitting.is_empty() && none.is_none();
    let value = spec.field(slot.field).unwrap_or_default();
    let value = if fitting.iter().any(|option| option.value == value) {
        value
    } else {
        ""
    };
    let counts = slot.field == Field::Y && spec.view != ViewKind::Scatter && spec.aggregate == Aggregate::Count;
    let says = if counts {
        Some("Count counts the rows, so no column is read.")
    } else {
        slot.optional
    };
    let to = slot.field;
    let mut field = SelectField::new(slot.field.id(), slot.label, none.into_iter().chain(fitting))
        .value(SharedString::from(value.to_owned()))
        .disabled(empty || counts)
        .on_change(hand.hear(move |app, id: &SharedString, _, _| {
            app.set_spec(|spec| spec.set_field(to, (!id.is_empty()).then(|| id.to_string())));
        }));
    if empty {
        field = field.placeholder(slot.takes.none());
    }
    if slot.optional.is_some() {
        field = field.hint("Optional");
    }
    match says {
        Some(says) => field.description(says),
        None => field,
    }
}

/// Changes one of the view's own choices.
fn turns<T: Choice>(label: &'static str, now: T, hand: &Hand, put: fn(&mut ViewSpec, T)) -> Segmented {
    segments(label, now, hand, move |app, to, _, _| {
        app.set_spec(|spec| put(spec, to))
    })
}

fn view_section(spec: &ViewSpec, hand: &Hand) -> Section {
    let views = ViewKind::ALL.iter().map(|view| {
        Segment::new(view.id(), view.label())
            .hint(view.description())
            .icon(view.icon())
    });
    let views = Segmented::new("view", "View", views)
        .value(SharedString::from(spec.view.id()))
        .on_change(hears(hand, |app, view, _, _| app.set_view(view)));
    Section::new("view", "View").child(views)
}

/// Whether a view stands its categories in an order and cuts them, as a scatter, a figure and a map
/// do not.
fn sorted(view: ViewKind) -> bool {
    !matches!(view, ViewKind::Scatter | ViewKind::Map | ViewKind::Stat)
}

fn figures_section(dataset: &Dataset, spec: &ViewSpec, hand: &Hand) -> Section {
    let numbers = dataset.first_of(ColumnType::Number).is_some();
    let dated = dataset
        .column(spec.x.as_deref())
        .is_some_and(|column| column.kind == ColumnType::Date);
    let combine = (spec.view != ViewKind::Scatter).then(|| {
        let ways = Aggregate::ALL.iter().map(|one| {
            let way = Segment::new(one.id(), one.label());
            if numbers || *one == Aggregate::Count {
                way
            } else {
                way.disabled(true).hint("The dataset has no number column to combine.")
            }
        });
        let now = if numbers { spec.aggregate } else { Aggregate::Count };
        let ways = Segmented::new("aggregate", "Combine", ways)
            .fill()
            .value(SharedString::from(now.id()))
            .on_change(hears(hand, |app, to, _, _| app.set_spec(|spec| spec.aggregate = to)));
        ControlField::new("aggregate", "Combine", ways)
            .description("How the rows that fall in one place make one figure.")
    });
    let bins = (dated && spec.view != ViewKind::Scatter).then(|| {
        let bins = turns("Group dates by", spec.bin, hand, |spec, to: DateBin| spec.bin = to);
        ControlField::new("bin", "Group dates by", bins.fill())
    });
    let order = sorted(spec.view).then(|| {
        let sorts = SortOrder::ALL.iter().map(|one| {
            let label = if dated && *one == SortOrder::Natural {
                "In time"
            } else {
                one.label()
            };
            Segment::new(one.id(), label)
        });
        let sorts = Segmented::new("sort", "Sort", sorts)
            .fill()
            .value(SharedString::from(spec.sort.id()))
            .on_change(hears(hand, |app, to, _, _| app.set_spec(|spec| spec.sort = to)));
        let limits = LIMITS.map(|(value, label)| SelectOption::new(value, label));
        let limit = SelectField::new("limit", "Show", limits)
            .value(SharedString::from(spec.limit.to_string()))
            .on_change(hand.hear(|app, limit: &SharedString, _, _| {
                app.set_spec(|spec| spec.limit = limit.parse().unwrap_or(0));
            }));
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(192.0))
                    .child(ControlField::new("sort", "Sort", sorts)),
            )
            .child(div().min_w(px(112.0)).child(limit))
    });
    Section::new("figures", "Figures").child(col().gap(px(12.0)).children(combine).children(bins).children(order))
}

fn look_section(app: &Visualizer, spec: &ViewSpec, hand: &Hand, window: &Window, cx: &App) -> Section {
    let t = tokens(window, cx);
    let set = PALETTES.iter().find(|palette| palette.id == app.prefs.palette);
    let set = set.map_or("Theme", |palette| palette.label);
    let own = palette_option(
        "default",
        format!("As in settings ({set})"),
        palette_of("default", &app.prefs),
        &t,
    );
    let colors = SelectField::new(
        "palette",
        "Colors",
        std::iter::once(own).chain(palette_options(&t)).collect::<Vec<_>>(),
    )
    .value(SharedString::from(spec.palette.clone()))
    .on_change(hand.hear(|app, id: &SharedString, _, _| {
        app.set_spec(|spec| spec.palette = id.to_string());
    }));
    let stack = matches!(spec.view, ViewKind::Bar | ViewKind::Area).then(|| {
        SwitchField::new("stack", "Stack the series")
            .explain("Each series on top of the last, so the stack shows the total.")
            .checked(spec.stack)
            .disabled(spec.series.is_none())
            .on_change(hand.hear(|app, on: &bool, _, _| app.set_spec(|spec| spec.stack = *on)))
    });
    let lying = (spec.view == ViewKind::Bar).then(|| {
        SwitchField::new("horizontal", "Bars lying down")
            .checked(spec.horizontal)
            .on_change(hand.hear(|app, on: &bool, _, _| app.set_spec(|spec| spec.horizontal = *on)))
    });
    Section::new("look", "Look").child(col().gap(px(12.0)).child(colors).children(stack).children(lying))
}

fn options(
    app: &Visualizer,
    builder: &Builder,
    drawn: &Drawn,
    hand: &Hand,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let (dataset, spec) = (drawn.dataset, drawn.spec);
    let all = app.datasets.rows().iter();
    let all: Vec<SelectOption> = all
        .map(|one| SelectOption::new(one.id.clone(), one.name.clone()))
        .collect();
    let from = SelectField::new("dataset", "Dataset", all)
        .description("Another dataset starts the view over from its columns.")
        .value(SharedString::from(dataset.id.clone()))
        .on_change(hand.hear(|app, id: &SharedString, _, _| app.set_dataset(id)));
    let slots = slots(spec.view);
    let slots = slots.iter().map(|slot| slot_field(slot, dataset, spec, hand));
    col()
        .gap(px(16.0))
        .child(
            Section::new("chart", "Chart").child(
                col()
                    .gap(px(12.0))
                    .child(TextField::new(&builder.name, "Name"))
                    .child(from),
            ),
        )
        .child(view_section(spec, hand))
        .child(Section::new("columns", "Columns").child(col().gap(px(12.0)).children(slots)))
        .child(figures_section(dataset, spec, hand))
        .child(look_section(app, spec, hand, window, cx))
}

fn suggestions(
    app: &Visualizer,
    builder: &Builder,
    drawn: &Drawn,
    hand: &Hand,
    window: &Window,
    cx: &App,
) -> Option<Section> {
    let views = app
        .prefs
        .suggestions
        .then(|| builder.suggested(drawn.dataset, drawn.spec))?;
    if views.is_empty() {
        return None;
    }
    let cards = views.iter().enumerate().map(|(at, one)| {
        let icon = one.spec.view.icon();
        let spec = one.spec.clone();
        let card = ItemCard::new(("suggested", at), one.title)
            .description(one.reason.clone())
            .icon(icon)
            .on_select(hand.press(move |app, _, _| {
                let spec = spec.clone();
                app.set_spec(|now| *now = spec);
            }));
        if one.spec.view.chart().is_none() {
            return card;
        }
        let drawing = app.drawing(&format!("suggested-{at}"), drawn.dataset, &one.spec, &[]);
        let small = drawing.small("thumb", format!("{}: {}", one.title, one.reason));
        card.media(media(small, icon, window, cx))
    });
    let cards: Vec<ItemCard> = cards.collect();
    Some(
        Section::new("suggested", "Suggested views")
            .description("Other ways to draw the columns picked. Pick one to try it; Save keeps it.")
            .child(
                Columns::fitting("suggested", 4, px(160.0))
                    .gap(px(12.0))
                    .children(cards),
            ),
    )
}

fn header(app: &Visualizer, builder: &Builder, drawn: &Drawn, hand: &Hand) -> PageHeader {
    let kept = app.kept_chart();
    let title = kept.map_or("New chart", |chart| &chart.name);
    let back = match kept {
        Some(_) => "charts".to_owned(),
        None => format!("datasets/{}", drawn.dataset.id),
    };
    let back = hand.go(back);
    let menu = |id: &'static str, label: &'static str, icon, width: f32, why: Option<SharedString>, items| {
        Menu::new(id, items)
            .align(Align::End)
            .min_width(px(width))
            .trigger(move |menu, _, cx| {
                Button::new(id, label)
                    .outline()
                    .size(ControlSize::Sm)
                    .icon(icon)
                    .icon_end(icons::CHEVRON_DOWN)
                    .menu(menu.is_open(cx))
                    .reason(why)
                    .on_click(menu.toggles())
            })
    };
    let (picture, figures) = (drawn.save_picture(&builder.paper), drawn.save_figures());
    let downloads = vec![
        MenuItem::action("Chart as PNG", move |_, window, cx| picture(window, cx))
            .icon(icons::FILE_IMAGE)
            .disabled(drawn.spec.view.chart().is_none())
            .into(),
        MenuItem::action("Data as CSV", move |_, window, cx| figures(window, cx))
            .icon(icons::FILE_SPREADSHEET)
            .into(),
    ];
    let holds = |board: &&crate::model::Board| {
        kept.is_some_and(|chart| board.items.iter().any(|item| item.chart_id == chart.id))
    };
    let others = app.boards.rows().iter().filter(|board| !holds(board));
    let others: Vec<MenuItem> = others
        .map(|board| {
            let id = board.id.clone();
            let add = hand.press(move |app, window, cx| app.add_to(&id, window, cx));
            MenuItem::action(board.name.clone(), add)
                .icon(icons::LAYOUT_DASHBOARD)
                .into()
        })
        .collect();
    let mut boards = Vec::new();
    if !others.is_empty() {
        boards.push(MenuItem::label("Boards"));
        boards.extend(others);
        boards.push(MenuItem::Separator);
    }
    boards.push(
        MenuItem::action("New board", hand.press(Visualizer::add_to_new))
            .icon(icons::PLUS)
            .into(),
    );
    let unkept = kept.is_none().then(|| "Save the chart first.".into());
    PageHeader::new("header", title.to_owned())
        .on_back(move |_, window, cx| back(window, cx))
        .action(menu("download", "Download", icons::DOWNLOAD, 208.0, None, downloads))
        .action(
            Button::new("share", "Share")
                .outline()
                .size(ControlSize::Sm)
                .icon(icons::SHARE_2)
                .on_click(hand.press(Visualizer::share_draft)),
        )
        .action(menu(
            "add-to-board",
            "Add to board",
            icons::LAYOUT_DASHBOARD,
            224.0,
            unkept,
            boards,
        ))
}

fn bar(app: &Visualizer, builder: &Builder, hand: &Hand, cx: &App) -> FormBar {
    let new = builder.chart.is_none();
    let unsaved = builder.unsaved(app, cx);
    let note = match (new, unsaved) {
        (true, _) => "A new chart, not saved yet",
        (_, true) => "Unsaved changes",
        _ => "Saved",
    };
    let why = |why: Option<&'static str>| why.map(SharedString::from);
    let mut bar = FormBar::new().note(note);
    if !new {
        let nameless = builder.named(cx).is_empty().then_some("A chart needs a name.");
        bar = bar
            .child(
                Button::new("discard", "Discard")
                    .outline()
                    .size(ControlSize::Sm)
                    .reason(why((!unsaved).then_some("Nothing has changed yet.")))
                    .on_click(hand.press(Visualizer::discard_chart)),
            )
            .child(
                Button::new("save-new", "Save as new")
                    .outline()
                    .size(ControlSize::Sm)
                    .reason(why(nameless))
                    .on_click(hand.press(|app, window, cx| app.save_chart(true, window, cx))),
            );
    }
    bar.child(
        Button::new("save", "Save")
            .size(ControlSize::Sm)
            .reason(why(builder.why_not(app, cx)))
            .on_click(hand.press(|app, window, cx| app.save_chart(false, window, cx))),
    )
}

pub fn draw(app: &Visualizer, builder: &Builder, hand: &Hand, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let Some(drawn) = drawn(app, builder, cx) else {
        let title = app.kept_chart().map_or("New chart", |chart| &chart.name);
        let nothing = "There is no dataset to chart. Import one, or reset the demo data, and come back.";
        return vec![
            PageHeader::new("header", title.to_owned()).into_any_element(),
            PageState::empty("nothing", nothing).into_any_element(),
        ];
    };
    let t = tokens(window, cx);
    let chart = ChartView::new(
        "chart",
        drawn.title.clone(),
        drawn.dataset.name.clone(),
        drawn.drawing.clone(),
    )
    .height(px(if t.phone { 288.0 } else { 320.0 }))
    .on_page(&builder.paper);
    let reads = div()
        .text_role(&t, TextRole::Xs)
        .text_color(t.color("muted-foreground"))
        .child(reads_line(drawn.dataset, &drawn.drawing));
    let preview = col()
        .gap(px(16.0))
        .p(px(4.0))
        .child(chart)
        .child(reads)
        .children(suggestions(app, builder, &drawn, hand, window, cx));
    let options = div().p(px(4.0)).child(options(app, builder, &drawn, hand, window, cx));
    let options = scroll_area("options", window, cx, |area| area.child(options)).size_full();
    let preview = scroll_area("preview", window, cx, |area| area.child(preview)).size_full();
    let both = EditPreview::new("dataviz-builder", options, preview)
        .pane()
        .edit_label("Options")
        .flush_preview();
    vec![
        header(app, builder, &drawn, hand).into_any_element(),
        div().flex_1().min_h_0().child(both).into_any_element(),
        bar(app, builder, hand, cx).into_any_element(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Preferences;
    use crate::seed::seed_datasets;

    #[test]
    fn a_view_keeps_the_columns_that_fit_it() {
        for dataset in seed_datasets() {
            let start = starting_spec(&dataset, &Preferences::default());
            for view in ViewKind::ALL {
                let spec = fit_view(&dataset, &start, *view);
                for slot in slots(*view) {
                    let column = dataset.column(spec.field(slot.field));
                    let fits = column.is_some_and(|column| slot.takes.fits(column));
                    let none = !dataset.columns.iter().any(|column| slot.takes.fits(column));
                    let empty = spec.field(slot.field).is_none();
                    assert!(
                        fits || empty && (none || slot.optional.is_some()),
                        "{} {}",
                        dataset.id,
                        view.id()
                    );
                }
                assert!(*view != ViewKind::Pie || spec.limit > 0);
            }
        }
    }
}
