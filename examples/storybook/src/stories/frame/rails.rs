use gpui::{AnyView, App, Context, Entity, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{
    Badge, CountTone, DragData, DragPreview, IconButton, InputState, MenuItem, Rail, RailBody, RailEntry, RailFoot,
    RailGroup, SearchField, StatusItem, StatusLine, StatusTone, SubNav, SubNavFrom, TextExt, TextRole, col, icons, row,
    tokens,
};

use crate::Story;

/// The rail of the fictional app every frame story stands in.
pub fn places(shown: &str, go: impl Fn(SharedString, &mut App) + Clone + 'static) -> Vec<RailGroup> {
    let place = |id: &'static str, label: &'static str| {
        let go = go.clone();
        RailEntry::new(id, label)
            .active(id == shown)
            .on_go(move |_, _, cx| go(id.into(), cx))
    };
    vec![
        RailGroup::new(
            "main",
            [
                place("overview", "Overview").icon(icons::HOUSE),
                place("jobs", "Jobs").icon(icons::LAYERS).count(4).entries([
                    place("runs", "Runs"),
                    place("schedules", "Schedules").count(2),
                    place("queues", "Queues"),
                ]),
                place("stations", "Stations").icon(icons::MAP_PIN).unread(true),
            ],
        ),
        RailGroup::new(
            "projects",
            [
                place("harbor", "Harbor")
                    .icon(icons::FOLDER)
                    .open_icon(icons::FOLDER_OPEN)
                    .entries([place("harbor-north", "North pier"), place("harbor-south", "South pier")]),
                place("juniper", "Juniper").icon(icons::FOLDER),
                place("larkspur", "Larkspur survey of the whole coast").icon(icons::FOLDER),
            ],
        )
        .title("Projects"),
        RailGroup::new(
            "admin",
            [place("settings", "Settings")
                .icon(icons::SETTINGS)
                .count(2)
                .count_tone(CountTone::Critical)],
        )
        .title("Admin"),
    ]
}

pub fn account(room: RailFoot, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let tile = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .rounded_full()
        .bg(t.color("secondary"))
        .text_role(&t, TextRole::Xs)
        .child("AL");
    row()
        .min_w_0()
        .gap(px(8.0))
        .text_role(&t, TextRole::Body)
        .when(!matches!(room, RailFoot::Strip { .. }), |r| r.px(px(16.0)))
        .child(tile)
        .when(room == RailFoot::Full, |r| r.child("ada"))
}

struct Rails {
    shown: SharedString,
    collapsed: bool,
    search: Entity<InputState>,
}

impl Render for Rails {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.weak_entity();
        let go = move |id: SharedString, cx: &mut App| {
            this.update(cx, |this: &mut Self, cx| {
                this.shown = id;
                cx.notify();
            })
            .ok();
        };
        let rail = |id: &'static str, go: Box<dyn Fn(SharedString, &mut App)>| {
            let go = std::rc::Rc::new(go);
            Rail::new(id, "Tidevann", places(&self.shown, move |id, cx| go(id, cx)))
                .mark("T")
                .on_home(|_, _, _| {})
                .foot(account)
        };
        let boxed = || Box::new(go.clone()) as Box<dyn Fn(SharedString, &mut App)>;
        let tree = ["Harbor north", "Harbor south", "Outer buoy"].map(|name| div().px(px(8.0)).child(name));
        row()
            .size_full()
            .items_stretch()
            .gap(px(24.0))
            .child(
                rail("wide", boxed())
                    .collapsed(self.collapsed)
                    .on_collapsed_change(cx.listener(|this, to: &bool, _, cx| {
                        this.collapsed = *to;
                        cx.notify();
                    }))
                    .actions(|entry| match entry_folder(entry) {
                        true => vec![
                            MenuItem::action("Rename", |_, _, _| {}).into(),
                            MenuItem::action("Archive", |_, _, _| {}).destructive().into(),
                        ],
                        false => Vec::new(),
                    }),
            )
            .child(rail("icons", boxed()).collapsed(true).on_collapsed_change(|_, _, _| {}))
            .child(rail("strip", boxed()).strip())
            .child(rail("icon-strip", boxed()).icon_strip().ribbon())
            .child(
                rail("body", boxed()).wash().body(
                    RailBody::new(col().gap(px(8.0)).children(tree))
                        .title("Stations")
                        .search(SearchField::new(&self.search).shortcut(false)),
                ),
            )
    }
}

fn entry_folder(entry: &RailEntry) -> bool {
    ["harbor", "juniper", "larkspur"].contains(&entry.id().as_ref())
}

/// Projects put in order by hand, which also take a job dragged from the page.
struct Carried {
    order: Vec<SharedString>,
    taken: SharedString,
}

impl Render for Carried {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let this = cx.weak_entity();
        let entries = self.order.iter().map(|name| {
            let (this, own) = (this.clone(), name.clone());
            RailEntry::new(name.clone(), name.clone())
                .icon(icons::FOLDER)
                .active(name == "juniper")
                .on_go(|_, _, _| {})
                .on_drop(
                    |drag| drag.kind == "job",
                    move |drag, _, cx| {
                        let words = format!("{} is in {own}", drag.label);
                        this.update(cx, |this: &mut Self, cx| {
                            this.taken = words.into();
                            cx.notify();
                        })
                        .ok();
                    },
                )
        });
        let group = RailGroup::new("projects", entries.collect::<Vec<_>>())
            .title("Projects")
            .on_move({
                let this = this.clone();
                move |step, _, cx| {
                    this.update(cx, |this, cx| {
                        let name = this.order.remove(step.from);
                        this.order.insert(step.to, name);
                        cx.notify();
                    })
                    .ok();
                }
            });
        let job = DragData::new("job", "nightly-export", "nightly-export").icon(icons::LAYERS);
        row()
            .size_full()
            .items_stretch()
            .child(Rail::new("rail", "Tidevann", [group]))
            .child(
                col()
                    .p(px(24.0))
                    .gap(px(12.0))
                    .items_start()
                    .text_role(&t, TextRole::Body)
                    .child(
                        div()
                            .id("job")
                            .on_drag(job, DragPreview::new)
                            .child(Badge::new("badge", "nightly-export")),
                    )
                    .child(self.taken.clone()),
            )
    }
}

fn rails(window: &mut Window, cx: &mut App) -> AnyView {
    let search = cx.new(|cx| InputState::new(window, cx));
    cx.new(|_| Rails {
        shown: "schedules".into(),
        collapsed: false,
        search,
    })
    .into()
}

/// Entries with a reading at their end, beside the same ones collapsed.
fn values(_: &mut Window, cx: &mut App) -> AnyView {
    crate::still(cx, |_, _| {
        let place = |id: &'static str, icon| RailEntry::new(id, id).icon(icon).on_go(|_, _, _| {});
        let groups = || {
            vec![
                RailGroup::new(
                    "load",
                    [
                        place("Overview", icons::HOUSE),
                        place("Runners", icons::SERVER).value("75%").active(true),
                        place("Queues", icons::LAYERS).value("11 waiting"),
                        place("Uploads from the outer buoy", icons::UPLOAD).value("315 KB/s"),
                    ],
                )
                .title("Load"),
                RailGroup::new(
                    "stations",
                    [
                        place("Harbor", icons::MAP_PIN).description("North pier").value("8 ms"),
                        place("Alerts", icons::BELL).value("2 new").count(2),
                    ],
                )
                .title("Stations"),
            ]
        };
        row()
            .size_full()
            .items_stretch()
            .gap(px(24.0))
            .child(Rail::new("wide", "Tidevann", groups()).on_collapsed_change(|_, _, _| {}))
            .child(
                Rail::new("icons", "Tidevann", groups())
                    .collapsed(true)
                    .on_collapsed_change(|_, _, _| {}),
            )
    })
}

struct SubNavs {
    open: bool,
    search: Entity<InputState>,
}

impl Render for SubNavs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let items = || {
            ["North pier", "South pier", "Outer buoy", "Lighthouse"]
                .map(|name| div().flex_none().h(px(28.0)).px(px(8.0)).child(name))
        };
        let page = |words: &'static str| div().flex_1().p(px(16.0)).text_role(&t, TextRole::Body).child(words);
        row()
            .size_full()
            .items_stretch()
            .child(
                SubNav::new("stations")
                    .title("Stations")
                    .from(SubNavFrom::Always)
                    .open(self.open)
                    .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                        this.open = *open;
                        cx.notify();
                    }))
                    .action(IconButton::new("add", icons::PLUS, "New station"))
                    .action(IconButton::new("sort", icons::ARROW_DOWN_UP, "Sort"))
                    .children(items()),
            )
            .child(page("Folds away by its edge."))
            .child(
                SubNav::new("search")
                    .label("Stations")
                    .from(SubNavFrom::Always)
                    .search(SearchField::new(&self.search).placeholder("Search stations"))
                    .action(IconButton::new("add", icons::PLUS, "New station"))
                    .children(items()),
            )
            .child(page("Only changes its width."))
    }
}

fn sub_navs(window: &mut Window, cx: &mut App) -> AnyView {
    let search = cx.new(|cx| InputState::new(window, cx));
    cx.new(|_| SubNavs { open: true, search }).into()
}

fn status_lines(_: &mut Window, cx: &mut App) -> AnyView {
    crate::still(cx, |_, _| {
        let strip = |line: StatusLine| row().w_full().child(line);
        let facts = |line: StatusLine| {
            line.item(StatusItem::new("harbor").label("project"))
                .item(StatusItem::new("a91f3c").label("commit").code())
                .item(StatusItem::new("2 workers"))
        };
        col()
            .w_full()
            .gap(px(16.0))
            .child(strip(facts(StatusLine::new().note("Saved 14:20"))))
            .child(strip(facts(
                StatusLine::new()
                    .note("nightly-export is running")
                    .tone(StatusTone::Live)
                    .live(),
            )))
            .child(strip(facts(
                StatusLine::new().note("Two stations are late").tone(StatusTone::Warn),
            )))
            .child(strip(facts(
                StatusLine::new()
                    .note("The server does not answer")
                    .tone(StatusTone::Error),
            )))
            .child(div().w(px(330.0)).child(strip(facts(
                StatusLine::new().note("Reading 1,204 rows from the outer buoy"),
            ))))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("rail", "carried", (460.0, 260.0), |_, cx| {
            cx.new(|_| Carried {
                order: ["harbor", "juniper", "larkspur"].map(SharedString::from).to_vec(),
                taken: SharedString::default(),
            })
            .into()
        })
        .light_only()
        .act("moving", |s| {
            let (from, to) = (s.find("harbor").center(), s.find("larkspur").center());
            s.drag_and_hold(from, to);
        })
        .act("moved", |s| {
            let (from, to) = (s.find("harbor").center(), s.find("larkspur").center());
            s.drag(from, to);
        })
        .act("over", |s| {
            let (from, to) = (point(px(300.0), px(34.0)), s.find("larkspur").center());
            s.drag_and_hold(from, to);
        })
        .act("taken", |s| {
            let (from, to) = (point(px(300.0), px(34.0)), s.find("larkspur").center());
            s.drag(from, to);
        }),
        Story::new("rail", "values", (372.0, 520.0), values),
        Story::new("rail", "", (1080.0, 620.0), rails)
            .act("hover", |s| s.hover("Juniper"))
            .act("flyout", |s| {
                let jobs = s.names().into_iter().filter(|(name, _)| name == "Jobs").nth(2);
                s.press_at(jobs.expect("the collapsed rail's").1.center(), 1);
            })
            .act("menu", |s| s.click_right("Juniper"))
            .act("keyboard", |s| s.keys("tab tab tab tab tab tab tab tab tab tab tab")),
        Story::new("sub nav", "", (960.0, 280.0), sub_navs)
            .act("folding", |s| {
                let edge = s.find("Resize the column").center();
                s.drag_and_hold(edge, gpui::point(px(60.0), edge.y));
            })
            .act("folded", |s| {
                let edge = s.find("Resize the column").center();
                s.drag(edge, gpui::point(px(60.0), edge.y));
            }),
        Story::new("status line", "", (720.0, 340.0), status_lines),
    ]
}
