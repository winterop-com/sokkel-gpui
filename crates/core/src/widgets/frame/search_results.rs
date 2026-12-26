//! The page with the results of a search (after sokkel-ui's `SearchResults`, which has no spec). The query is above all
//! the matches, which are in groups by kind, with the facets beside them.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Entity, Role, SharedString, Window, div, prelude::*, px};

use super::search::{group_heading, result_body};
use crate::widgets::values::Change;
use crate::{
    Breakpoint, Button, Checkbox, GroupLabel, InputState, PageState, SearchChosen, SearchFacet, SearchField,
    SearchGroup, SearchHit, TextExt, TextRole, Tokens, col, focus, focus_outline, phrase, probe, ring, row, tokens,
    word,
};

/// The page's own width from which its facets stand beside the results.
const BESIDE: f32 = 768.0;

type Actions = Rc<dyn Fn(&SearchHit, &mut Window, &mut App) -> AnyElement>;

/// The state of the search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchAnswer {
    Loading,
    #[default]
    Done,
    Failed,
}

/// The page of results. The app keeps the query in an [`InputState`], does the search, and gives the results after the
/// facets apply, such as with [`crate::filter_groups`].
#[derive(IntoElement)]
pub struct SearchResults {
    id: ElementId,
    query: Entity<InputState>,
    groups: Vec<SearchGroup>,
    facets: Vec<SearchFacet>,
    chosen: SearchChosen,
    choose: Option<Change<SearchChosen>>,
    total: Option<usize>,
    open: Option<Change<SearchHit>>,
    more: Option<Rc<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>>,
    loading_more: bool,
    actions: Option<Actions>,
    placeholder: Option<SharedString>,
    empty: Option<SharedString>,
    answer: SearchAnswer,
    shortcut: bool,
}

impl SearchResults {
    pub fn new(
        id: impl Into<ElementId>,
        query: &Entity<InputState>,
        groups: impl IntoIterator<Item = SearchGroup>,
    ) -> Self {
        Self {
            id: id.into(),
            query: query.clone(),
            groups: groups.into_iter().collect(),
            facets: Vec::new(),
            chosen: SearchChosen::default(),
            choose: None,
            total: None,
            open: None,
            more: None,
            loading_more: false,
            actions: None,
            placeholder: None,
            empty: None,
            answer: SearchAnswer::default(),
            shortcut: true,
        }
    }

    /// The facets, with a count for each value, such as from [`crate::count_facets`].
    pub fn facets(mut self, facets: impl IntoIterator<Item = SearchFacet>) -> Self {
        self.facets = facets.into_iter().collect();
        self
    }

    /// The chosen values of the facets. The app controls them.
    pub fn chosen(mut self, chosen: SearchChosen) -> Self {
        self.chosen = chosen;
        self
    }

    pub fn on_chosen_change(mut self, choose: impl Fn(&SearchChosen, &mut Window, &mut App) + 'static) -> Self {
        self.choose = Some(Rc::new(choose));
        self
    }

    /// The number of all matches, if the list does not show them all.
    pub fn total(mut self, total: impl Into<Option<usize>>) -> Self {
        self.total = total.into();
        self
    }

    pub fn on_open(mut self, open: impl Fn(&SearchHit, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Asks for more results, from a button below the list.
    pub fn on_more(mut self, more: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.more = Some(Rc::new(more));
        self
    }

    pub fn loading_more(mut self, loading: bool) -> Self {
        self.loading_more = loading;
        self
    }

    /// Controls at the end of a result, such as a menu.
    pub fn actions<E: IntoElement>(
        mut self,
        actions: impl Fn(&SearchHit, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.actions = Some(Rc::new(move |hit, window, cx| {
            actions(hit, window, cx).into_any_element()
        }));
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The text when there are no results, in place of the library's own words.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }

    /// Whether the results are already those of the query.
    pub fn answer(mut self, answer: SearchAnswer) -> Self {
        self.answer = answer;
        self
    }

    /// Whether `/` moves the focus to its field from any place in the window.
    pub fn shortcut(mut self, shortcut: bool) -> Self {
        self.shortcut = shortcut;
        self
    }
}

impl RenderOnce for SearchResults {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (width, ruler) = crate::parts::own_width(self.id.clone(), window, cx);
        let beside = width.map_or(window.viewport_size().width >= Breakpoint::Md.width(&t), |width| {
            width >= px(BESIDE)
        });
        let query: SharedString = self.query.read(cx).value().trim().to_owned().into();
        let listed: usize = self.groups.iter().map(|group| group.results.len()).sum();
        let all = self
            .total
            .unwrap_or_else(|| self.groups.iter().map(SearchGroup::all).sum());
        let placeholder = self
            .placeholder
            .unwrap_or_else(|| word(cx, "searchResults.placeholder"));
        let counted = self.answer != SearchAnswer::Failed && (listed > 0 || self.answer == SearchAnswer::Done);
        let head = row()
            .flex_wrap()
            .gap_x(px(16.0))
            .gap_y(px(8.0))
            .child(
                div().w_full().max_w(px(576.0)).child(
                    SearchField::new(&self.query)
                        .placeholder(placeholder)
                        .shortcut(self.shortcut),
                ),
            )
            .when(counted, |head| {
                head.child(
                    div()
                        .text_role(&t, TextRole::Body)
                        .tabular()
                        .text_color(t.color("muted-foreground"))
                        .child(phrase(cx, "searchResults.count", &[("total", all.into())])),
                )
            });

        let facets: Vec<_> = self
            .facets
            .into_iter()
            .filter(|facet| !facet.values.is_empty())
            .collect();
        let side = (!facets.is_empty()).then(|| {
            let lists = facets
                .into_iter()
                .map(|facet| facet_list(facet, &self.chosen, self.choose.clone(), beside, &t));
            col()
                .id("facets")
                .role(Role::Complementary)
                .aria_label(word(cx, "searchResults.facets"))
                .min_w_0()
                .gap(px(16.0))
                .when(beside, |side| side.flex_none().w(px(224.0)))
                .children(lists)
                .into_any_element()
        });

        let mut found: Vec<AnyElement> = Vec::new();
        if listed == 0 {
            found.push(match self.answer {
                SearchAnswer::Loading => PageState::loading("loading").into_any_element(),
                _ => {
                    let words = if self.answer == SearchAnswer::Failed {
                        word(cx, "searchResults.failed")
                    } else {
                        self.empty
                            .clone()
                            .unwrap_or_else(|| phrase(cx, "searchResults.empty", &[("query", query.clone().into())]))
                    };
                    row()
                        .justify_center()
                        .py(px(40.0))
                        .text_role(&t, TextRole::Body)
                        .text_color(t.color("muted-foreground"))
                        .child(words)
                        .into_any_element()
                }
            });
        }
        for group in self.groups.iter().filter(|group| !group.results.is_empty()) {
            let rows: Vec<_> = group
                .results
                .iter()
                .map(|result| {
                    let hit = SearchHit {
                        kind: group.kind.clone(),
                        result: result.clone(),
                    };
                    let actions = self.actions.as_ref().map(|actions| actions(&hit, window, cx));
                    HitRow {
                        hit,
                        query: query.clone(),
                        open: self.open.clone(),
                        actions,
                    }
                })
                .collect();
            found.push(
                col()
                    .id(group.kind.clone())
                    .role(Role::Group)
                    .aria_label(group.title.clone())
                    .gap(px(4.0))
                    .child(group_heading(group, &t).px(px(8.0)))
                    .child(col().children(rows))
                    .into_any_element(),
            );
        }
        if let Some(more) = self.more.filter(|_| listed > 0) {
            found.push(
                row()
                    .justify_center()
                    .child(
                        Button::new("more", word(cx, "searchResults.more"))
                            .outline()
                            .busy(self.loading_more)
                            .on_click(move |event, window, cx| more(event, window, cx)),
                    )
                    .into_any_element(),
            );
        }
        col()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .gap(px(16.0))
            .child(ruler)
            .child(head)
            .child(
                div()
                    .flex()
                    .when(!beside, |body| body.flex_col())
                    .min_w_0()
                    .gap(px(24.0))
                    .children(side)
                    .child(col().flex_1().min_w_0().gap(px(20.0)).children(found)),
            )
    }
}

/// A facet's values as a column of checkboxes, or as framed chips side by side where it is narrow.
fn facet_list(
    facet: SearchFacet,
    chosen: &SearchChosen,
    choose: Option<Change<SearchChosen>>,
    beside: bool,
    t: &Tokens,
) -> impl IntoElement + use<> {
    let values: Vec<_> = facet
        .values
        .iter()
        .map(|value| {
            let on = chosen.has(&facet.id, &value.value);
            let toggled = chosen.clone().toggled(facet.id.clone(), value.value.clone());
            let choose = choose.clone();
            let toggle = Rc::new(move |window: &mut Window, cx: &mut App| {
                if let Some(choose) = &choose {
                    choose(&toggled, window, cx);
                }
            });
            let count = div()
                .flex_none()
                .text_role(t, TextRole::Xs)
                .tabular()
                .text_color(t.color("faint"))
                .child(value.count.to_string());
            let edge = if beside {
                gpui::transparent_black()
            } else {
                t.color("border")
            };
            let hover = t.color("hover");
            row()
                .id(value.value.clone())
                .min_w_0()
                .gap(px(if beside { 10.0 } else { 8.0 }))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(t.radius("control"))
                .border_1()
                .border_color(edge)
                .hover(move |value| value.bg(hover))
                .cursor_pointer()
                .on_click({
                    let toggle = toggle.clone();
                    move |_, window, cx| toggle(window, cx)
                })
                .child(
                    Checkbox::new(value.value.clone(), value.label.clone())
                        .checked(on)
                        .on_change(move |_, window, cx| toggle(window, cx)),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .when(beside, |label| label.flex_1())
                        .text_role(t, TextRole::Body)
                        .when(value.count == 0 && !on, |label| label.text_color(t.color("faint")))
                        .child(value.label.clone()),
                )
                .child(count)
        })
        .collect();
    let list = div()
        .id(facet.id)
        .role(Role::Group)
        .aria_label(facet.title.clone())
        .flex()
        .min_w_0();
    let title = div()
        .w_full()
        .pb(px(2.0))
        .when(beside, |title| title.px(px(8.0)))
        .child(GroupLabel::new(facet.title));
    if beside {
        list.flex_col().gap(px(2.0)).child(title).children(values)
    } else {
        list.flex_wrap().gap(px(6.0)).child(title).children(values)
    }
}

/// A result's row, which opens it.
#[derive(IntoElement)]
struct HitRow {
    hit: SearchHit,
    query: SharedString,
    open: Option<Change<SearchHit>>,
    actions: Option<AnyElement>,
}

impl RenderOnce for HitRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.hit.result.id.clone();
        let own = focus(id.clone(), window, cx);
        let radius = t.length("radius-md");
        let name = self.hit.result.title.clone();
        let body = result_body(&self.hit.result, &self.query, true, false, &t, window, cx);
        let hover = t.color("hover");
        let (open, hit) = (self.open, self.hit);
        row()
            .id(id)
            .min_w_0()
            .gap(px(4.0))
            .rounded(radius)
            .hover(move |row| row.bg(hover))
            .child(
                row()
                    .id("open")
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .px(px(8.0))
                    .py(px(8.0))
                    .rounded(radius)
                    .cursor_pointer()
                    .text_role(&t, TextRole::Body)
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .when(own.visible, |row| row.child(ring(focus_outline(&t), radius, px(0.0))))
                    .on_click(move |_, window, cx| {
                        if let Some(open) = &open {
                            open(&hit, window, cx);
                        }
                    })
                    .child(body)
                    .child(probe(name)),
            )
            .children(self.actions.map(|actions| row().flex_none().pr(px(4.0)).child(actions)))
    }
}
