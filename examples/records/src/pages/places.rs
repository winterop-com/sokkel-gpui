//! The places records are made at: the country, its regions and their sites, in a tree and on a map
//! that share one selection, the selected place's facts beside them.

use std::rc::Rc;

use gpui::{App, Context, Entity, IntoElement, SharedString, Subscription, Window, div, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    ApiLink, Chip, DescriptionList, Fact, InputState, Inspector, InspectorSection, LinkedText, PageHeader, SearchField,
    Section, ShellPage, SubNav, TermWidth, TextExt, TextLink, TextLinkVariant, TextRole, Tokens, Tree, TreeMode, col,
    row, status_look, tokens,
};
use sokkel_gpui_maps::{
    AreaEmphasis, Basemap, BoundaryLayer, LegendEntry, LegendShape, MapBounds, MapControls, MapEvent, MapFeature,
    MapLegend, MapState, MapView, PointLayer, bounds_of_ids,
};
use tidevann_shared::Frame;

use super::{fill::place_tree, quiet};
use crate::app::{Hand, Records};
use crate::data::backend::{Receipt, STATES};
use crate::data::forms::{Form, form_of, forms};
use crate::data::geo::{self, COUNTRY, Level, Place, children_of, path_of, place_name, place_of, under};
use crate::parts::{count, count_as, state_chip, when};

/// The window's width the map and the facts stand side by side from.
const BESIDE: f32 = 1280.0;

/// How many of the records made at a place are listed.
const LISTED: usize = 5;

/// The map and what is searched for in the tree.
pub struct Places {
    map: Entity<MapState>,
    query: Entity<InputState>,
    regions: Rc<[MapFeature]>,
    sites: Rc<[MapFeature]>,
    _picked: Subscription,
}

impl Places {
    pub fn new(window: &mut Window, cx: &mut Context<Records>) -> Self {
        let map = cx.new(|_| MapState::new().fit_zoom(10.0));
        let picked = cx.subscribe(&map, |app, _, event, cx| {
            if let MapEvent::Selected(id) = event {
                app.pick_place(id.as_deref());
                cx.notify();
            }
        });
        Self {
            map,
            query: Frame::input(window, cx),
            regions: geo::region_outlines().into(),
            sites: geo::site_points().into(),
            _picked: picked,
        }
    }

    /// Shows the place the address names on the map: selected, and in frame.
    fn show(&self, place: &Place, cx: &mut Context<Records>) {
        let id = Some(place)
            .filter(|place| place.level != Level::Country)
            .map(|place| SharedString::from(place.id.clone()));
        if self.map.read(cx).selected() != id.as_ref() {
            let bounds = self.frame(place);
            self.map.update(cx, |map, cx| {
                map.select(id, cx);
                map.set_bounds(bounds, cx);
            });
        }
    }

    /// What the map frames for a place, by itself for the country.
    fn frame(&self, place: &Place) -> Option<MapBounds> {
        match (place.level, place.position) {
            (Level::Country, _) => None,
            (Level::Region, _) => bounds_of_ids(&self.regions, [&place.id]),
            (Level::Site, Some(_)) => bounds_of_ids(&self.sites, [&place.id]),
            (Level::Site, None) => bounds_of_ids(&self.regions, &place.parent),
        }
    }
}

impl Records {
    fn pick_place(&mut self, id: Option<&str>) {
        match id.filter(|id| *id != COUNTRY) {
            Some(id) => self.go_to(&format!("places/{id}")),
            None => self.go_to("places"),
        }
    }
}

/// Said under the map of a place with no geometry of its own.
fn note(place: &Place) -> Option<String> {
    match (place.level, place.position) {
        (Level::Country, _) => Some(format!(
            "{} has no boundary of its own here, so the map frames the regions under it.",
            place.name
        )),
        (Level::Site, None) => Some(format!(
            "{} has no position that can be read, so the map frames {}, the region it is in.",
            place.name,
            place.parent.as_deref().map_or("its region".into(), place_name)
        )),
        _ => None,
    }
}

fn legend(place: &Place) -> MapLegend {
    let others = LegendEntry::emphasis("Other places", AreaEmphasis::Plain);
    let point = |label: &'static str, color: &'static str| LegendEntry::new(label, color).shape(LegendShape::Point);
    let entries = match place.level {
        Level::Site => vec![point("Selected site", "map-selection"), others],
        Level::Region => vec![
            LegendEntry::emphasis("Selected region", AreaEmphasis::Selected),
            point("Sites in it", "map-highlight"),
            others,
        ],
        Level::Country => vec![
            LegendEntry::emphasis("Regions in it", AreaEmphasis::Highlighted),
            others,
        ],
    };
    MapLegend::new().entries(entries).width(px(192.0))
}

/// The forms a place reports: the stock of a region, and the rest from a site.
fn forms_at(place: &Place) -> Vec<&'static Form> {
    let reported = forms().iter().filter(|form| match place.level {
        Level::Country => false,
        Level::Region => form.id == "FRM-STOCK",
        Level::Site => form.id != "FRM-STOCK",
    });
    reported.collect()
}

pub fn draw(app: &Records, id: &str, hand: &Hand, window: &mut Window, cx: &mut Context<Records>) -> impl IntoElement {
    let page = row().size_full().items_stretch();
    let Some((state, place)) = app.held_by::<Places>().zip(place_of(id).or(place_of(COUNTRY))) else {
        return page;
    };
    state.show(place, cx);
    let t = tokens(window, cx);
    let beside = window.viewport_size().width >= px(BESIDE);
    let map = map(state, place);
    let facts = Inspector::new("place", place.name.clone())
        .code(place.id.clone())
        .status(place.level.label())
        .full(!beside)
        .child(facts(place, hand))
        .child(reported(place, &t, hand))
        .child(recorded(app, place, hand, window, cx));
    let api = match place.level {
        Level::Country => "/places".to_owned(),
        _ => format!("/places/{}", place.id),
    };
    let header = PageHeader::new("header", "Places")
        .description(
            "The places records are made at, in the hierarchy the server holds them in: where a record may be filed \
             from, and which forms it may use.",
        )
        .action(ApiLink::new("api", api));
    let body = if beside {
        ShellPage::new().fill().child(header).child(
            row()
                .flex_1()
                .min_h_0()
                .items_stretch()
                .gap(t.density("inspector-gap"))
                .child(div().flex_1().min_w_0().flex().child(map.fill()))
                .child(facts),
        )
    } else {
        ShellPage::new()
            .child(header)
            .child(div().h(px(384.0)).flex_none().flex().child(map.fill()))
            .child(facts)
    };
    page.child(hierarchy(state, place, hand, cx)).child(
        div()
            .id("page")
            .flex_1()
            .min_w_0()
            .h_full()
            .when(!beside, |el| el.overflow_y_scroll())
            .child(body),
    )
}

fn hierarchy(state: &Places, place: &Place, hand: &Hand, cx: &App) -> SubNav {
    let open = path_of(&place.id).into_iter().filter(|one| one.level != Level::Site);
    let tree = Tree::new("hierarchy", "Hierarchy", place_tree())
        .mode(TreeMode::One)
        .selected([place.id.clone()])
        .default_open(open.map(|one| one.id.clone()))
        .query(state.query.read(cx).value())
        .on_select(hand.hear(|app, ids: &[SharedString], _, _| {
            app.pick_place(ids.first().map(SharedString::as_ref));
        }));
    SubNav::new("places")
        .label("Hierarchy")
        .default_size(px(272.0))
        .search(SearchField::new(&state.query).placeholder("Search"))
        .child(tree)
}

fn map(state: &Places, place: &Place) -> Section {
    let below: Vec<String> = match place.level {
        Level::Site => Vec::new(),
        _ => children_of(&place.id).iter().map(|one| one.id.clone()).collect(),
    };
    let regions = BoundaryLayer::new(state.regions.clone());
    let sites = PointLayer::new(state.sites.clone())
        .color("muted-foreground")
        .radius(3.0);
    let (regions, sites) = match place.level {
        Level::Country => (regions.highlighted(below), sites),
        _ => (regions, sites.highlighted(below)),
    };
    let view = MapView::new(&state.map, "Regions and sites")
        .framed(false)
        .basemap(Basemap::blank().graticule(false))
        .controls(MapControls {
            globe: true,
            ..MapControls::default()
        })
        .with(regions)
        .with(sites)
        .with(legend(place));
    let view = match note(place) {
        Some(note) => view.note(note),
        None => view,
    };
    let placed = state.sites.iter().filter(|site| !site.is_empty()).count();
    Section::new("map", "Map")
        .meta(format!(
            "{}, {}, no basemap offered",
            count_as(state.regions.len(), "boundary", "boundaries"),
            count(placed, "point")
        ))
        .flush()
        .child(view)
}

fn facts(place: &Place, hand: &Hand) -> InspectorSection {
    let many = |term: &'static str, count: usize| Fact::new(term, locale_number(count as f64)).numeric();
    let mut facts = vec![Fact::new("Code", place.id.clone()).code()];
    let below = children_of(&place.id).len();
    match (place.level, place.position) {
        (Level::Country, _) => {
            let all = under(&place.id);
            let sites = all.iter().filter(|one| one.level == Level::Site).count();
            facts.extend([many("Regions", below), many("Sites", sites)]);
        }
        (Level::Region, _) => facts.push(many("Sites", below)),
        (Level::Site, Some((east, north))) => {
            facts.push(Fact::new("Position", format!("{east:.4}, {north:.4}")).code());
        }
        (Level::Site, None) => facts.push(Fact::new("Position", "Could not be read")),
    }
    let path = path_of(&place.id).into_iter().enumerate();
    let path = path.fold(LinkedText::new("path"), |words, (at, one)| {
        let words = if at > 0 { words.text(" / ") } else { words };
        if one.id == place.id {
            return words.text(one.name.clone());
        }
        let id = one.id.clone();
        words.link_as(
            TextLinkVariant::Default,
            one.name.clone(),
            hand.press(move |app, _, _| app.pick_place(Some(&id))),
        )
    });
    facts.push(Fact::element("Path", path));
    InspectorSection::new(place.level.label()).child(DescriptionList::new(facts).term_width(TermWidth::Fixed(px(88.0))))
}

fn reported(place: &Place, t: &Tokens, hand: &Hand) -> impl IntoElement + use<> {
    let forms = forms_at(place);
    let section = InspectorSection::new(format!("Forms reported here ({})", forms.len()));
    if forms.is_empty() {
        return section.child(Quiet(
            "Records are made at a region or a site; pick one to see its forms.",
        ));
    }
    let forms = forms.into_iter().map(|form| {
        let path = format!("forms/{}", form.id);
        row()
            .flex_wrap()
            .items_baseline()
            .gap_x(px(4.0))
            .child(TextLink::new(form.id, form.title).on_click(hand.press(move |app, _, _| app.go_to(&path))))
            .child(
                div()
                    .text_role(t, TextRole::Help)
                    .text_color(t.color("muted-foreground"))
                    .child(form.kind.label()),
            )
    });
    section.child(col().gap(px(4.0)).children(forms))
}

fn recorded(app: &Records, place: &Place, hand: &Hand, window: &Window, cx: &App) -> InspectorSection {
    let within = |receipt: &&Receipt| path_of(&receipt.place).iter().any(|one| one.id == place.id);
    let here: Vec<&Receipt> = app.backend.receipts.rows().iter().filter(within).collect();
    let section = InspectorSection::new(format!("Recorded here ({})", here.len()));
    if here.is_empty() {
        return section.child(Quiet(
            "No record the server holds names this place or a place under it.",
        ));
    }
    let t = tokens(window, cx);
    let states = STATES.into_iter().filter_map(|state| {
        let held = here.iter().filter(|receipt| receipt.state == state).count();
        let mut look = status_look(state.key(), cx);
        look.label = format!("{held} {}", state.label().to_lowercase()).into();
        (held > 0).then(|| Chip::look(state.key(), look))
    });
    let link = |id: SharedString, words: SharedString, path: String| {
        TextLink::new(id, words).on_click(hand.press(move |app, _, _| app.go_to(&path)))
    };
    let listed = here.iter().take(LISTED).map(|receipt| {
        let form = form_of(&receipt.form_id).map_or(receipt.form_id.as_str(), |form| form.title);
        col()
            .child(link(
                receipt.receipt.clone().into(),
                form.to_owned().into(),
                format!("responses/{}", receipt.receipt),
            ))
            .child(made(receipt, &t, cx))
    });
    section.child(
        col()
            .gap(px(8.0))
            .child(row().flex_wrap().gap(px(4.0)).children(states))
            .children(listed)
            .child(link("all".into(), "All responses".into(), "responses".into())),
    )
}

/// When a record arrived, and where it is now.
fn made(receipt: &Receipt, t: &Tokens, cx: &App) -> impl IntoElement + use<> {
    row()
        .flex_wrap()
        .gap(px(4.0))
        .text_role(t, TextRole::Help)
        .text_color(t.color("muted-foreground"))
        .child(format!("{} \u{b7}", when(receipt.received_at, cx)))
        .child(state_chip(receipt.id.clone(), receipt.state.key(), cx))
}

/// Quiet words, where a part has nothing to show.
#[derive(IntoElement)]
struct Quiet(&'static str);

impl RenderOnce for Quiet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        quiet(self.0, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_says_which_forms_it_reports() {
        let forms = |id| forms_at(place_of(id).expect("a place")).len();
        assert_eq!((forms(COUNTRY), forms("bong"), forms("bong/amber-creek")), (0, 1, 6));
    }

    #[test]
    fn a_site_with_no_position_says_what_the_map_frames() {
        let said = |id| note(place_of(id).expect("a place"));
        assert!(said("bong/tern-landing").is_some_and(|note| note.contains("Bong")));
        assert_eq!(said("bong/amber-creek"), None);
    }
}
