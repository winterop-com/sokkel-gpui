//! The data elements the server holds, with the indicators and rules that read each, one opened in
//! a sheet.

use std::rc::Rc;

use gpui::{App, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ApiLink, Badge, Cell, Column, DescriptionList, DetailSheet, Fact, KindColor, LinkedText, PageHeader, SearchField,
    Section, ShellPage, Table, TermWidth, TextExt, TextRole, Tokens, col, tokens,
};

use super::indicators::holds;
use crate::app::{Hand, Listing, Workbench};
use crate::data::metadata::{DataElement, data_element, data_elements, data_set, latest_period, period_label, root};
use crate::data::values::data_value;
use crate::ui::{count, figure, small_code, two_lines};

/// The width of a sheet's terms.
const TERMS: f32 = 144.0;

/// A data element as its row shows it.
#[derive(Clone)]
struct Line {
    element: &'static DataElement,
    /// How many indicators and rules read it.
    readers: usize,
}

/// An indicator or a rule that reads a data element.
struct ReadBy {
    id: String,
    name: String,
    kind: &'static str,
    page: &'static str,
}

impl Workbench {
    fn readers(&self, element: &str) -> Vec<ReadBy> {
        let indicators = self.indicators.rows().iter();
        let indicators = indicators.filter(|one| one.numerator.contains(element) || one.denominator.contains(element));
        let indicators = indicators.map(|one| ReadBy {
            id: one.id.clone(),
            name: one.name.clone(),
            kind: "indicator",
            page: "indicators",
        });
        let rules = self.validation_rules.rows().iter();
        let rules = rules.filter(|one| one.left.contains(element) || one.right.contains(element));
        let rules = rules.map(|one| ReadBy {
            id: one.id.clone(),
            name: one.name.clone(),
            kind: "validation rule",
            page: "validation-rules",
        });
        indicators.chain(rules).collect()
    }
}

/// What a data element came to in the country in the latest month.
fn latest(element: &DataElement) -> Option<f64> {
    data_value(&element.id, None, root(), latest_period())
}

fn columns(t: &Rc<Tokens>) -> Vec<Column<Line>> {
    let (names, codes, types) = (t.clone(), t.clone(), t.clone());
    vec![
        Column::new("name", "Name", move |one: &Line| {
            two_lines(&one.element.name, &one.element.id, true, &names)
        })
        .share(px(208.0), 1.4)
        .sort(|one: &Line| SharedString::from(one.element.name.clone()))
        .free_title(),
        Column::new("code", "Code", move |one: &Line| {
            Cell::element(small_code(&one.element.code, &codes))
        })
        .width(px(176.0))
        .sort(|one: &Line| SharedString::from(one.element.code.clone())),
        Column::new("combo", "Disaggregation", |one: &Line| {
            let combo = &one.element.category_combo;
            match combo.name.as_str() {
                "default" => Cell::text("none").muted(),
                name => {
                    let id = SharedString::from(format!("combo-{}", one.element.id));
                    Cell::element(Badge::new(id, name.to_owned()).kind(KindColor::Violet))
                }
            }
        })
        .width(px(144.0))
        .sort(|one: &Line| SharedString::from(one.element.category_combo.name.clone())),
        Column::new("type", "Value type", move |one: &Line| {
            Cell::element(small_code(one.element.value_type, &types))
        })
        .width(px(192.0)),
        Column::new("used", "Read by", |one: &Line| match one.readers {
            0 => Cell::text("nothing").muted(),
            readers => Cell::text(count(readers, "expression")),
        })
        .width(px(144.0)),
        Column::new(
            "value",
            format!("Norway, {}", period_label(latest_period())),
            |one: &Line| Cell::text(figure(latest(one.element), "")),
        )
        .width(px(144.0))
        .end()
        .sort(|one: &Line| latest(one.element).unwrap_or(-1.0)),
    ]
}

fn sheet(app: &Workbench, element: &DataElement, t: &Tokens, hand: &Hand) -> DetailSheet {
    let set = data_set();
    let facts = DescriptionList::new([
        Fact::new("Code", element.code.clone()).code(),
        Fact::new("Short name", element.short_name.clone()),
        Fact::new("Value type", element.value_type).code(),
        Fact::new("Aggregation", element.aggregation_type).code(),
        Fact::new("Category combo", element.category_combo.name.clone()),
        Fact::new("Data set", set.name.clone()),
    ])
    .term_width(TermWidth::Fixed(px(TERMS)));
    let combos = element.category_combo.combos.iter();
    let combos = combos.map(|combo| Fact::new(combo.name.clone(), format!("#{{{}.{}}}", element.id, combo.id)).code());
    let combos = Section::new("combos", "Category option combos")
        .flat()
        .child(DescriptionList::new(combos).term_width(TermWidth::Fixed(px(TERMS))));
    let readers = app.readers(&element.id);
    let read = Section::new("read", format!("Read by ({})", readers.len())).flat();
    let read = if readers.is_empty() {
        read.child(
            div()
                .text_role(t, TextRole::Help)
                .text_color(t.color("muted-foreground"))
                .child("No indicator or validation rule reads this data element."),
        )
    } else {
        let links = readers.into_iter().map(|one| {
            let path = format!("{}/{}", one.page, one.id);
            LinkedText::new(SharedString::from(one.id))
                .link(one.name, hand.press(move |app, _, _| app.frame.go(&path)))
                .muted(format!(" {}", one.kind))
        });
        read.child(col().gap(px(6.0)).text_role(t, TextRole::Sm).children(links))
    };
    let close = hand.go("data-elements");
    DetailSheet::new("element", element.name.clone())
        .code(element.id.clone())
        .description(element.description.clone())
        .on_close(close)
        .child(col().gap(px(16.0)).child(facts).child(combos).child(read))
}

pub fn draw(
    app: &Workbench,
    selected: Option<&str>,
    listing: &Listing,
    hand: &Hand,
    window: &mut Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let asked = listing.search.read(cx).value().trim().to_lowercase();
    let shown = data_elements()
        .into_iter()
        .filter(|one| holds(&asked, [&one.name, &one.code, &one.id]))
        .map(|element| Line {
            element,
            readers: app.readers(&element.id).len(),
        });
    let shown: Vec<Line> = shown.collect();
    let open = selected.and_then(data_element);
    let header = PageHeader::new("header", "Data elements")
        .description(format!(
            "What the sites report each month in {}. An expression names one as #{{uid}}, or one of its category \
             option combos as #{{uid.combo}}.",
            data_set().name
        ))
        .action(ApiLink::new("api", "/api/dataElements"));
    let key = |one: &Line| SharedString::from(one.element.id.clone());
    let table = Table::new("elements", "Data elements", shown, key, columns(&t))
        .named(|one: &Line| SharedString::from(one.element.name.clone()))
        .search(SearchField::new(&listing.search).placeholder("Search"))
        .on_open(hand.hear(|app, one: &Line, _, _| app.frame.go(&format!("data-elements/{}", one.element.id))))
        .opened(open.map(|one| SharedString::from(one.id.clone())))
        .chevron()
        .min_width(px(896.0))
        .auto_rows()
        .empty("No data element matches the search.")
        .fill();
    let page = ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table));
    div()
        .size_full()
        .child(page)
        .children(open.map(|element| sheet(app, element, &t, hand)))
}
