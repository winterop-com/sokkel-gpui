//! The tracks that a console monitors, as one list (sokkel-design `parts/track-roster`).

use std::rc::Rc;

use gpui::{App, ElementId, ImageSource, SharedString, Window, div, prelude::*, px};

use super::{TrackCard, TrackGlyph, TrackGlyphSize, TrackKind, TrackState, affiliation_name};
use crate::{
    Cell, Column, Filter, FilterBar, FilterField, FilterType, FilterValue, FreshnessThresholds, Lead, SelectOption,
    Sort, Table, TableGroup, Tokens, TrackAffiliation, filter_rows, tokens, word,
};

/// One track in a roster: the data for its card.
#[derive(Clone)]
pub struct RosterTrack {
    pub id: SharedString,
    pub name: SharedString,
    pub kind: TrackKind,
    pub affiliation: TrackAffiliation,
    /// The code after the name. The default is the id.
    pub code: Option<SharedString>,
    pub heading: Option<f32>,
    pub thumbnail: Option<ImageSource>,
    pub states: Vec<TrackState>,
    pub detail: Option<SharedString>,
    /// The time of the last data from the track, in milliseconds since the epoch.
    pub updated_at: Option<i64>,
}

impl RosterTrack {
    pub fn new(
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        kind: TrackKind,
        affiliation: TrackAffiliation,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            affiliation,
            code: None,
            heading: None,
            thumbnail: None,
            states: Vec::new(),
            detail: None,
            updated_at: None,
        }
    }

    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn heading(mut self, degrees: impl Into<Option<f32>>) -> Self {
        self.heading = degrees.into();
        self
    }

    pub fn thumbnail(mut self, picture: impl Into<ImageSource>) -> Self {
        self.thumbnail = Some(picture.into());
        self
    }

    pub fn states(mut self, states: impl IntoIterator<Item = impl Into<TrackState>>) -> Self {
        self.states = states.into_iter().map(Into::into).collect();
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn updated_at(mut self, at: impl Into<Option<i64>>) -> Self {
        self.updated_at = at.into();
        self
    }

    fn shown_code(&self) -> SharedString {
        self.code.clone().unwrap_or_else(|| self.id.clone())
    }
}

/// An affiliation as filters and folded groups name it.
fn affiliation_key(affiliation: TrackAffiliation) -> &'static str {
    affiliation.token().trim_start_matches("track-")
}

fn kind_key(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Vessel => "vessel",
        TrackKind::Aircraft => "aircraft",
        TrackKind::Vehicle => "vehicle",
        TrackKind::Sensor => "sensor",
        TrackKind::Satellite => "satellite",
        TrackKind::Other => "other",
    }
}

/// The filter fields of a roster, for an app that controls its filters. They are the affiliation, the kinds in the list
/// and, if a track has one, the states.
pub fn track_filter_fields(tracks: &[RosterTrack], t: &Tokens, cx: &App) -> Vec<FilterField<RosterTrack>> {
    let affiliations = TrackAffiliation::ALL
        .map(|each| SelectOption::new(affiliation_key(each), affiliation_name(each, cx)).dot(t.color(each.token())));
    let kinds = TrackKind::ALL
        .into_iter()
        .filter(|kind| tracks.iter().any(|track| track.kind == *kind))
        .map(|kind| SelectOption {
            lead: Lead::picture(move || TrackGlyph::new(kind).size(TrackGlyphSize::Sm)),
            ..SelectOption::new(kind_key(kind), kind.name(cx))
        });
    let mut states: Vec<SharedString> = tracks
        .iter()
        .flat_map(|track| track.states.iter().map(|state| state.label.clone()))
        .collect();
    states.sort();
    states.dedup();
    let mut fields = vec![
        FilterField::new(
            "affiliation",
            word(cx, "trackRoster.affiliation"),
            FilterType::Set,
            |track: &RosterTrack| FilterValue::Text(affiliation_key(track.affiliation).into()),
        )
        .options(affiliations),
        FilterField::new(
            "kind",
            word(cx, "trackRoster.kind"),
            FilterType::Set,
            |track: &RosterTrack| FilterValue::Text(kind_key(track.kind).into()),
        )
        .options(kinds),
    ];
    if !states.is_empty() {
        let of = |track: &RosterTrack| FilterValue::Set(track.states.iter().map(|state| state.label.clone()).collect());
        fields.push(FilterField::new("state", word(cx, "trackRoster.state"), FilterType::Set, of).options(states));
    }
    fields
}

/// A change of a track's affiliation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AffiliationChange {
    pub track: SharedString,
    pub affiliation: TrackAffiliation,
}

type Judge = Rc<dyn Fn(&AffiliationChange, &mut Window, &mut App)>;
type Folded = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;
type Sorted = Rc<dyn Fn(&Option<Sort>, &mut Window, &mut App)>;
type Filtered = Rc<dyn Fn(&[Filter], &mut Window, &mut App)>;

/// Track cards in groups below the heads of their affiliations, with friend first. A search, filters and a sort menu
/// are above them. The map beside the roster has the same selected track.
#[derive(IntoElement)]
pub struct TrackRoster {
    id: ElementId,
    label: SharedString,
    tracks: Vec<RosterTrack>,
    selected: Option<SharedString>,
    select: Option<Rc<dyn Fn(&SharedString, &mut Window, &mut App)>>,
    judge: Option<Judge>,
    now: Option<i64>,
    freshness: FreshnessThresholds,
    filters: Option<Vec<Filter>>,
    default_filters: Vec<Filter>,
    filtered: Option<Filtered>,
    sort: Option<Option<Sort>>,
    default_sort: Option<Sort>,
    sorted: Option<Sorted>,
    folded: Option<Vec<SharedString>>,
    default_folded: Vec<SharedString>,
    fold: Option<Folded>,
    framed: bool,
}

impl TrackRoster {
    /// `label` is the name of the list for a screen reader.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        tracks: impl IntoIterator<Item = RosterTrack>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tracks: tracks.into_iter().collect(),
            selected: None,
            select: None,
            judge: None,
            now: None,
            freshness: FreshnessThresholds::default(),
            filters: None,
            default_filters: Vec::new(),
            filtered: None,
            sort: None,
            default_sort: Some(Sort::up("name")),
            sorted: None,
            folded: None,
            default_folded: Vec::new(),
            fold: None,
            framed: true,
        }
    }

    /// The id of the selected track. A track that the user selects in another place scrolls into view, and its group
    /// opens.
    pub fn selected(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.selected = id.into();
        self
    }

    /// Called with the id of the track that the user presses.
    pub fn on_select(mut self, select: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// Makes the affiliation of each card a menu. Called with the id of the track and the new affiliation.
    pub fn on_affiliation_change(
        mut self,
        change: impl Fn(&AffiliationChange, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.judge = Some(Rc::new(change));
        self
    }

    /// The current time for the freshness of every card. The default is the shared clock.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    pub fn thresholds(mut self, thresholds: FreshnessThresholds) -> Self {
        self.freshness = thresholds;
        self
    }

    /// The filters on [`track_filter_fields`]. The app controls them.
    pub fn filters(mut self, filters: impl IntoIterator<Item = Filter>) -> Self {
        self.filters = Some(filters.into_iter().collect());
        self
    }

    pub fn default_filters(mut self, filters: impl IntoIterator<Item = Filter>) -> Self {
        self.default_filters = filters.into_iter().collect();
        self
    }

    pub fn on_filters_change(mut self, change: impl Fn(&[Filter], &mut Window, &mut App) + 'static) -> Self {
        self.filtered = Some(Rc::new(change));
        self
    }

    /// The order, when the app controls it: by `name`, `affiliation`, `kind` or `updated`, with the newest data first.
    pub fn sort(mut self, sort: impl Into<Option<Sort>>) -> Self {
        self.sort = Some(sort.into());
        self
    }

    /// The order at the start. The default is by name.
    pub fn default_sort(mut self, sort: impl Into<Option<Sort>>) -> Self {
        self.default_sort = sort.into();
        self
    }

    pub fn on_sort(mut self, change: impl Fn(&Option<Sort>, &mut Window, &mut App) + 'static) -> Self {
        self.sorted = Some(Rc::new(change));
        self
    }

    /// The folded affiliations, when the app controls them: `friend`, `hostile`, `neutral`, `unknown`, `pending`.
    pub fn folded_groups<I: Into<SharedString>>(mut self, keys: impl IntoIterator<Item = I>) -> Self {
        self.folded = Some(keys.into_iter().map(Into::into).collect());
        self
    }

    pub fn default_folded_groups<I: Into<SharedString>>(mut self, keys: impl IntoIterator<Item = I>) -> Self {
        self.default_folded = keys.into_iter().map(Into::into).collect();
        self
    }

    pub fn on_fold(mut self, fold: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.fold = Some(Rc::new(fold));
        self
    }

    /// Removes its own frame, for a panel that draws one.
    pub fn unframed(mut self) -> Self {
        self.framed = false;
        self
    }
}

/// Which track was pressed in the list itself, to tell it from one picked elsewhere.
#[derive(Default)]
struct Picks {
    pressed: Option<SharedString>,
    selected: Option<SharedString>,
}

impl Picks {
    fn follow(&mut self, selected: &Option<SharedString>) {
        if self.selected == *selected {
            return;
        }
        self.selected = selected.clone();
        if self.pressed != self.selected {
            self.pressed = None;
        }
    }
}

impl RenderOnce for TrackRoster {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let first = self.default_filters;
        let own = window.use_keyed_state((self.id.clone(), "filters"), cx, |_, _| first);
        let picks = window.use_keyed_state((self.id.clone(), "picks"), cx, |_, _| Picks::default());
        picks.update(cx, |picks, _| picks.follow(&self.selected));
        let held = self.filters.is_some();
        let filters = self.filters.unwrap_or_else(|| own.read(cx).clone());
        let fields = Rc::new(track_filter_fields(&self.tracks, &t, cx));
        let shown: Vec<RosterTrack> = filter_rows(&self.tracks, &filters, &fields)
            .into_iter()
            .cloned()
            .collect();

        let heard = self.filtered;
        let bar = FilterBar::new("filter-bar", fields)
            .filters(filters)
            .on_change(move |next, window, cx| {
                if !held {
                    own.update(cx, |own, cx| {
                        *own = next.to_vec();
                        cx.notify();
                    });
                }
                if let Some(heard) = &heard {
                    heard(next, window, cx);
                }
            });

        let (judge, now, freshness) = (self.judge, self.now, self.freshness);
        let card = move |track: &RosterTrack, _: &mut Window, _: &mut App| {
            let mut card = TrackCard::new(track.id.clone(), track.name.clone(), track.kind, track.affiliation)
                .code(track.shown_code())
                .heading(track.heading)
                .thumbnail(track.thumbnail.clone())
                .states(track.states.clone())
                .detail(track.detail.clone())
                .updated_at(track.updated_at)
                .now(now)
                .thresholds(freshness)
                .unframed();
            if let Some(judge) = judge.clone() {
                let id = track.id.clone();
                card = card.on_affiliation_change(move |to, window, cx| {
                    let change = AffiliationChange {
                        track: id.clone(),
                        affiliation: *to,
                    };
                    judge(&change, window, cx);
                });
            }
            Cell::element(div().w_full().py(px(6.0)).child(card))
        };
        // the last three stand only in the sort menu
        let columns = [
            Column::drawn("name", word(cx, "trackRoster.name"), card)
                .share(px(0.0), 1.0)
                .sort(|track: &RosterTrack| SharedString::from(track.name.to_lowercase())),
            Column::new("affiliation", word(cx, "trackRoster.affiliation"), |_| "")
                .sort(|track: &RosterTrack| track.affiliation as usize)
                .hidden(),
            Column::new("kind", word(cx, "trackRoster.kind"), |_| "")
                .sort(|track: &RosterTrack| track.kind as usize)
                .hidden(),
            Column::new("updated", word(cx, "trackRoster.freshest"), |_| "")
                .sort(|track: &RosterTrack| track.updated_at.map(|at| -at))
                .hidden(),
        ]
        .map(|column| column.always().fixed());
        let groups = TrackAffiliation::ALL
            .map(|each| TableGroup::new(affiliation_key(each), affiliation_name(each, cx)).dot(t.color(each.token())));

        // one pressed here is in view already
        let elsewhere = self
            .selected
            .clone()
            .filter(|id| picks.read(cx).pressed.as_ref() != Some(id));
        let mut table = Table::new(self.id, self.label, shown, |track| track.id.clone(), columns)
            .list()
            .no_heads()
            .auto_rows()
            .stack_below(None)
            .min_width(None)
            .fixed_columns()
            .named(|track| track.name.clone())
            .search_by(|track| format!("{} {}", track.name, track.shown_code()))
            .search_words(word(cx, "trackRoster.search"))
            .toolbar(bar)
            .default_sort(self.default_sort)
            .group_by(|track| affiliation_key(track.affiliation))
            .groups(groups)
            .default_folded_groups(self.default_folded)
            .opened(self.selected)
            .reveal(elsewhere)
            .empty(word(cx, "trackRoster.empty"));
        if let Some(select) = self.select {
            table = table.on_open(move |track, window, cx| {
                picks.update(cx, |picks, _| picks.pressed = Some(track.id.clone()));
                select(&track.id, window, cx);
            });
        }
        if let Some(sort) = self.sort {
            table = table.sort(sort);
        }
        if let Some(sorted) = self.sorted {
            table = table.on_sort(move |sort, window, cx| sorted(sort, window, cx));
        }
        if let Some(folded) = self.folded {
            table = table.folded_groups(folded);
        }
        if let Some(fold) = self.fold {
            table = table.on_fold(move |keys, window, cx| fold(keys, window, cx));
        }
        if !self.framed {
            table = table.unframed();
        }
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_counts_until_another_is_picked() {
        let id = |id: &'static str| Some(SharedString::from(id));
        let mut picks = Picks {
            pressed: id("a"),
            selected: None,
        };
        picks.follow(&None);
        picks.follow(&id("a"));
        assert_eq!(picks.pressed, id("a"), "in view where it was pressed");
        picks.follow(&id("b"));
        picks.follow(&id("a"));
        assert_eq!(picks.pressed, None, "picked on the map");
    }
}
