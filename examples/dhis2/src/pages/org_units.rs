//! The organization unit hierarchy in a tree, the chosen unit's facts, its data values for a month
//! and its reporting over the year.

use gpui::{App, Context, Entity, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::periods::PeriodType;
use sokkel_gpui::{
    ApiLink, Cell, Column, Columns, DescriptionList, Fact, Fielded, InputState, LinkedText, PageHeader, PeriodPicker,
    SearchField, Section, ShellPage, StackPlace, SubNav, Table, TermWidth, Tree, row, tokens,
};
use sokkel_gpui_charts::data::{Cell as Value, Row};
use sokkel_gpui_charts::{ChartKind, ChartPanel, ChartSpec, PanelLegend};
use tidevann_shared::Frame;

use super::indicator::CHART;
use super::{Held, edit, today, unit_tree};
use crate::app::{Hand, Open, Workbench};
use crate::data::metadata::{
    OrgUnit, children_of, data_elements, latest_period, level_name, org_unit, path_of, period_label, periods, root,
    sites_under,
};
use crate::data::values::{data_value, reports};
use crate::js::round;
use crate::ui::figure;

pub struct Hierarchy {
    search: Entity<InputState>,
    period: String,
}

impl Held for Hierarchy {
    fn of(open: &mut Open) -> Option<&mut Self> {
        match open {
            Open::Hierarchy(page) => Some(page),
            _ => None,
        }
    }
}

impl Hierarchy {
    pub fn new(window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        Self {
            search: Frame::input(window, cx),
            period: latest_period().to_owned(),
        }
    }
}

fn navigation(page: &Hierarchy, unit: &OrgUnit, hand: &Hand, cx: &App) -> SubNav {
    let path = path_of(&unit.id).into_iter();
    let open = path.chain(children_of(root())).map(|one| one.id.clone());
    let tree = Tree::new("units", "Hierarchy", unit_tree())
        .selected([unit.id.clone()])
        .default_open(open)
        .query(page.search.read(cx).value())
        .on_select(hand.hear(|app, ids: &[SharedString], _, _| {
            let path = match ids.first() {
                Some(id) if id != root() => format!("org-units/{id}"),
                _ => "org-units".to_owned(),
            };
            app.frame.go(&path);
        }));
    SubNav::new("hierarchy")
        .label("Hierarchy")
        .default_size(px(264.0))
        .search(SearchField::new(&page.search).placeholder("Search"))
        .child(tree)
}

fn facts(unit: &'static OrgUnit, period: &str, hand: &Hand) -> Section {
    let mut path = LinkedText::new("path");
    for (at, one) in path_of(&unit.id).into_iter().enumerate() {
        if at > 0 {
            path = path.text(" / ");
        }
        path = if one.id == unit.id {
            path.text(one.name.clone())
        } else {
            let to = format!("org-units/{}", one.id);
            path.link(one.name.clone(), hand.press(move |app, _, _| app.frame.go(&to)))
        };
    }
    let mut facts = vec![
        Fact::new("Code", unit.code.clone()).code(),
        Fact::new("Level", format!("{}, {}", unit.level, level_name(unit.level))),
        Fact::element("Path", path),
    ];
    if unit.level < 4 {
        let below: Vec<&str> = children_of(&unit.id).iter().map(|one| one.name.as_str()).collect();
        facts.push(Fact::new("Under it", below.join(", ")));
        let sites = sites_under(&unit.id).len();
        facts.push(Fact::new("Sites", locale_number(sites as f64)).numeric());
    }
    let (actual, expected) = reports(&unit.id, period);
    facts.push(
        Fact::new(
            format!("Reports, {}", period_label(period)),
            format!("{actual} of {expected}"),
        )
        .numeric(),
    );
    Section::new("facts", "Facts").child(DescriptionList::new(facts).term_width(TermWidth::Fixed(px(112.0))))
}

/// The share of a unit's sites that reported each month, in percent to one decimal.
fn reporting(unit: &OrgUnit) -> ChartPanel {
    let rows = periods().iter().map(|month| {
        let (actual, expected) = reports(&unit.id, month);
        let rate = (expected > 0).then(|| round(actual as f64 / expected as f64 * 1000.0) / 10.0);
        Row::of([("month", Value::from(period_label(month))), ("rate", Value::from(rate))])
    });
    let spec = ChartSpec::new(rows.collect::<Vec<_>>())
        .x("month")
        .y("rate")
        .unit("%")
        .field_name("rate", "Reporting rate")
        .field_name("month", "Month");
    ChartPanel::new("reporting", "Reporting rate", ChartKind::Line, spec)
        .subtitle("sites that sent the monthly report")
        .height(px(CHART))
        .legend(PanelLegend::None)
}

/// What a unit reported for one combination of a data element.
struct Reported {
    key: SharedString,
    element: SharedString,
    combo: SharedString,
    value: Option<f64>,
}

fn values(unit: &OrgUnit, page: &Hierarchy, hand: &Hand) -> Section {
    let rows = data_elements().into_iter().flat_map(|element| {
        element.category_combo.combos.iter().map(|combo| Reported {
            key: format!("{}.{}", element.id, combo.id).into(),
            element: element.name.clone().into(),
            combo: combo.name.clone().into(),
            value: data_value(&element.id, Some(&combo.id), &unit.id, &page.period),
        })
    });
    let rows: Vec<Reported> = rows.collect();
    let columns = vec![
        Column::new("element", "Data element", |one: &Reported| {
            Cell::text(one.element.clone())
        })
        .share(px(192.0), 1.4)
        .sort(|one: &Reported| one.element.clone()),
        Column::new("combo", "Category option combo", |one: &Reported| {
            let cell = Cell::text(one.combo.clone());
            if one.combo == "default" { cell.muted() } else { cell }
        })
        .share(px(144.0), 1.0),
        Column::new("value", "Value", |one: &Reported| Cell::text(figure(one.value, "")))
            .width(px(128.0))
            .end()
            .sort(|one: &Reported| one.value.unwrap_or(-1.0))
            .stack(StackPlace::End),
    ];
    let period = PeriodPicker::new("period", "Period", PeriodType::Monthly)
        .hide_label()
        .value(SharedString::from(page.period.clone()))
        .today(today())
        .count(12)
        .on_change(edit(hand, |page: &mut Hierarchy, to: &Option<SharedString>| {
            if let Some(to) = to {
                page.period = to.to_string();
            }
        }));
    let about = if unit.level == 4 {
        "What the site reported.".to_owned()
    } else {
        let sites = sites_under(&unit.id).len();
        format!("The sums of what the {sites} sites under it reported.")
    };
    Section::new("values", "Data values")
        .description(about)
        .action(period)
        .child(
            Table::new("values", "Data values", rows, |one: &Reported| one.key.clone(), columns)
                .named(|one: &Reported| format!("{}, {}", one.element, one.combo))
                .list()
                .empty("No data values."),
        )
}

pub fn draw(
    selected: Option<&str>,
    page: &Hierarchy,
    hand: &Hand,
    window: &mut Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let body = row().size_full().items_stretch();
    let Some(unit) = selected.and_then(org_unit).or_else(|| org_unit(root())) else {
        return body;
    };
    let header = PageHeader::new("header", unit.name.clone())
        .code(unit.id.clone())
        .description(format!(
            "{} at level {}. Data is entered at sites; above a site, every value is the sum of the sites under it.",
            level_name(unit.level),
            unit.level
        ))
        .action(ApiLink::new("api", format!("/api/organisationUnits/{}", unit.id)));
    let sections = Columns::fitting("sections", 2, px(288.0))
        .gap(tokens(window, cx).density("inspector-gap"))
        .align_start()
        .child(facts(unit, &page.period, hand))
        .child(reporting(unit));
    let shown = ShellPage::new()
        .child(header)
        .child(sections)
        .child(values(unit, page, hand));
    body.child(navigation(page, unit, hand, cx)).child(
        div()
            .id(SharedString::from(format!("unit-{}", unit.id)))
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(shown),
    )
}
