use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    CellSave, Day, DescriptionList, Fact, InlineEdit, InlineValue, PageHeader, SavedView, SavedViews, TermWidth,
};

use crate::{Story, page};

struct Job {
    name: SharedString,
    owner: SharedString,
    retries: Option<f64>,
    at: Option<SharedString>,
    from: Option<Day>,
    about: SharedString,
}

impl Render for Job {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        fn put<V: Clone + 'static>(
            cx: &Context<Job>,
            put: fn(&mut Job, V),
        ) -> impl Fn(&V, &mut Window, &mut App) + use<V> {
            let job = cx.weak_entity();
            move |value, _, cx| {
                job.update(cx, |job, cx| {
                    put(job, value.clone());
                    cx.notify();
                })
                .ok();
            }
        }
        let title = InlineEdit::text("name", "Name", self.name.clone())
            .title()
            .check(|name| name.trim().is_empty().then_some("A job needs a name."))
            .on_save(put(cx, |job, name| job.name = name));
        let people = [("ada", "Ada Berg"), ("grace", "Grace Lind"), ("linus", "Linus Dahl")];
        let facts = [
            Fact::edit(
                "Owner",
                InlineEdit::choice("owner", "Owner", self.owner.clone(), people)
                    .on_save(put(cx, |job, owner| job.owner = owner)),
            ),
            Fact::edit(
                "Retries",
                InlineEdit::number("retries", "Retries", self.retries)
                    .check(|retries| retries.filter(|n| *n > 10.0).map(|_| "Ten at the most."))
                    .on_save(put(cx, |job, retries| job.retries = retries)),
            ),
            Fact::edit(
                "At",
                InlineEdit::time("at", "At", self.at.clone())
                    .display(|at| format!("{} UTC", at.clone().unwrap_or_default()).into())
                    .on_save(put(cx, |job, at| job.at = at)),
            ),
            Fact::edit(
                "From",
                InlineEdit::date("from", "From", self.from).on_save(put(cx, |job, from| job.from = from)),
            ),
            Fact::edit("Next run", InlineValue::new("19 Nov 2026, 03:00")),
            Fact::edit(
                "Timeout",
                InlineEdit::number("timeout", "Timeout", None)
                    .placeholder("None")
                    .state(CellSave::Saving("45".into()))
                    .on_save(|_, _, _| {}),
            ),
            Fact::edit(
                "Project",
                InlineEdit::text("project", "Project", "larkspur")
                    .state(CellSave::Refused("The project is archived.".into()))
                    .on_save(|_, _, _| {}),
            ),
            Fact::edit(
                "About",
                InlineEdit::lines("about", "About", self.about.clone())
                    .placeholder("None")
                    .on_save(put(cx, |job, about| job.about = about)),
            ),
        ];
        page()
            .child(PageHeader::new("head", self.name.clone()).title_element(title))
            .child(
                div()
                    .w(px(400.0))
                    .child(DescriptionList::new(facts).term_width(TermWidth::Fixed(px(96.0)))),
            )
    }
}

fn job(_: &mut Window, cx: &mut App) -> gpui::AnyView {
    cx.new(|_| Job {
        name: "Nightly export".into(),
        owner: "grace".into(),
        retries: Some(3.0),
        at: Some("03:00".into()),
        from: Some(Day::from_ymd(2026, 11, 2)),
        about: "Writes yesterday's readings to the archive,\none file for each station.".into(),
    })
    .into()
}

struct Listing {
    views: Vec<SavedView<&'static str>>,
    chosen: SharedString,
    now: &'static str,
}

impl Render for Listing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let listing = cx.weak_entity();
        page().child(
            SavedViews::new("views", self.views.clone(), self.chosen.clone(), self.now)
                .on_change(move |view, _, cx| {
                    listing
                        .update(cx, |listing, cx| {
                            listing.chosen = view.id.clone();
                            listing.now = view.state;
                            cx.notify();
                        })
                        .ok();
                })
                .on_save(|_, _, _| {})
                .on_save_new(|_, _, _, _| {})
                .on_rename(|_, _, _, _| {})
                .on_delete(|_, _, _| {}),
        )
    }
}

fn listing(chosen: &'static str, now: &'static str, cx: &mut App) -> gpui::AnyView {
    cx.new(|_| Listing {
        views: vec![
            SavedView::new("all", "All runs", "").locked(),
            SavedView::new("failed", "Failed this week", "failed"),
            SavedView::new("mine", "Mine", "ada"),
        ],
        chosen: chosen.into(),
        now,
    })
    .into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Inline edit", "Job", (460.0, 620.0), job)
            .act("hover", |s| s.hover("Edit Retries"))
            .act("title", |s| {
                s.activate();
                s.click("Edit Name");
            })
            .act("title_refused", |s| {
                s.activate();
                s.click("Edit Name");
                s.keys("cmd-a backspace enter");
            })
            .act("number", |s| {
                s.activate();
                s.click("Edit Retries");
            })
            .act("refused", |s| {
                s.activate();
                s.click("Edit Retries");
                s.type_text("40");
                s.keys("enter");
            })
            .act("saved", |s| {
                s.activate();
                s.click("Edit Retries");
                s.type_text("7");
                s.keys("enter");
            })
            .act("choice", |s| {
                s.activate();
                s.click("Edit Owner");
            })
            .act("time", |s| {
                s.activate();
                s.click("Edit At");
            })
            .act("lines", |s| {
                s.activate();
                s.click("Edit About");
            }),
        Story::new("Saved views", "Changed", (560.0, 380.0), |_, cx| {
            listing("failed", "running", cx)
        })
        .act("open", |s| s.click("Failed this week"))
        .act("rename", |s| {
            s.activate();
            s.click("Failed this week");
            s.click("Rename");
        })
        .act("taken", |s| {
            s.activate();
            s.click("Failed this week");
            s.click("Save as new view");
            s.type_text("mine");
        })
        .act("delete", |s| {
            s.click("Failed this week");
            s.click("Delete");
        }),
        Story::new("Saved views", "Locked", (560.0, 380.0), |_, cx| {
            listing("all", "running", cx)
        })
        .light_only(),
        Story::new("Saved views", "Unchanged", (560.0, 380.0), |_, cx| {
            listing("mine", "ada", cx)
        })
        .light_only(),
    ]
}
