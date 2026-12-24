use std::time::Duration;

use gpui::{AnyView, App, AppContext as _, Context, Entity, IntoElement, Render, Window, div, prelude::*, px};
use sokkel_gpui::{
    DescriptionList, Fact, IconButton, InputState, PersonAvatar, Search, SearchAnswer, SearchChosen, SearchFacet,
    SearchGroup, SearchResult, SearchResults, TextExt, TextRole, Weight, col, count_facets, filter_groups, icons,
    query_words, tokens,
};

use crate::{Story, page, still};

fn everything() -> Vec<SearchGroup> {
    let job = |id: &'static str, title: &'static str, detail: &'static str, meta: &'static str, project| {
        SearchResult::new(id, title)
            .detail(Some(detail.into()))
            .meta(Some(meta.into()))
            .icon(icons::WORKFLOW)
            .facet("project", project)
    };
    let person = |id: &'static str, title: &'static str, detail: &'static str| {
        SearchResult::new(id, title)
            .detail(Some(detail.into()))
            .artwork(move |_, _| PersonAvatar::new(title).fit(px(32.0), px(12.0)))
            .round()
    };
    vec![
        SearchGroup::new(
            "jobs",
            "Jobs",
            [
                job(
                    "export",
                    "Nightly export",
                    "The harbor's orders, every night",
                    "Active",
                    "harbor",
                ),
                job(
                    "import",
                    "Import orders",
                    "From the harbor desk, each hour",
                    "Active",
                    "atlas",
                ),
                job(
                    "tides",
                    "Tide tables",
                    "The harbor's levels for a week",
                    "Paused",
                    "harbor",
                ),
            ],
        ),
        SearchGroup::new(
            "people",
            "People",
            [
                person("ada", "Ada Harbor", "Operations"),
                person("grace", "Grace Holm", "Harbor desk"),
            ],
        ),
    ]
}

/// The results that hold every word of a query, as an app's own search would answer it.
fn found(query: &str) -> Vec<SearchGroup> {
    let words = query_words(query);
    let mut groups = everything();
    for group in &mut groups {
        group.results.retain(|result| {
            let text = format!("{} {}", result.title, result.detail.clone().unwrap_or_default()).to_lowercase();
            words.iter().all(|word| text.contains(word.as_str()))
        });
    }
    groups
}

/// Answers after a second, and never where it is asked for "down".
fn search(id: &'static str) -> Search {
    Search::new(id, |query, cx| {
        let (query, timer) = (query.clone(), cx.background_executor().timer(Duration::from_secs(1)));
        cx.spawn(async move |_| {
            timer.await;
            match query.as_ref() {
                "down" => Err(anyhow::anyhow!("no answer")),
                query => {
                    let mut groups = found(query);
                    if let Some(jobs) = groups.first_mut().filter(|jobs| jobs.results.len() == 3) {
                        jobs.total = Some(12);
                    }
                    Ok(groups)
                }
            }
        })
    })
    .placeholder("Search the desk")
    .default_open(true)
    .on_see_all(|_, _, _| {})
}

fn plain(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    div().w(px(256.0)).child(search("plain"))
}

fn previewed(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    div().w(px(320.0)).child(search("previewed").preview(|hit, window, cx| {
        let t = tokens(window, cx);
        let facts = [
            Fact::new("Kind", hit.kind.clone()),
            Fact::new("State", hit.result.meta.clone().unwrap_or("Here".into())),
        ];
        Some(
            col()
                .gap(px(12.0))
                .text_role(&t, TextRole::Body)
                .child(div().weight(&t, Weight::Medium).child(hit.result.title.clone()))
                .child(DescriptionList::new(facts)),
        )
    }))
}

struct Results {
    query: Entity<InputState>,
    chosen: SearchChosen,
    answer: SearchAnswer,
}

impl Render for Results {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let groups = if self.answer == SearchAnswer::Done {
            found(&self.query.read(cx).value())
        } else {
            Vec::new()
        };
        let facets = count_facets(&groups, [SearchFacet::new("project", "Project")], &self.chosen, "Kind");
        let facets = if groups.iter().all(|group| group.results.is_empty()) {
            Vec::new()
        } else {
            facets
        };
        page().child(
            SearchResults::new("results", &self.query, filter_groups(&groups, &self.chosen))
                .facets(facets)
                .chosen(self.chosen.clone())
                .on_chosen_change(cx.listener(|this, chosen: &SearchChosen, _, cx| {
                    this.chosen = chosen.clone();
                    cx.notify();
                }))
                .answer(self.answer)
                .on_open(|_, _, _| {})
                .on_more(|_, _, _| {})
                .empty("No job and nobody here goes by that.")
                .actions(|_, _, _| IconButton::new("more", icons::ELLIPSIS, "More")),
        )
    }
}

fn results(answer: SearchAnswer, query: &'static str, window: &mut Window, cx: &mut App) -> AnyView {
    let query = cx.new(|cx| InputState::new(window, cx).default_value(query));
    cx.new(|_| Results {
        query,
        chosen: SearchChosen::default(),
        answer,
    })
    .into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("search", "", (640.0, 480.0), |_, cx| still(cx, plain))
            .light_only()
            .act("waiting", |s| {
                s.type_text("har");
                s.advance(Duration::from_millis(400));
            })
            .act("found", |s| {
                s.type_text("harbor");
                s.advance(Duration::from_secs(2));
                s.keys("down");
            })
            .act("words", |s| {
                s.type_text("orders har");
                s.advance(Duration::from_secs(2));
            })
            .act("failed", |s| {
                s.type_text("down");
                s.advance(Duration::from_secs(2));
            })
            .act("empty", |s| {
                s.type_text("xyzzy");
                s.advance(Duration::from_secs(2));
            }),
        Story::new("search", "preview", (820.0, 420.0), |_, cx| still(cx, previewed))
            .light_only()
            .act("found", |s| {
                s.type_text("harbor");
                s.advance(Duration::from_secs(2));
                s.keys("down down");
            }),
        Story::new("search results", "", (900.0, 520.0), |window, cx| {
            results(SearchAnswer::Done, "harbor", window, cx)
        })
        .act("narrowed", |s| s.click("atlas")),
        Story::new("search results", "narrow", (390.0, 680.0), |window, cx| {
            results(SearchAnswer::Done, "harbor", window, cx)
        })
        .phone()
        .light_only(),
        Story::new("search results", "loading", (640.0, 360.0), |window, cx| {
            results(SearchAnswer::Loading, "harbor", window, cx)
        })
        .light_only(),
        Story::new("search results", "empty", (640.0, 240.0), |window, cx| {
            results(SearchAnswer::Done, "xyzzy", window, cx)
        })
        .light_only(),
    ]
}
