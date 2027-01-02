use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gpui::{App, ClickEvent, Context, Render, SharedString, Task, Window, div, point, prelude::*, px, size};
use sokkel_gpui::{
    Appearance, Banner, BannerTone, Button, CodeEditor, CodeEditorState, CommandPalette, Crumb, DepartureBoard, Dialog,
    DialogClose, InputState, Kiosk, KioskScale, Motion, Moved, NoAccess, Notice, NotificationInbox, PageState,
    PaletteCommand, PaletteFilter, PaletteGroup, PaletteSearch, PaletteStep, PaneTab, PaneTabs, PanelHandle, QuickAdd,
    Rail, RailBody, RailEntry, RailGroup, RefreshControl, SearchField, SearchGroup, SearchHit, SearchResult, Select,
    Setting, SettingsDialog, SettingsGroup, SettingsSection, Shell, Shortcut, SidePanel, SubNav, SubNavFrom, Toast,
    TopBar, Tour, TourStep, col, desktop, icons, listen, reveal, scroll_area, scroll_state, set_appearance,
    set_window_phone, tour_target,
};
use sokkel_gpui_testkit::Stage;

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    (
        "the current page keeps its place in a narrow trail",
        the_current_page_keeps_its_place_in_a_narrow_trail,
    ),
    (
        "a place that is not drawn gets no focus",
        a_place_that_is_not_drawn_gets_no_focus,
    ),
    ("the window's key closes the one in front", window_closed_by_key),
    ("full screen by its keys, also from a field", window_full_by_key),
    ("a window opens where the user left it", window_opens_at_its_place),
    ("a window that asks before it closes stays", window_asks_first),
    (
        "the stage goes back from a window that closes itself",
        window_closes_itself,
    ),
    ("a panel is opened, given the keys and closed", panel_toggles),
    ("a panel closes from inside itself", panel_closes_itself),
    ("a panel opens where it is told, inside the screen", panel_places),
    ("a panel closes when it loses the keys", panel_closes_on_blur),
    ("a screen reader is told as it happens", told_as_it_happens),
    ("Enter runs the best match", best_match),
    ("a result the palette finds is opened as the search's is", found_result),
    ("Escape closes the settings from their search", settings_escape),
    ("Enter chooses a tab once", tab_once),
    ("a tour's target takes a press", tour_target_pressed),
    ("a panel in the shell keeps the width dragged", shell_panel),
    ("closing a toast by mouse leaves the focus", toast_focus),
    ("a dialog that a toast opens keeps the focus", toast_opens_a_dialog),
    ("Tab past the last toast gives the focus back", tab_past_the_toasts),
    ("a place gone to brings the body back", rail_body),
    ("Alt and an arrow on a child leaves the parent", child_moves),
    ("a column keeps its width through a narrow window", column_width),
    ("each tab keeps its own scroll", tab_scroll),
    ("a tick while refreshing is dropped", dropped_tick),
    ("a tab closed leaves the focus to the one shown", closed_tab),
    ("the shell takes the focus of what went", focus_home),
    ("a tour scrolls to its target", tour_scrolls),
    ("a box revealed is scrolled to once", box_revealed),
    ("a tour shows an entry of the rail", tour_in_the_rail),
    ("a panel folded leaves the focus on its toggle", folded_panel),
    ("a column folded leaves the focus on its edge", folded_column),
    ("a toast swiped far enough closes", swiped_toast),
    ("a toast at the top is swiped up", toast_at_the_top),
    ("notices all read leave the focus in the inbox", read_inbox),
    ("no access says the app's own words", no_access_words),
    ("the page keys scroll a kiosk", kiosk_keys),
    ("the page keys scroll a kiosk's aside", kiosk_aside),
    ("a kiosk takes any row under its head", kiosk_row),
    ("two departure boards say their own words", board_words),
    ("a kiosk's keys work once its button is gone", kiosk_focus),
    ("a kiosk sized to the room grows with the window", kiosk_room),
    #[cfg(target_os = "macos")]
    ("a kiosk keeps the screen awake while it is drawn", kiosk_awake),
    ("a key bound alone, beside a button's own", bound_keys),
    ("keys with Alt", bound_keys_with_alt),
    ("a key held down", a_held_key),
    ("the rail folds with what it holds in place", rail_folds),
    ("Mod+B presses the sidebar button", sidebar_keys),
    ("a rail shows every place over its body", rail_places_over_a_body),
    ("a rail follows the place shown", rail_follows_the_place),
    ("a launcher's keys", launcher_keys),
    ("a launcher tells what it holds", launcher_tells),
    ("a launcher's running command is let go", launcher_lets_go),
    ("a list that hangs open is known", hanging_list),
    ("a window says itself that it is no phone", window_phone),
    ("a panel held keeps its column past the sheet", held_panel),
];

fn told_as_it_happens() {
    let mut play = Play::new((1100.0, 500.0), (true, 0), |held, _, cx| {
        let open = put(cx, |held: &mut (bool, u32), open: &bool| held.0 = *open);
        let column = SubNav::new("column")
            .title("Jobs")
            .from(SubNavFrom::Always)
            .open(held.0)
            .on_open_change(open)
            .child(Button::new("job", "nightly-export"));
        let banner = Banner::new("behind", "Two hosts are behind").tone(BannerTone::Warning);
        let state = PageState::failed("state", "The host refused: set `retries` first");
        let page = col()
            .children((held.1 == 1).then_some(banner))
            .children((held.1 == 2).then_some(state));
        div()
            .flex()
            .h(px(400.0))
            .child(column)
            .child(page)
            .child(sokkel_gpui::Toaster::new())
            .into_any_element()
    });
    assert!(play.stage.heard().is_empty());
    play.set(|held| held.1 = 1);
    assert_eq!(play.stage.heard(), ["Two hosts are behind"]);
    play.set(|held| held.1 = 2);
    let refused = play.stage.heard();
    assert_eq!(refused.len(), 1);
    assert!(
        refused[0].ends_with("The host refused: set retries first"),
        "{refused:?}"
    );
    play.stage.update(|window, cx| {
        let toast = Toast::new("Saved").description("Three jobs run again");
        toast.show(window, cx);
    });
    assert_eq!(play.stage.heard(), ["Saved. Three jobs run again"]);
    // the edge folds the column and brings it back, each said
    for _ in 0..2 {
        play.stage.click("nightly-export");
        let edge = play.stage.find("Resize the column").center();
        play.stage.drag(edge, gpui::point(px(30.0), edge.y));
        assert_eq!(play.stage.heard(), ["Column hidden"]);
        play.stage.keys("enter");
        assert_eq!(play.stage.heard(), ["Column shown"]);
    }
}

type Log = Vec<String>;

fn say<E: ?Sized>(
    cx: &gpui::Context<crate::play::Page<Log>>,
    words: &'static str,
) -> impl Fn(&E, &mut gpui::Window, &mut gpui::App) + 'static {
    put(cx, move |held: &mut Log, _: &E| held.push(words.to_owned()))
}

fn best_match() {
    let mut play = Play::new((800.0, 620.0), Log::new(), |_, _, cx| {
        let run = |id: &'static str, label: &'static str| {
            let ran = say::<()>(cx, id);
            PaletteCommand::new(id, label, move |window, cx| ran(&(), window, cx))
        };
        let commands = [
            run("stations", "Go to stations"),
            run("alerts", "Alerts"),
            run("st", "Station"),
        ];
        CommandPalette::new("palette", [PaletteGroup::new("Go to", commands)]).into_any_element()
    });
    play.stage.keys("down");
    play.stage.keys("up");
    play.stage.type_text("station");
    play.stage.keys("enter");
    assert_eq!(play.held(), ["st"]);
}

fn found_result() {
    let mut play = Play::new((800.0, 620.0), Log::new(), |_, _, cx| {
        let open = put(cx, |held: &mut Log, hit: &SearchHit| {
            held.push(format!("{} {}", hit.kind, hit.result.id));
        });
        let ask = |query: &SharedString, _: &mut App| {
            let host = SearchResult::new("harbor-1", format!("{query} one")).detail(SharedString::from("A host"));
            Task::ready(Ok(vec![SearchGroup::new("hosts", "Hosts", [host])]))
        };
        CommandPalette::new("palette", [])
            .search(PaletteSearch::results(ask, open))
            .into_any_element()
    });
    play.stage.type_text("harbor");
    play.stage.advance(Duration::from_millis(400));
    play.stage.keys("enter");
    assert_eq!(play.held(), ["hosts harbor-1"]);
}

fn settings_escape() {
    let mut play = Play::new((800.0, 620.0), Log::new(), |_, _, cx| {
        let section = SettingsSection::new("general", "General", [Setting::new("Start page", div())]);
        SettingsDialog::new("settings", [SettingsGroup::new(None, [section])])
            .on_close(say::<DialogClose>(cx, "closed"))
            .into_any_element()
    });
    play.stage.type_text("start");
    play.stage.keys("escape");
    assert!(play.held().is_empty(), "the first clears the search");
    play.stage.keys("escape");
    assert_eq!(play.held(), ["closed"]);
}

fn tab_once() {
    let mut play = Play::new((500.0, 300.0), Log::new(), |_, _, cx| {
        let tabs = [PaneTab::new("log", "Log"), PaneTab::new("facts", "Facts")];
        PaneTabs::new("tabs", tabs)
            .on_change(put(cx, |held: &mut Log, id: &SharedString| held.push(id.to_string())))
            .into_any_element()
    });
    play.stage.keys("tab right enter");
    assert_eq!(play.held(), ["facts"]);
    play.stage.keys("left space");
    assert_eq!(play.held(), ["facts", "log"]);
}

fn tour_target_pressed() {
    let mut play = Play::new((800.0, 500.0), Log::new(), |_, _, cx| {
        col()
            .items_start()
            .gap(px(40.0))
            .child(
                div()
                    .relative()
                    .child(Button::new("run", "Run").on_click(say(cx, "run")))
                    .child(tour_target("run")),
            )
            .child(Button::new("stop", "Stop").on_click(say(cx, "stop")))
            .child(Tour::new(
                "tour",
                [TourStep::new("Run a job", "Press it.").target("run").interactive()],
            ))
            .into_any_element()
    });
    play.stage.click("Stop");
    assert!(play.held().is_empty(), "the rest of the page takes none");
    play.stage.click("Run");
    assert_eq!(play.held(), ["run"]);
}

/// In a scroller in a scroller, both have to move.
fn tour_scrolls() {
    let mut play = Play::new((800.0, 500.0), 0, |step, window, cx| {
        let tall = |id: &'static str| div().flex_none().h(px(900.0)).child(id);
        let inner = scroll_area("inner", window, cx, |area| {
            area.child(tall("above")).child(
                div()
                    .relative()
                    .flex_none()
                    .child(Button::new("run", "Run"))
                    .child(tour_target("run")),
            )
        });
        let steps = [
            TourStep::new("Jobs", "All of them."),
            TourStep::new("Run a job", "Press it.").target("run"),
        ];
        div()
            .size_full()
            .flex()
            .child(
                scroll_area("outer", window, cx, |area| {
                    area.child(tall("over")).child(inner.h(px(300.0)).flex_none())
                })
                .size_full(),
            )
            .child(Tour::new("tour", steps).step(*step))
            .into_any_element()
    });
    let seen = |play: &mut Play<usize>| play.stage.find("Run");
    assert!(seen(&mut play).top() > px(500.0));
    play.set(|step| *step = 1);
    play.stage.advance(Duration::from_millis(16));
    let run = seen(&mut play);
    assert!(run.top() >= px(0.0) && run.bottom() <= px(500.0), "{run:?}");
}

fn box_revealed() {
    let mut play = Play::new((800.0, 500.0), (false, false), |held, window, cx| {
        let (wanted, back) = *held;
        let tall = |id: &'static str| div().flex_none().h(px(900.0)).child(id);
        if back {
            scroll_state("page", window, cx).set_offset(gpui::point(px(0.0), px(0.0)));
        }
        let run = div()
            .relative()
            .flex_none()
            .child(Button::new("run", "Run"))
            .child(reveal("run", wanted, window, cx));
        scroll_area("page", window, cx, |area| {
            area.child(tall("above")).child(run).child(tall("below"))
        })
        .size_full()
        .into_any_element()
    });
    let top = |play: &mut Play<(bool, bool)>| {
        play.stage.advance(Duration::from_millis(16));
        play.stage.find("Run").top()
    };
    assert!(top(&mut play) > px(500.0));
    play.set(|held| held.0 = true);
    let shown = top(&mut play);
    assert!(shown > px(200.0) && shown < px(300.0), "{shown:?}");
    play.set(|held| held.1 = true);
    assert!(top(&mut play) > px(500.0), "the reader scrolls on by themselves");
}

/// Wide or as icons, the rail lets a press through to the entry shown and to no other.
fn tour_in_the_rail() {
    for collapsed in [false, true] {
        let mut play = Play::new((800.0, 500.0), (collapsed, Log::new()), |(collapsed, _), _, cx| {
            let entry = |id: &'static str, label: &'static str| {
                let go = put(cx, move |held: &mut (bool, Log), _: &ClickEvent| {
                    held.1.push(id.to_owned())
                });
                RailEntry::new(id, label).icon(icons::VIDEO).on_go(go)
            };
            let entries = [entry("quay", "Quay").tour_target("quay"), entry("gate", "Gate")];
            let rail = Rail::new("rail", "Watch", [RailGroup::new("cameras", entries)]).collapsed(*collapsed);
            let step = TourStep::new("One camera", "Open it.").target("quay").interactive();
            div()
                .size_full()
                .child(rail)
                .child(Tour::new("tour", [step]))
                .into_any_element()
        });
        play.stage.click("Gate");
        assert!(play.held().1.is_empty(), "the rest of the rail takes none");
        play.stage.click("Quay");
        assert_eq!(play.held().1, ["quay"]);
    }
}

fn folded_panel() {
    let mut play = Play::new((1300.0, 700.0), true, |open, _, cx| {
        let tab = PaneTab::new("facts", "Facts").content(Button::new("copy", "Copy"));
        div()
            .absolute()
            .inset_0()
            .child(
                Shell::new("shell")
                    .panel(SidePanel::new("panel", [tab]))
                    .panel_open(*open)
                    .on_panel_open_change(put(cx, |held: &mut bool, open: &bool| *held = *open))
                    .child("Runs"),
            )
            .into_any_element()
    });
    play.stage.click("Copy");
    play.set(|open| *open = false);
    play.stage.keys("enter");
    assert!(play.held(), "the toggle has the focus and opens it again");
}

fn folded_column() {
    let mut play = Play::new((1100.0, 500.0), true, |open, _, cx| {
        let column = SubNav::new("column")
            .title("Jobs")
            .from(SubNavFrom::Always)
            .open(*open)
            .on_open_change(put(cx, |held: &mut bool, open: &bool| *held = *open))
            .child(Button::new("job", "nightly-export"));
        div().flex().h(px(400.0)).child(column).into_any_element()
    });
    play.stage.click("nightly-export");
    play.set(|open| *open = false);
    play.stage.keys("enter");
    assert!(play.held(), "the edge has the focus and opens it again");
}

fn swiped_toast() {
    let mut play = Play::new((800.0, 500.0), Log::new(), |_, _, _| {
        sokkel_gpui::Toaster::new().into_any_element()
    });
    let show = |play: &mut Play<Log>, title: &'static str| {
        play.stage
            .update(|window, cx| Toast::new(title).timeout(Duration::ZERO).show(window, cx));
        play.stage.find(title).center()
    };
    let gone = |play: &mut Play<Log>| {
        play.stage.advance(Duration::from_millis(600));
        !play.stage.has("Saved")
    };
    for way in [gpui::point(px(80.0), px(4.0)), gpui::point(px(4.0), px(80.0))] {
        let at = show(&mut play, "Saved");
        play.stage.drag(at, at + gpui::point(px(20.0), px(0.0)));
        assert!(!gone(&mut play), "short of it it springs back");
        assert_eq!(play.stage.find("Saved").center(), at);
        play.stage.drag(at, at - way);
        assert!(!gone(&mut play), "it goes neither up nor toward the start");
        play.stage.drag(at, at + way);
        assert!(gone(&mut play));
    }
}

fn toast_at_the_top() {
    use sokkel_gpui::ToastPlace;
    let start = (ToastPlace::Top, Log::new());
    let mut play = Play::new((800.0, 500.0), start, |(place, _), _, _| {
        sokkel_gpui::Toaster::new().place(*place).into_any_element()
    });
    let show = |play: &mut Play<(ToastPlace, Log)>, title: &'static str| {
        play.stage
            .update(|window, cx| Toast::new(title).timeout(Duration::ZERO).show(window, cx));
        play.stage.advance(Duration::from_millis(600));
        play.stage.find(title)
    };
    // a toast is found inside its edge of 1
    let first = show(&mut play, "Saved");
    assert!(
        (first.center().x - px(400.0)).abs() < px(1.0),
        "in the middle: {first:?}"
    );
    assert_eq!(first.top(), px(17.0));
    let at = first.center();
    play.stage.drag(at, at + gpui::point(px(4.0), px(80.0)));
    play.stage.advance(Duration::from_millis(600));
    assert!(play.stage.has("Saved"), "it does not go down");
    play.stage.drag(at, at - gpui::point(px(4.0), px(80.0)));
    play.stage.advance(Duration::from_millis(600));
    assert!(!play.stage.has("Saved"));
    // the newest stays at the edge, and the column grows into the window
    show(&mut play, "Older");
    show(&mut play, "Newer");
    play.stage.hover("Newer");
    play.stage.advance(Duration::from_millis(600));
    let (older, newer) = (play.stage.find("Older"), play.stage.find("Newer"));
    assert_eq!(newer.top(), px(17.0));
    assert_eq!(older.top(), newer.bottom() + px(14.0));
    for (place, right, top) in [
        (ToastPlace::TopEnd, 783.0, true),
        (ToastPlace::Bottom, 591.0, false),
        (ToastPlace::BottomEnd, 783.0, false),
    ] {
        play.set(|state| state.0 = place);
        let newer = play.stage.find("Newer");
        assert_eq!(newer.right(), px(right), "{place:?}");
        assert_eq!(newer.top() == px(17.0), top, "{place:?}");
        assert_eq!(newer.bottom() == px(483.0), !top, "{place:?}");
    }
}

fn read_inbox() {
    let mut play = Play::new((800.0, 500.0), true, |unread, _, cx| {
        let notice = Notice::new("late", "Late", "3 min ago").unread(*unread);
        NotificationInbox::new("inbox", [notice])
            .default_open(true)
            .on_open(|_, _, _| {})
            .on_mark_all_read(put(cx, |held: &mut bool, _: &gpui::ClickEvent| *held = false))
            .into_any_element()
    });
    play.stage.click("Mark all as read");
    assert!(!play.held());
    assert!(play.stage.has("Late"), "{:?}", play.stage.names());
    play.stage.keys("escape");
    assert!(!play.stage.has("Late"), "Escape is heard there");
}

fn shell_panel() {
    let mut play = Play::new((1300.0, 700.0), Log::new(), |_, _, _| {
        div()
            .absolute()
            .inset_0()
            .child(
                Shell::new("shell")
                    .panel(SidePanel::new("panel", [PaneTab::new("facts", "Facts")]))
                    .child("Runs"),
            )
            .into_any_element()
    });
    let panel = play.stage.find("Facts panel");
    let edge = gpui::point(panel.left(), panel.center().y);
    play.stage.drag(edge, edge - gpui::point(px(80.0), px(0.0)));
    play.stage.move_to(gpui::point(px(300.0), px(300.0)));
    let wider = play.stage.find("Facts panel");
    assert_eq!(wider.size.width, panel.size.width + px(80.0));
    assert_eq!(wider.right(), panel.right(), "it stays inside the window");
}

fn toast_focus() {
    let mut play = Play::new((800.0, 500.0), Log::new(), |_, _, cx| {
        col()
            .child(Button::new("one", "One").on_click(say(cx, "one")))
            .child(sokkel_gpui::Toaster::new())
            .into_any_element()
    });
    play.stage.keys("tab");
    for title in ["First", "Second"] {
        play.stage.update(|window, cx| {
            Toast::new(title).timeout(Duration::from_secs(5)).show(window, cx);
        });
    }
    play.stage.hover("Second");
    let second = play.stage.find("Second").center().y;
    let mut closes = play.stage.names();
    closes.retain(|(name, _)| name == "Close toast");
    closes.sort_by_key(|(_, at)| f32::from((at.center().y - second).abs()) as i32);
    play.stage.press_at(closes[0].1.center(), 1);
    play.stage.move_to(gpui::point(px(5.0), px(300.0)));
    play.stage.keys("enter");
    assert_eq!(play.held(), ["one"], "the focus is where it was");
    play.stage.advance(Duration::from_secs(1));
    play.stage.advance(Duration::from_secs(5));
    play.stage.advance(Duration::from_secs(1));
    assert!(
        !play.stage.has("First") && !play.stage.has("Second"),
        "their time runs on"
    );
}

/// A page with a button and the toasts, and a dialog when the toast asks for it.
fn page_with_a_toast() -> Play<(bool, Log)> {
    let mut play =
        Play::new((800.0, 500.0), (false, Log::new()), |(open, _), _, cx| {
            let press = |name: &'static str| {
                put(cx, move |held: &mut (bool, Log), _: &ClickEvent| {
                    held.1.push(name.into())
                })
            };
            col()
                .child(Button::new("one", "One").on_click(press("one")))
                .children(open.then(|| {
                    Dialog::new("log", "Log").child(Button::new("inside", "Inside").on_click(press("inside")))
                }))
                .child(sokkel_gpui::Toaster::new())
                .into_any_element()
        });
    play.stage.keys("tab");
    let page = play.page();
    play.stage.update(|window, cx| {
        Toast::new("The run failed")
            .action("Show log", move |_, _, cx| {
                page.update(cx, |page, cx| {
                    page.held.0 = true;
                    cx.notify();
                })
            })
            .timeout(Duration::ZERO)
            .show(window, cx);
    });
    play
}

fn toast_opens_a_dialog() {
    let mut play = page_with_a_toast();
    play.stage.keys("f6 tab enter");
    play.stage.settle();
    assert!(play.stage.has("Inside"), "the action opens the dialog");
    play.stage.keys("enter tab enter");
    let pressed = play.held().1;
    assert!(
        !pressed.contains(&"one".to_owned()),
        "the page behind it has the focus: {pressed:?}"
    );
    assert!(pressed.contains(&"inside".to_owned()), "{pressed:?}");
}

fn tab_past_the_toasts() {
    for back in ["f6 tab tab tab", "f6 shift-tab"] {
        let mut play = page_with_a_toast();
        play.stage.keys(back);
        play.stage.settle();
        play.stage.keys("enter");
        assert_eq!(play.held().1, ["one"], "after {back}");
    }
}

fn rail_body() {
    let mut play = Play::new((500.0, 500.0), Log::new(), |_, _, cx| {
        let runs = RailEntry::new("runs", "Runs").on_go(say(cx, "runs"));
        div()
            .h(px(460.0))
            .child(
                Rail::new("rail", "Tidevann", [RailGroup::new("top", [runs])])
                    .body(RailBody::new(Button::new("tree", "Tree"))),
            )
            .into_any_element()
    });
    let places = play.stage.names();
    let back = places
        .iter()
        .find(|(name, _)| name.contains("places"))
        .expect("the way to the places")
        .0
        .clone();
    play.stage.click(&back);
    play.stage.click("Runs");
    assert!(play.stage.has("Tree"), "{:?}", play.stage.names());
}

fn child_moves() {
    let mut play = Play::new((500.0, 500.0), Log::new(), |_, _, cx| {
        let child = |id: &'static str| RailEntry::new(id, id).on_go(|_, _, _| {});
        let parent = RailEntry::new("harbor", "Harbor").entries([child("berths"), child("cranes")]);
        let group = RailGroup::new(
            "own",
            [parent, RailEntry::new("juniper", "Juniper").on_go(|_, _, _| {})],
        )
        .on_move(put(cx, |held: &mut Log, step: &Moved| {
            held.push(format!("{} {} {}", step.id, step.from, step.to))
        }));
        div()
            .h(px(460.0))
            .child(Rail::new("rail", "Tidevann", [group]).default_unfolded(["harbor"]))
            .into_any_element()
    });
    play.stage.keys("tab tab");
    play.stage.keys("alt-down");
    assert!(play.held().is_empty(), "a child has no order here");
    play.stage.keys("shift-tab alt-down");
    assert_eq!(play.held(), ["harbor 0 1"]);
}

fn column_width() {
    // the window stands still and the width asked for changes
    let mut play = Play::new((1100.0, 500.0), SubNavFrom::Always, |from, _, _| {
        div()
            .flex()
            .h(px(400.0))
            .child(
                SubNav::new("column")
                    .title("Jobs")
                    .from(*from)
                    .child(Button::new("job", "nightly-export")),
            )
            .child(sokkel_gpui::probe("page"))
            .into_any_element()
    });
    let edge = play.stage.find("Resize the column");
    play.stage
        .drag(edge.center(), edge.center() + gpui::point(px(60.0), px(0.0)));
    let wide = play.stage.find("Resize the column").left();
    assert_eq!(wide, edge.left() + px(60.0));
    play.set(|from| *from = SubNavFrom::Xl);
    assert!(!play.stage.has("Resize the column"), "no room for it");
    play.set(|from| *from = SubNavFrom::Always);
    assert_eq!(play.stage.find("Resize the column").left(), wide);
}

fn tab_scroll() {
    let mut play = Play::new((500.0, 300.0), Log::new(), |_, _, _| {
        let tall = |id: &'static str| {
            let words = SharedString::from(format!("{id} top"));
            PaneTab::new(id, id).content(col().h(px(900.0)).flex_none().child(Button::new(id, words)))
        };
        div()
            .h(px(260.0))
            .w_full()
            .child(PaneTabs::new("tabs", [tall("log"), tall("facts")]))
            .into_any_element()
    });
    let top = play.stage.find("log top").top();
    play.stage.scroll(
        gpui::point(px(200.0), px(200.0)),
        gpui::point(px(0.0), px(-300.0)),
        Default::default(),
    );
    assert!(play.stage.find("log top").top() < top);
    play.stage.click("facts");
    assert_eq!(play.stage.find("facts top").top(), top);
}

fn dropped_tick() {
    let mut play = Play::new((500.0, 200.0), (true, 0), |held, _, cx| {
        RefreshControl::new("refresh")
            .interval(Duration::from_secs(10))
            .refreshing(held.0)
            .on_refresh(put(cx, |held: &mut (bool, usize), _| held.1 += 1))
            .into_any_element()
    });
    play.stage.advance(Duration::from_secs(12));
    play.set(|held| held.0 = false);
    assert_eq!(play.held().1, 0, "none is made up for");
    play.stage.advance(Duration::from_secs(10));
    assert_eq!(play.held().1, 1);
}

fn closed_tab() {
    let tabs = ["log", "facts", "files"].map(str::to_owned).to_vec();
    let mut play = Play::new((500.0, 300.0), tabs, |held, _, cx| {
        PaneTabs::new(
            "tabs",
            held.iter().map(|id| PaneTab::new(id.clone(), id.clone()).closable()),
        )
        .on_remove(put(cx, |held: &mut Log, id: &SharedString| {
            held.retain(|one| one != id.as_ref())
        }))
        .into_any_element()
    });
    play.stage.keys("tab delete delete");
    assert_eq!(play.held(), ["files"]);
}

/// A shell's own key is heard after what held the focus went from the page.
fn focus_home() {
    let mut play = Play::new((1300.0, 700.0), Log::new(), |held, _, cx| {
        let page = match held.is_empty() {
            true => Button::new("dismiss", "Dismiss")
                .on_click(say(cx, "dismissed"))
                .into_any_element(),
            false => Button::new("next", "Next").on_click(say(cx, "next")).into_any_element(),
        };
        div()
            .absolute()
            .inset_0()
            .child(
                Shell::new("shell")
                    .commands([PaletteGroup::new(
                        "Go to",
                        [PaletteCommand::new("runs", "Runs", |_, _| {})],
                    )])
                    .child(page),
            )
            .into_any_element()
    });
    play.stage.keys("tab enter");
    assert_eq!(play.held(), ["dismissed"]);
    play.stage.keys("tab enter");
    assert_eq!(play.held(), ["dismissed", "next"], "Tab goes on in the page");
    play.set(|held| held.clear());
    play.stage.keys("cmd-k");
    assert!(play.stage.has("Runs"), "{:?}", play.stage.names());
}

fn window_closed_by_key() {
    let mut play = Play::new((400.0, 300.0), (), |_, _, _| {
        Button::new("first", "First").into_any_element()
    });
    play.stage.update(|_, cx| {
        desktop::start("Tidevann", cx);
        desktop::open_window("Tidevann", cx, |_, cx| cx.new(|_| Second));
    });
    play.stage.other_window();
    play.stage.activate();
    assert!(play.stage.has("Second"), "{:?}", play.stage.names());
    play.stage
        .keys(if cfg!(target_os = "macos") { "cmd-w" } else { "ctrl-w" });
    assert!(play.stage.has("First"), "{:?}", play.stage.names());
}

fn window_full_by_key() {
    let mut play = Play::new((400.0, 300.0), 0, |_, window, cx| {
        let typed = window.use_keyed_state("typed", cx, InputState::new);
        let forward = put(cx, |held: &mut usize, _: &()| *held += 1);
        let forward = Shortcut::new("f", move |window, cx| forward(&(), window, cx));
        listen("keys", vec![forward], window, cx);
        col()
            .child(Button::new("first", "First"))
            .child(QuickAdd::new(&typed).placeholder("Add a task"))
            .into_any_element()
    });
    play.stage.update(|_, cx| desktop::start("Tidevann", cx));
    play.stage.activate();
    let keys: &[&str] = if cfg!(target_os = "macos") {
        &["fn-f", "ctrl-cmd-f"]
    } else {
        &["f11"]
    };
    for field in [false, true] {
        if field {
            play.stage.click("Add a task");
        }
        for key in keys {
            for full in [true, false] {
                play.stage.keys(key);
                assert_eq!(play.stage.update(|window, _| window.is_fullscreen()), full, "{key}");
            }
        }
        assert_eq!(play.held(), 0, "the app's own F stays still");
    }
    play.stage.keys("tab");
    play.stage.update(|window, cx| window.blur(cx));
    play.stage.keys("f");
    assert_eq!(play.held(), 1);
    assert!(!play.stage.update(|window, _| window.is_fullscreen()));
}

fn window_opens_at_its_place() {
    let mut play = Play::new((400.0, 300.0), (), |_, _, _| {
        Button::new("first", "First").into_any_element()
    });
    let heard = Rc::new(RefCell::new(Vec::new()));
    let hears = heard.clone();
    play.stage.update(|_, cx| {
        let place = "windowed 40 60 700 500".parse().ok();
        desktop::open_window_at("Tidevann", place, cx, |window, cx| {
            desktop::on_window_place(window, cx, move |place, _| hears.borrow_mut().push(place));
            cx.new(|_| Second)
        });
    });
    play.stage.other_window();
    let now = |stage: &mut Stage| stage.update(|window, _| window.window_bounds().get_bounds().size);
    assert_eq!(now(&mut play.stage), size(px(700.0), px(500.0)));
    play.stage.update(|window, cx| {
        window.resize(size(px(800.0), px(500.0)));
        // a system reports this itself, the window of a test does not
        window.bounds_changed(cx);
    });
    play.stage.settle();
    assert!(heard.borrow().is_empty(), "the window is not still yet");
    play.stage.advance(Duration::from_millis(500));
    assert_eq!(heard.borrow().len(), 1);
    let kept = heard.borrow()[0].to_string();
    assert!(kept.contains(" 800 500"), "{kept}");
}

fn window_asks_first() {
    let mut play = Play::new((500.0, 300.0), (), |_, _, _| {
        Button::new("first", "First").into_any_element()
    });
    let asked = Rc::new(Cell::new(0));
    let hears = asked.clone();
    play.stage.update(|_, cx| {
        desktop::start("Tidevann", cx);
        desktop::open_window("Tidevann", cx, |window, cx| {
            desktop::before_closing(window, cx, move |_, _| {
                hears.set(hears.get() + 1);
                hears.get() > 1
            });
            cx.new(|_| Second)
        });
    });
    play.stage.other_window();
    play.stage.activate();
    let close = if cfg!(target_os = "macos") { "cmd-w" } else { "ctrl-w" };
    play.stage.keys(close);
    assert_eq!(asked.get(), 1);
    assert!(play.stage.has("Second"), "{:?}", play.stage.names());
    play.stage.keys(close);
    assert!(play.stage.has("First"), "{:?}", play.stage.names());
}

/// Whichever drawing it closes at, the stage's last one included.
fn window_closes_itself() {
    for left in 1..=4 {
        let mut play = Play::new((400.0, 300.0), (), |_, _, _| {
            Button::new("first", "First").into_any_element()
        });
        play.stage.update(|_, cx| {
            desktop::start("Tidevann", cx);
            desktop::open_window("Tidevann", cx, move |_, cx| cx.new(|_| Brief(left)));
        });
        if play.stage.update(|_, cx| cx.windows().len()) > 1 {
            play.stage.other_window();
        }
        assert!(play.stage.has("First"), "{left}: {:?}", play.stage.names());
        play.stage.update(|_, _| {});
    }
}

/// Closes its window once it has been drawn so many times.
struct Brief(usize);

impl Render for Brief {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0 = self.0.saturating_sub(1);
        if self.0 == 0 {
            window.defer(cx, |window, _| window.remove_window());
        }
        Button::new("brief", "Brief")
    }
}

fn panel_toggles() {
    let mut play = Play::new((500.0, 300.0), (), |_, _, _| {
        Button::new("first", "First").into_any_element()
    });
    let panel = desktop::Panel::new("New note", size(px(300.0), px(200.0)));
    let toggle = |stage: &mut Stage| {
        let panel = panel.clone();
        stage.update(move |_, cx| panel.toggle(cx, |_, cx| cx.new(|_| Second)));
    };
    let windows = |stage: &mut Stage| stage.update(|_, cx| cx.windows().len());
    play.stage.update(|_, cx| {
        assert!(panel.window(cx).is_none());
        // the key that brings it is held, or pressed twice before it is there
        for _ in 0..2 {
            panel.toggle(cx, |_, cx| cx.new(|_| Second));
        }
    });
    assert_eq!(windows(&mut play.stage), 2);
    assert!(play.stage.has("First"));
    assert!(play.stage.update(|_, cx| panel.window(cx)).is_some());
    // behind the app's own window it is given the keys, and in front it closes
    play.stage.activate();
    toggle(&mut play.stage);
    assert_eq!(windows(&mut play.stage), 2);
    toggle(&mut play.stage);
    assert_eq!(windows(&mut play.stage), 1);
    assert!(play.stage.update(|_, cx| panel.window(cx)).is_none());
    toggle(&mut play.stage);
    assert_eq!(windows(&mut play.stage), 2, "and opens anew");
}

fn panel_closes_itself() {
    let mut play = Play::new((500.0, 300.0), (), |_, _, _| {
        Button::new("first", "First").into_any_element()
    });
    let panel = desktop::Panel::new("New note", size(px(300.0), px(200.0)));
    let windows = |play: &mut Play<()>| play.stage.update(|_, cx| cx.windows().len());
    for toggles in [false, true] {
        let own = panel.clone();
        play.stage.update(|_, cx| own.open(cx, |_, cx| cx.new(|_| Second)));
        assert_eq!(windows(&mut play), 2);
        // as a button in the panel does
        let own = panel.clone();
        play.stage.update(|_, cx| {
            let window = panel.window(cx).expect("it is open");
            window
                .update(cx, |_, _, cx| match toggles {
                    true => own.toggle(cx, |_, cx| cx.new(|_| Second)),
                    false => own.close(cx),
                })
                .unwrap()
        });
        assert_eq!(windows(&mut play), 1, "toggles: {toggles}");
    }
}

fn panel_closes_on_blur() {
    let mut play = Play::new((500.0, 300.0), (), |_, _, _| {
        Button::new("first", "First").into_any_element()
    });
    let windows = |stage: &mut Stage| stage.update(|_, cx| cx.windows().len());
    let toggle = |stage: &mut Stage, panel: &desktop::Panel| {
        let panel = panel.clone();
        stage.update(move |_, cx| panel.toggle(cx, |_, cx| cx.new(|_| Second)));
    };
    let plain = desktop::Panel::new("New note", size(px(300.0), px(200.0)));
    toggle(&mut play.stage, &plain);
    play.stage.activate();
    assert_eq!(windows(&mut play.stage), 2, "a panel stays, unless it is told to close");
    play.stage.update(|_, cx| plain.close(cx));

    let panel = plain.clone().close_on_blur();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let hears = heard.clone();
    panel.on_open_change(move |open, _| hears.borrow_mut().push(open));
    toggle(&mut play.stage, &panel);
    assert_eq!(windows(&mut play.stage), 2);
    assert_eq!(*heard.borrow(), [true]);
    play.stage.activate();
    assert_eq!(windows(&mut play.stage), 1);
    assert_eq!(
        *heard.borrow(),
        [true, false],
        "a panel that loses the keys says that it closed"
    );
    // the press that took the keys does not open it again, and the next one does
    toggle(&mut play.stage, &panel);
    assert_eq!(windows(&mut play.stage), 1);
    toggle(&mut play.stage, &panel);
    assert_eq!(windows(&mut play.stage), 2);

    // one that asks first stays
    play.stage.update(|_, cx| {
        let window = panel.window(cx).expect("it is open");
        window
            .update(cx, |_, window, cx| desktop::before_closing(window, cx, |_, _| false))
            .unwrap()
    });
    play.stage.activate();
    assert_eq!(windows(&mut play.stage), 2);
}

fn panel_places() {
    let mut play = Play::new((500.0, 300.0), (), |_, _, _| {
        Button::new("first", "First").into_any_element()
    });
    let mut opened = |place, size| {
        let panel = desktop::Panel::new("New note", size).place(place);
        play.stage.update(|_, cx| panel.open(cx, |_, cx| cx.new(|_| Second)));
        let (screen, bounds) = play.stage.update(|_, cx| {
            let screen = cx.primary_display().expect("a screen").bounds();
            let window = panel.window(cx).expect("it is open");
            (screen, window.update(cx, |_, window, _| window.bounds()).unwrap())
        });
        play.stage.update(|_, cx| panel.close(cx));
        (screen, bounds)
    };
    let small = size(px(300.0), px(200.0));
    let (screen, upper) = opened(desktop::PanelPlace::Upper, small);
    assert_eq!(upper.center().x, screen.center().x);
    assert!(upper.center().y < screen.center().y);
    let (_, center) = opened(desktop::PanelPlace::Center, small);
    assert_eq!(center.center(), screen.center());
    let at = point(px(40.0), px(60.0));
    let (_, told) = opened(desktop::PanelPlace::At(at), small);
    assert_eq!(told.origin, screen.origin + at);
    let item = desktop::ScreenPlace {
        bounds: gpui::Bounds::new(point(px(500.0), px(0.0)), size(px(30.0), px(24.0))),
        screen: None,
    };
    let (_, below) = opened(desktop::PanelPlace::Below(item), small);
    assert_eq!(below.center().x, item.bounds.center().x);
    assert!(below.top() >= item.bounds.bottom());
    let larger = size(screen.size.width * 2.0, screen.size.height * 2.0);
    let (_, large) = opened(desktop::PanelPlace::Upper, larger);
    assert_eq!(large, screen);
}

struct Second;

impl Render for Second {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Button::new("second", "Second")
    }
}

/// A wall of 1000 or 400 across: a stage, an aside of the height given, and a foot.
fn kiosk(aside: f32) -> Kiosk {
    let aside = col()
        .child(Button::new("first", "First of the aside"))
        .child(div().h(px(aside)))
        .child(Button::new("last", "Last of the aside"));
    Kiosk::new("wall", "Tidevann")
        .action(Button::new("leave", "Leave"))
        .child(Button::new("stage", "On the stage"))
        .aside(aside)
        .foot(Button::new("foot", "At the foot"))
}

/// Asks macOS itself which programs keep the display on.
#[cfg(target_os = "macos")]
fn kiosk_awake() {
    let title = "Tidevann, the wall of a test";
    let mut play = Play::new((400.0, 300.0), Some(false), move |awake, _, _| match awake {
        Some(true) => bare(Kiosk::new("wall", "Tidevann, the wall of a test").awake()),
        Some(false) => bare(Kiosk::new("wall", "Tidevann, the wall of a test")),
        None => bare(div()),
    });
    let listed = || {
        let said = std::process::Command::new("pmset").args(["-g", "assertions"]).output();
        let said = String::from_utf8_lossy(&said.expect("pmset runs").stdout).into_owned();
        said.lines()
            .any(|line| line.contains("PreventUserIdleDisplaySleep") && line.contains(title))
    };
    assert!(!listed());
    play.set(|kiosk| *kiosk = Some(true));
    assert!(listed());
    play.set(|kiosk| *kiosk = None);
    assert!(!listed());
}

/// A page as large as the window, without the padding the tests' pages have.
fn bare(content: impl IntoElement) -> gpui::AnyElement {
    div().absolute().inset_0().child(content).into_any_element()
}

fn no_access_words() {
    let mut play = Play::new((720.0, 520.0), (0, false), |(_, own), _, cx| {
        let page = NoAccess::new("no-access", "grace@tidevann.example")
            .on_sign_out(put(cx, |held: &mut (usize, bool), _: &ClickEvent| held.0 += 1));
        bare(match own {
            true => page.title("Not on this watch").sign_out_label("Leave the watch"),
            false => page,
        })
    });
    play.stage.click("Sign out");
    play.set(|held| held.1 = true);
    assert!(!play.stage.has("Sign out"));
    play.stage.click("Leave the watch");
    assert_eq!(play.held().0, 2);
}

fn kiosk_keys() {
    let mut play = Play::new((400.0, 500.0), (), |_, _, _| bare(kiosk(600.0)));
    let stage = &mut play.stage;
    let start = stage.find("Leave").top();
    let foot = stage.find("At the foot");
    assert!(foot.bottom() <= px(500.0), "the foot is in sight");
    stage.keys("pagedown");
    let page = start - stage.find("Leave").top();
    assert!(page > px(250.0) && page < px(500.0), "most of a page");
    stage.keys("pageup");
    assert_eq!(stage.find("Leave").top(), start);
    stage.keys("end");
    assert!(stage.find("Last of the aside").bottom() <= foot.top());
    assert_eq!(stage.find("At the foot"), foot, "the foot stays");
    stage.keys("home");
    assert_eq!(stage.find("Leave").top(), start);
}

fn kiosk_row() {
    let mut play = Play::new((1000.0, 500.0), (), |_, _, _| {
        let row = div().w_full().child(Button::new("row", "In the row"));
        bare(kiosk(100.0).figures_row(row))
    });
    let stage = &mut play.stage;
    let row = stage.find("In the row");
    assert!(row.top() >= stage.find("Leave").bottom());
    assert!(row.bottom() <= stage.find("On the stage").top());
    assert!(
        row.bottom() <= stage.find("First of the aside").top(),
        "over the aside too"
    );
}

fn board_words() {
    let mut play = Play::new((1000.0, 500.0), (), |_, _, _| {
        bare(
            col()
                .child(
                    DepartureBoard::new("in", [])
                        .title("Arrivals")
                        .empty_word("None before noon"),
                )
                .child(DepartureBoard::new("out", [])),
        )
    });
    // the part not told its own words says the catalog's
    let (own, usual) = (play.stage.find("Arrivals"), play.stage.find("Departures"));
    assert!(own.bottom() <= usual.top());
}

fn kiosk_aside() {
    let mut play = Play::new((1000.0, 500.0), (), |_, _, _| bare(kiosk(900.0)));
    let stage = &mut play.stage;
    let (leave, first) = (stage.find("Leave"), stage.find("First of the aside"));
    // the frame fits its room, so the keys reach what scrolls beside the stage
    stage.keys("end");
    assert_eq!(stage.find("Leave"), leave);
    assert!(stage.find("Last of the aside").bottom() <= stage.find("At the foot").top());
    stage.keys("home");
    assert_eq!(stage.find("First of the aside"), first);

    // where both scroll, the frame does, or the aside while the focus is in it
    let mut play = Play::new((1000.0, 260.0), (), |_, _, _| bare(kiosk(900.0)));
    let stage = &mut play.stage;
    let start = stage.find("Leave").top();
    let first = stage.find("First of the aside").top();
    stage.click("First of the aside");
    stage.keys("end");
    assert_eq!(stage.find("Leave").top(), start);
    assert!(stage.find("First of the aside").top() < first);
    stage.click("Leave");
    stage.keys("end");
    assert!(stage.find("Leave").top() < start);
}

fn kiosk_focus() {
    let mut play = Play::new(
        (400.0, 500.0),
        (true, None::<gpui::Entity<InputState>>),
        |held, _, cx| {
            let gone = put(cx, |held: &mut (bool, _), _: &gpui::ClickEvent| held.0 = false);
            let kiosk = kiosk(600.0).children(held.1.as_ref().map(SearchField::new));
            bare(if held.0 {
                kiosk.action(Button::new("gone", "Take away").on_click(gone))
            } else {
                kiosk
            })
        },
    );
    let start = play.stage.find("Leave").top();
    play.stage.click("Take away");
    assert!(!play.held().0);
    play.stage.keys("end");
    assert!(play.stage.find("Leave").top() < start);
    play.stage.keys("home");

    // a field on the stage keeps its own keys
    let field = play.stage.update(|window, cx| cx.new(|cx| InputState::new(window, cx)));
    let focus = field.clone();
    play.set(move |held| held.1 = Some(field));
    play.stage
        .update(|window, cx| focus.update(cx, |field, cx| field.focus(window, cx)));
    play.stage.keys("end");
    assert_eq!(play.stage.find("Leave").top(), start);
}

fn kiosk_room() {
    let height = |size: (f32, f32), scale| {
        let mut play = Play::new(size, scale, |scale, _, _| bare(kiosk(0.0).scale(*scale)));
        play.stage.find("Leave").size.height
    };
    let page = height((1920.0, 1080.0), KioskScale::Page);
    let room = height((1920.0, 1080.0), KioskScale::Room);
    assert!((room - page * 1.25).abs() < px(1.0), "a quarter larger");
    assert_eq!(height((1000.0, 700.0), KioskScale::Room), page, "never smaller");
}

fn bound_keys() {
    let mut play = Play::new((400.0, 300.0), Log::new(), |_, window, cx| {
        let bind = |keys: &'static str| {
            let said = say::<()>(cx, keys);
            Shortcut::new(keys, move |window, cx| said(&(), window, cx))
        };
        let mut keys = ["space", "escape", "g d"].map(bind).to_vec();
        keys.push(bind("j").repeats());
        listen("keys", keys, window, cx);
        Button::new("save", "Save")
            .on_click(say(cx, "saved"))
            .into_any_element()
    });
    play.stage.keys("space escape");
    assert_eq!(play.held(), ["space", "escape"]);
    // Escape ends a sequence and does no more
    play.stage.keys("g escape d");
    assert_eq!(play.held(), ["space", "escape"]);
    // the button with the focus takes its own press
    play.stage.keys("tab space");
    assert_eq!(play.held(), ["space", "escape", "saved"]);
    play.stage.keys("escape");
    assert_eq!(play.held().len(), 4);
}

fn bound_keys_with_alt() {
    let mut play = Play::new((400.0, 300.0), Log::new(), |_, window, cx| {
        let keys = ["mod-w", "mod-alt-w", "mod-alt-left", "mod-alt-right"].map(|keys| {
            let said = say::<()>(cx, keys);
            Shortcut::new(keys, move |window, cx| said(&(), window, cx))
        });
        listen("keys", keys.to_vec(), window, cx);
        div().into_any_element()
    });
    let mac = cfg!(target_os = "macos");
    play.stage.keys(match mac {
        true => "cmd-alt-left cmd-alt-right cmd-alt-w cmd-w",
        false => "ctrl-alt-left ctrl-alt-right ctrl-alt-w ctrl-w",
    });
    assert_eq!(play.held(), ["mod-alt-left", "mod-alt-right", "mod-alt-w", "mod-w"]);
    play.stage.keys(match mac {
        true => "cmd-left alt-left cmd-alt-shift-left",
        false => "ctrl-left alt-left ctrl-alt-shift-left",
    });
    // Control is a key of the text system on a Mac, and the Windows key belongs to the system elsewhere
    play.stage.keys(if mac { "ctrl-w" } else { "cmd-w" });
    assert_eq!(play.held().len(), 4);
}

fn a_held_key() {
    let mut play = Play::new((400.0, 300.0), Log::new(), |_, window, cx| {
        let bind = |keys: &'static str| {
            let said = say::<()>(cx, keys);
            Shortcut::new(keys, move |window, cx| said(&(), window, cx))
        };
        let keys = vec![bind("space"), bind("j").repeats(), bind("g g")];
        listen("keys", keys, window, cx);
        Button::new("save", "Save").into_any_element()
    });
    // once for a press, with the focus nowhere yet and after it
    play.stage.hold_key("space", 3);
    assert_eq!(play.held(), ["space"]);
    play.stage.hold_key("space", 3);
    play.stage.hold_key("j", 2);
    assert_eq!(play.held(), ["space", "space", "j", "j", "j"]);
    // a sequence's first press, held, is not its second
    play.stage.hold_key("g", 3);
    assert_eq!(play.held().len(), 5);
    play.stage.keys("g");
    assert_eq!(play.held().last(), Some(&"g g".to_owned()));
    // with the key let go the focus is nowhere again, and Tab starts at the first control
    assert!(play.stage.update(|window, cx| window.focused(cx).is_none()));
    play.stage.keys("tab");
    assert!(
        play.stage
            .update(|window, cx| window.focused(cx).is_some_and(|own| own.tab_stop))
    );
}

/// The places over a body take half the rail at most, and all their own height where that is less.
fn rail_places_over_a_body() {
    for bare in [false, true] {
        let mut play = Play::new((900.0, 700.0), (0, bare), |held: &(usize, bool), _, cx| {
            let entries = (0..5).map(|n| {
                let go = put(cx, move |held: &mut (usize, bool), _: &gpui::ClickEvent| held.0 = n);
                RailEntry::new(format!("place-{n}"), format!("Place {n}")).on_go(go)
            });
            let rail = Rail::new("rail", "Tidevann", [RailGroup::new("places", entries)])
                .on_collapsed_change(|_, _, _| {})
                .body(RailBody::new("the vault").under_places());
            desktop::buttons(held.1, Shell::new("shell").rail(rail)).into_any_element()
        });
        let last = play.stage.find("Place 4");
        play.stage.press_at(last.center(), 1);
        assert_eq!(play.held().0, 4);
    }
}

/// The place shown comes into view when the app goes there without a press on the rail. After that, the places stay
/// where a person scrolls them.
fn rail_follows_the_place() {
    for (narrow, strip) in [(false, false), (true, false), (true, true)] {
        let mut play = Play::new(
            (900.0, 420.0),
            (0, narrow, strip),
            |held: &(usize, bool, bool), _, _| {
                let (at, narrow, strip) = *held;
                let page = |n: usize| {
                    let entry = RailEntry::new(format!("page-{n}"), format!("Page {n}")).icon(icons::MAP_PIN);
                    entry.on_go(|_, _, _| {}).active(at == n)
                };
                let home = page(0);
                let entries: Vec<_> = if narrow {
                    (0..16).map(page).collect()
                } else {
                    vec![
                        home,
                        RailEntry::new("jobs", "Jobs").entries((1..12).map(page)),
                        page(12),
                    ]
                };
                let rail = Rail::new("rail", "Tidevann", [RailGroup::new("places", entries)]);
                let rail = match (narrow, strip) {
                    (_, true) => rail.strip(),
                    (true, _) => rail.collapsed(true).on_collapsed_change(|_, _, _| {}),
                    _ => rail.body(RailBody::new("the vault").under_places()),
                };
                Shell::new("shell").rail(rail).into_any_element()
            },
        );
        let far = if narrow { 14 } else { 10 };
        let home = play.stage.find("Page 0");
        // over a body, the places have half the height of the rail
        let room = home.top()..if narrow { px(420.0) } else { home.top() + px(210.0) };
        let shown = |play: &mut Play<(usize, bool, bool)>, n: usize| {
            let row = play.stage.find(&format!("Page {n}"));
            assert!(
                room.start <= row.top() && row.bottom() <= room.end,
                "Page {n} at {row:?} in {room:?}"
            );
            row
        };
        play.set(|held| held.0 = far);
        let row = shown(&mut play, far);
        play.set(|held| held.0 = far - 1);
        shown(&mut play, far - 1);
        assert_eq!(
            play.stage.find(&format!("Page {far}")),
            row,
            "one in view moves nothing"
        );
        play.stage
            .scroll(row.center(), point(px(0.0), px(2000.0)), gpui::Modifiers::default());
        assert_eq!(play.stage.find("Page 0"), home, "a person scrolls back, and it stays");
        play.set(|held| held.0 = far);
        shown(&mut play, far);
    }
}

/// The button that folds and unfolds the sidebar, 32 square.
fn sidebar_button<H: Clone + 'static>(play: &mut Play<H>, name: &str) -> gpui::Bounds<gpui::Pixels> {
    let names = play.stage.names();
    let found = names.iter().find(|(n, at)| n == name && at.size.width == px(32.0));
    found.unwrap_or_else(|| panic!("no control named {name}")).1
}

/// Folding and unfolding, in a browser's frame and under a window's buttons, with a top bar and without one: each
/// icon and the sidebar button stay where they are in every frame, and a press keeps the focus of the button.
fn rail_folds() {
    for (bare, top, at) in [
        (false, true, (12.0, 7.0)),
        (false, false, (12.0, 7.0)),
        (true, true, (80.0, 7.0)),
        (true, false, (24.0, 50.0)),
    ] {
        let mut play = Play::new(
            (900.0, 400.0),
            (false, bare, top),
            |held: &(bool, bool, bool), _, cx| {
                let fold = put(cx, |held: &mut (bool, bool, bool), to: &bool| held.0 = *to);
                let places =
                    RailGroup::new("watch", [RailEntry::new("map", "Map").icon(icons::MAP_PIN)]).title("Watch");
                let rail = Rail::new("rail", "Tidevann", [places])
                    .on_home(|_, _, _| {})
                    .collapsed(held.0)
                    .on_collapsed_change(fold);
                let mut shell = Shell::new("shell").rail(rail);
                if held.2 {
                    shell = shell.top(TopBar::new("top").trail([Crumb::new("Overview")]));
                }
                desktop::buttons(held.1, shell).into_any_element()
            },
        );
        let motion = Appearance {
            motion: Motion::On,
            ..Appearance::default()
        };
        play.stage.update(|_, cx| set_appearance(motion, cx));
        let entry = play.stage.find("Map").origin;
        let control = sidebar_button(&mut play, "Collapse the navigation");
        // the page is 24 in
        assert_eq!(control.origin, point(px(24.0 + at.0), px(24.0 + at.1)));
        if top {
            let trail = play.stage.find("Overview page").left();
            assert_eq!(trail, px(24.0 + if bare { 276.0 } else { 252.0 }));
        }
        play.stage.press_at(control.center(), 1);
        for _ in 0..12 {
            assert_eq!(play.stage.find("Map").origin, entry);
            assert_eq!(sidebar_button(&mut play, "Expand the navigation"), control);
            play.stage.advance(Duration::from_millis(20));
        }
        assert_eq!(play.stage.find("Map").size.width, px(36.0));
        if top {
            let trail = play.stage.find("Overview page").left();
            assert_eq!(trail, px(24.0 + if bare { 120.0 } else { 69.0 }));
        }
        // the right part of the button too, over the bar beside the rail
        let end = point(control.right() - px(2.0), control.center().y);
        play.stage.press_at(end, 1);
        assert!(!play.held().0);
        for _ in 0..12 {
            assert_eq!(play.stage.find("Map").origin, entry);
            assert_eq!(sidebar_button(&mut play, "Collapse the navigation"), control);
            play.stage.advance(Duration::from_millis(20));
        }
        // the first stop in both states, and the same one after each press
        for folded in [true, false] {
            play.stage.update(|window, cx| window.blur(cx));
            play.stage.keys("tab enter");
            assert_eq!(play.held().0, folded);
            play.stage.keys("enter enter");
            assert_eq!(play.held().0, folded);
        }
    }
}

#[derive(Clone, Default)]
struct Corner {
    folded: bool,
    own: usize,
    binds: bool,
    editor: bool,
}

/// Mod+B presses the button, also from a field. A shortcut of the app for these keys replaces that, and a phone has
/// neither the button nor its keys.
fn sidebar_keys() {
    let build = |held: &Corner, window: &mut Window, cx: &mut Context<crate::play::Page<Corner>>| {
        let fold = put(cx, |held: &mut Corner, to: &bool| held.folded = *to);
        if held.binds {
            let own = put(cx, |held: &mut Corner, _: &()| held.own += 1);
            let keys = Shortcut::new("mod-b", move |window, cx| own(&(), window, cx));
            listen("own", vec![keys], window, cx);
        }
        let typed = window.use_keyed_state("typed", cx, InputState::new);
        let places = RailGroup::new("watch", [RailEntry::new("map", "Map").icon(icons::MAP_PIN)]);
        let text = window.use_keyed_state("text", cx, |window, cx| CodeEditorState::new("harbor", window, cx));
        let shell = Shell::new("shell")
            .child(SearchField::new(&typed).placeholder("Search runs"))
            .child(CodeEditor::new(&text, "Notes"));
        let shell = if held.editor {
            let turn = move |open: &bool, window: &mut Window, cx: &mut App| fold(&!open, window, cx);
            shell.top(TopBar::new("top").sidebar(!held.folded, turn))
        } else {
            let rail = Rail::new("rail", "Tidevann", [places]);
            shell.rail(rail.collapsed(held.folded).on_collapsed_change(fold))
        };
        shell.into_any_element()
    };
    for editor in [false, true] {
        let first = Corner {
            editor,
            ..Corner::default()
        };
        let mut play = Play::new((900.0, 400.0), first.clone(), build);
        play.stage.keys("cmd-b");
        assert!(play.held().folded);
        play.stage.click("Search runs");
        play.stage.keys("cmd-b");
        assert!(!play.held().folded, "a field lets the keys through");
        play.stage.click("Notes");
        play.stage.keys("cmd-b");
        assert!(!play.held().folded, "an editor keeps them");
        play.set(|held| held.binds = true);
        play.stage.update(|window, cx| window.blur(cx));
        play.stage.keys("cmd-b");
        assert_eq!((play.held().folded, play.held().own), (false, 1));
        play.set(|held| held.binds = false);
        play.stage.keys("cmd-b");
        assert_eq!((play.held().folded, play.held().own), (true, 1));

        let mut phone = Play::new((390.0, 400.0), first, build);
        phone
            .stage
            .update(|window, cx| set_window_phone(Some(true), window, cx));
        phone.stage.keys("cmd-b");
        assert!(!phone.held().folded);
        assert!(!phone.stage.has("Hide the sidebar"));
    }
}

/// A launcher with a trail of `steps`, which says what it hears.
#[derive(Clone, Default)]
struct Launched {
    log: Log,
    steps: usize,
    folded: bool,
    many: bool,
}

fn launcher(held: &Launched, _: &mut Window, cx: &mut Context<crate::play::Page<Launched>>) -> gpui::AnyElement {
    fn told(
        cx: &Context<crate::play::Page<Launched>>,
        words: impl Into<String>,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let words = words.into();
        let tell = put(cx, move |held: &mut Launched, _: &()| held.log.push(words.clone()));
        move |window, cx| tell(&(), window, cx)
    }
    let row = |id: &'static str, label: &'static str| PaletteCommand::new(id, label, told(cx, format!("run {id}")));
    let mut rows = vec![
        row("zebra", "Zebra crossing").tab("Go on", told(cx, "tab zebra")),
        row("harbor", "Harbor"),
        row("anchor", "Anchor"),
    ];
    if held.many {
        rows.extend((0..20).map(|i| PaletteCommand::new(format!("more-{i}"), format!("More {i}"), |_, _| {})));
    }
    let unfold = put(cx, |held: &mut Launched, _: &()| held.folded = false);
    let back = put(cx, |held: &mut Launched, _: &()| {
        held.steps = held.steps.saturating_sub(1);
        held.log.push("back".into());
    });
    let palette = CommandPalette::new("launcher", [PaletteGroup::new("", rows)])
        .in_page()
        .filter(PaletteFilter::AsGiven)
        .trail((0..held.steps).map(|i| PaletteStep::new(format!("Step {i}"))))
        .on_back(move |window, cx| back(&(), window, cx))
        .folded(held.folded, move |window, cx| unfold(&(), window, cx))
        .on_query(put(cx, |held: &mut Launched, words: &SharedString| {
            held.log.push(format!("query {words}"))
        }))
        .on_active(put(cx, |held: &mut Launched, id: &Option<SharedString>| {
            held.log.push(format!("on {}", id.as_deref().unwrap_or("none")));
        }))
        .on_height(put(cx, |held: &mut Launched, height: &gpui::Pixels| {
            held.log.push(format!("height {}", f32::from(*height)));
        }))
        .on_close(put(cx, |held: &mut Launched, _: &DialogClose| {
            held.log.push("close".into())
        }));
    div().absolute().inset_0().child(palette).into_any_element()
}

/// What was said since the last look, but how tall it stands.
fn since(play: &mut Play<Launched>) -> Log {
    let mut log = play.held().log;
    play.set(|held| held.log.clear());
    log.retain(|words| !words.starts_with("height"));
    log
}

fn launcher_keys() {
    let mut play = Play::new((720.0, 420.0), Launched::default(), launcher);
    assert_eq!(since(&mut play), ["on zebra"]);
    play.stage.keys("tab");
    play.stage.keys("ctrl-n");
    play.stage.keys("enter");
    // no Tab of its own there
    play.stage.keys("ctrl-p");
    assert_eq!(since(&mut play), ["tab zebra", "on harbor", "run harbor", "on zebra"]);
    // the app's order stands, and the search starts at its first
    play.stage.keys("down");
    play.stage.type_text("a");
    assert_eq!(since(&mut play), ["on harbor", "query a", "on zebra"]);
    play.set(|held| held.steps = 1);
    // a letter goes, then a step, and only then the page
    play.stage.keys("backspace");
    play.stage.keys("backspace");
    assert_eq!(since(&mut play), ["query ", "back"]);
    play.set(|held| held.steps = 1);
    play.stage.type_text("b");
    for _ in 0..3 {
        play.stage.keys("escape");
    }
    assert_eq!(since(&mut play), ["query b", "query ", "back", "close"]);
    play.stage.hover("Anchor");
    assert_eq!(since(&mut play), ["on anchor"]);
}

fn launcher_tells() {
    let tall = |play: &mut Play<Launched>| {
        let log = play.held().log;
        let last = log.iter().rev().find_map(|words| words.strip_prefix("height "));
        last.expect("a height is told").parse::<f32>().unwrap()
    };
    let mut play = Play::new((720.0, 420.0), Launched::default(), launcher);
    let few = tall(&mut play);
    assert!((150.0..250.0).contains(&few), "three rows under the search: {few}");
    play.set(|held| held.many = true);
    let many = tall(&mut play);
    assert!(many > 700.0, "the rows scrolled away count too: {many}");
    play.set(|held| held.folded = true);
    assert_eq!(tall(&mut play), 60.0);
    assert!(!play.stage.has("Harbor"));
    play.stage.keys("down");
    assert!(play.stage.has("Harbor"), "a key for the list unfolds it");
}

fn launcher_lets_go() {
    let mut play = Play::new((720.0, 420.0), Log::new(), |_, _, cx| {
        let slow = PaletteCommand::later("run", "Run nightly-export", |_, cx| {
            let wait = cx.background_executor().timer(Duration::from_secs(60));
            cx.spawn(async move |_| {
                wait.await;
                Err("Too late".into())
            })
        });
        let palette = CommandPalette::new("launcher", [PaletteGroup::new("", [slow])])
            .in_page()
            .on_close(say::<DialogClose>(cx, "closed"));
        div().absolute().inset_0().child(palette).into_any_element()
    });
    play.stage.keys("enter");
    play.stage.keys("escape");
    assert!(play.held().is_empty(), "it holds while the command runs");
    play.stage.advance(Duration::from_secs(6));
    assert!(play.stage.has("Stop waiting"));
    play.stage.keys("escape");
    assert!(!play.stage.has("Stop waiting"));
    play.stage.advance(Duration::from_secs(60));
    play.stage.keys("escape");
    assert_eq!(play.held(), ["closed"]);
}

fn hanging_list() {
    let mut play = Play::new((800.0, 500.0), String::from("harbor"), |held, _, cx| {
        Select::new("project", "Project", ["harbor", "juniper"])
            .value(SharedString::from(held.clone()))
            .on_change(put(cx, |held: &mut String, to: &SharedString| *held = to.to_string()))
            .into_any_element()
    });
    let open = |play: &mut Play<String>| play.stage.update(|window, cx| sokkel_gpui::hangs_open(window, cx));
    assert!(!open(&mut play));
    play.stage.click("Project");
    assert!(open(&mut play));
    play.stage.keys("escape");
    assert!(!open(&mut play));
}

fn window_phone() {
    let mut play = Play::new((500.0, 400.0), (), |_, window, cx| {
        let phone = sokkel_gpui::tokens(window, cx).phone;
        Button::new("size", if phone { "phone" } else { "desktop" }).into_any_element()
    });
    play.stage.update(|_, cx| sokkel_gpui::set_phone(None, cx));
    assert!(play.stage.has("phone"));
    play.stage
        .update(|window, cx| sokkel_gpui::set_window_phone(Some(false), window, cx));
    assert!(play.stage.has("desktop"));
    play.stage
        .update(|window, cx| sokkel_gpui::set_window_phone(None, window, cx));
    assert!(play.stage.has("phone"));
}

fn held_panel() {
    type Held = (Option<PanelHandle>, bool);
    let shell = |held: &Held, _: &mut Window, _: &mut Context<crate::play::Page<Held>>| {
        let Some(handle) = &held.0 else {
            return div().into_any_element();
        };
        let tab = PaneTab::new("facts", "Facts").content(Button::new("copy", "Copy"));
        let turn = handle.clone();
        let shell = Shell::new("shell")
            .route(if held.1 { "stations" } else { "jobs" })
            .panel(SidePanel::new("panel", [tab]))
            .panel_held_by(handle)
            .child(Button::new("turn", "Turn").on_click(move |_, _, cx| turn.toggle(cx)));
        div().absolute().inset_0().child(shell).into_any_element()
    };
    // open, a sheet, and whether the column is kept shown
    let state = |play: &mut Play<Held>| {
        let handle = play.held().0.expect("held");
        play.stage
            .update(|_, cx| (handle.is_open(cx), handle.is_sheet(cx), handle.column(cx)))
    };
    let start = |width: f32| {
        let mut play = Play::new((width, 700.0), (None, false), shell);
        let handle = play.stage.update(|_, cx| PanelHandle::new(true, cx));
        play.set(|held| held.0 = Some(handle));
        play
    };
    let mut wide = start(1300.0);
    assert_eq!(state(&mut wide), (true, false, true));
    wide.stage.click("Hide the panel");
    assert_eq!(state(&mut wide), (false, false, false), "the shell's toggle turns it");
    wide.stage.click("Turn");
    assert_eq!(state(&mut wide), (true, false, true), "and so does the app's");
    let mut narrow = start(900.0);
    assert_eq!(state(&mut narrow), (false, true, true), "no sheet by itself");
    narrow.stage.click("Turn");
    assert_eq!(state(&mut narrow), (true, true, true));
    assert!(narrow.stage.has("Copy"));
    narrow.stage.keys("escape");
    assert_eq!(state(&mut narrow), (false, true, true));
    narrow.stage.click("Turn");
    narrow.set(|held| held.1 = true);
    assert_eq!(state(&mut narrow), (false, true, true), "another page has it shut");
}

/// A bar with `room` for its trail: 12 at each end, and 12 before the end's controls.
fn narrow_trail(room: f32) -> Play<f32> {
    Play::new((700.0, 160.0), room, |room, _, _| {
        div()
            .w(px(*room + 36.0))
            .child(TopBar::new("bar").trail([
                Crumb::new("Harbor and its piers").on_click(|_, _, _| {}),
                Crumb::new("Trips").on_click(|_, _, _| {}),
                Crumb::new("nightly-export"),
            ]))
            .into_any_element()
    })
}

fn the_current_page_keeps_its_place_in_a_narrow_trail() {
    let shown = |room: f32| {
        let mut play = narrow_trail(room);
        let mut has = |name: &str| play.stage.has(name);
        let shown = [has("Harbor and its piers"), has("Trips"), has("nightly-export page")];
        let page = play.stage.find("nightly-export page").size.width;
        (shown, f32::from(page))
    };
    let (all, whole) = shown(500.0);
    assert_eq!(all, [true, true, true]);
    let (places, page) = shown(210.0);
    assert_eq!((places, page), ([true, true, true], whole), "the long place gives way");
    let (places, page) = shown(170.0);
    assert_eq!((places, page), ([false, true, true], whole), "the first place goes");
    let (places, page) = shown(110.0);
    assert_eq!((places, page), ([false, false, true], whole), "both places go");
    let (places, page) = shown(40.0);
    assert_eq!(places, [false, false, true]);
    assert_eq!(page, 40.0, "the page has all the room");
}

fn a_place_that_is_not_drawn_gets_no_focus() {
    let mut play = narrow_trail(170.0);
    play.stage.keys("tab");
    let focused = play.stage.update(|window, cx| window.focused(cx).is_some());
    assert!(focused, "Trips is a link");
    play.stage.keys("enter");
    assert!(!play.stage.has("Harbor and its piers"));
}
