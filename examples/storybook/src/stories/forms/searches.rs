use std::time::Duration;

use gpui::{AnyView, App, Context, Render, Window, prelude::*, px};
use sokkel_gpui::{
    ChoicesField, Fielded as _, SearchAsk, SearchPage, SearchSource, Select, SelectField, SelectOption, col, icons,
};

use crate::{Story, page};

const PEOPLE: [(&str, &str); 6] = [
    ("ada", "Ada Berg"),
    ("grace", "Grace Lind"),
    ("linus", "Linus Dahl"),
    ("margaret", "Margaret Holm"),
    ("harbor", "The harbor team"),
    ("juniper", "The juniper team"),
];

/// Answers after a second, three at a time, and never for `down`.
fn people(ask: SearchAsk, cx: &mut App) -> gpui::Task<gpui::Result<SearchPage<SelectOption>>> {
    let query = ask.query.to_lowercase();
    let found: Vec<_> = PEOPLE
        .iter()
        .filter(|(_, name)| name.to_lowercase().contains(&query))
        .map(|(id, name)| SelectOption::new(*id, *name).icon(icons::USER).detail(*id))
        .collect();
    let from: usize = ask.from.and_then(|from| from.parse().ok()).unwrap_or(0);
    let timer = cx.background_executor().timer(Duration::from_secs(1));
    cx.spawn(async move |_| {
        timer.await;
        if query == "down" {
            return Err(std::io::Error::other("no answer").into());
        }
        let next = (from + 3 < found.len()).then(|| (from + 3).to_string().into());
        Ok(SearchPage {
            items: found.into_iter().skip(from).take(3).collect(),
            next,
        })
    })
}

const LONG: Duration = Duration::from_secs(2);

struct Owner(Option<SelectOption>);

impl Render for Owner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pick = cx.listener(|this, option: &SelectOption, _, cx| {
            this.0 = Some(option.clone());
            cx.notify();
        });
        page().child(
            col()
                .w(px(320.0))
                .gap(px(20.0))
                .child(
                    SelectField::new("owner", "Owner", Vec::<SelectOption>::new())
                        .placeholder("Choose")
                        .codes()
                        .chosen(self.0.clone())
                        .search(SearchSource::asked(people), pick),
                )
                .child(
                    Select::new("project", "Project", Vec::<SelectOption>::new())
                        .full()
                        .placeholder("Choose")
                        .search(
                            SearchSource::held(["harbor", "juniper", "larkspur"].map(SelectOption::from)),
                            |_, _, _| {},
                        ),
                ),
        )
    }
}

struct Reviewers(Vec<SelectOption>);

impl Render for Reviewers {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let change = cx.listener(|this, chosen: &[SelectOption], _, cx| {
            this.0 = chosen.to_vec();
            cx.notify();
        });
        page().child(
            col().w(px(320.0)).child(
                ChoicesField::new("reviewers", "Reviewers", SearchSource::asked(people))
                    .help("Each is told when a run fails.")
                    .value(self.0.clone())
                    .on_change(change)
                    .on_create(|name, cx| {
                        let made = SelectOption::new(name.to_lowercase(), name.clone());
                        let refused = name.contains("!");
                        let timer = cx.background_executor().timer(Duration::from_secs(1));
                        cx.spawn(async move |_| {
                            timer.await;
                            if refused {
                                return Err(std::io::Error::other("no such name").into());
                            }
                            Ok(made)
                        })
                    }),
            ),
        )
    }
}

pub fn stories() -> Vec<Story> {
    fn reviewers(_: &mut Window, cx: &mut App) -> AnyView {
        let chosen = [
            ("ada", "Ada Berg"),
            ("margaret", "Margaret Holm"),
            ("harbor", "The harbor team"),
        ];
        cx.new(|_| Reviewers(chosen.map(|(id, name)| SelectOption::new(id, name)).into()))
            .into()
    }
    fn owner(_: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Owner(Some(SelectOption::new("grace", "Grace Lind").icon(icons::USER))))
            .into()
    }
    vec![
        Story::new("Search list", "Asked", (368.0, 440.0), owner)
            .act("waiting", |s| {
                s.click("Owner");
                s.advance(Duration::from_millis(900));
            })
            .act("listed", |s| {
                s.click("Owner");
                s.advance(LONG);
                s.advance(LONG);
            })
            .act("failed", |s| {
                s.click("Owner");
                s.type_text("down");
                s.advance(LONG);
            })
            .act("empty", |s| {
                s.click("Owner");
                s.type_text("larkspur");
                s.advance(LONG);
            })
            .act("held", |s| {
                s.click("Project");
                s.type_text("ju");
            }),
        Story::new("Search list", "Several", (368.0, 480.0), reviewers)
            .act("listed", |s| {
                s.click("Reviewers");
                s.advance(LONG);
            })
            .act("removed", |s| {
                s.keys("tab");
                s.keys("backspace");
            })
            .act("offers", |s| {
                s.click("Reviewers");
                s.type_text("Kelda");
                s.advance(LONG);
            })
            .act("made", |s| {
                s.click("Reviewers");
                s.type_text("Kelda");
                s.advance(LONG);
                s.keys("enter");
                s.advance(LONG);
                s.advance(LONG);
            })
            .act("not made", |s| {
                s.click("Reviewers");
                s.type_text("Kelda!");
                s.advance(LONG);
                s.keys("enter");
                s.advance(LONG);
            }),
    ]
}
