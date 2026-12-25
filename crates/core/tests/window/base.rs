//! The clock, the tokens and the parts the others stand on.

use gpui::{Entity, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, ColorField, ConfirmDialog, Day, Dialog, DialogConfirm, InputState, Menu, MenuItem, Popover, Select,
    SelectField, SelectOption, SubmitKey, TextField, TextareaState, Tooltip, Typed as _, Zone, col, focus,
    markdown_embeds, probe, set_today, set_zone, text_width, today, tokens, tracked, zone,
};

use sokkel_gpui_testkit::Stage;

use crate::{Held, Test, stage};

pub const TESTS: &[Test] = &[
    ("today is the zone's day", today_is_the_zones_day),
    (
        "a color field shows a value that is no color",
        a_color_field_shows_a_value_that_is_no_color,
    ),
    ("Enter sends a text area's text", enter_sends_an_area),
    ("Cmd or Ctrl and Enter send a text area's text", mod_enter_sends_an_area),
    ("a markdown text's embeds are gathered", embeds_are_gathered),
    ("a menu's submenu opens by key", a_submenu_opens_by_key),
    ("up opens a menu on its last row", up_opens_a_menu_on_its_last_row),
    (
        "a select lives through options taken away",
        a_select_lives_through_options_taken_away,
    ),
    ("a long list draws those in view", a_long_list_draws_those_in_view),
    (
        "a closed select gathers the letters typed",
        a_closed_select_gathers_the_letters_typed,
    ),
    (
        "a select's own option picked again is no change",
        an_option_picked_again_is_no_change,
    ),
    ("a busy select keeps the focus", a_busy_select_keeps_the_focus),
    ("a dialog opens on its confirm", a_dialog_opens_on_its_confirm),
    (
        "a closing dialog leaves the focus the app moved",
        a_closing_dialog_leaves_the_focus_the_app_moved,
    ),
    (
        "a title with a line break is one line",
        a_title_with_a_line_break_is_one_line,
    ),
    ("escape hides a tooltip", escape_hides_a_tooltip),
    ("a tap shows a tooltip", a_tap_shows_a_tooltip),
    ("a shut text field is no tab stop", a_shut_text_field_is_no_tab_stop),
    ("a select opens as the app says", a_select_opens_as_the_app_says),
    (
        "a popover keeps the focus of what goes away",
        a_popover_keeps_the_focus_of_what_goes_away,
    ),
    (
        "a dialog keeps the focus of what goes away",
        a_dialog_keeps_the_focus_of_what_goes_away,
    ),
    ("joined letters are not tracked", joined_letters_are_not_tracked),
    (
        "a pressed select lies over its trigger",
        a_pressed_select_lies_over_its_trigger,
    ),
    (
        "a button with an address is followed",
        a_button_with_an_address_is_followed,
    ),
];

fn today_is_the_zones_day() {
    let (mut stage, _) = stage((), |_, _, _| gpui::div());
    stage.update(|_, cx| {
        assert_eq!(today(cx), sokkel_gpui_testkit::TODAY);
        set_today(None, cx);
        // two zones a day apart never share a date
        set_zone(Zone::fixed("Ahead", 12 * 60), cx);
        let ahead = today(cx);
        set_zone(Zone::fixed("Behind", -12 * 60), cx);
        assert_eq!(today(cx), ahead.plus(-1));
        assert_eq!(zone(cx).name(), "Behind");
        set_today(Some(Day::from_ymd(2026, 1, 2)), cx);
        assert_eq!(today(cx).to_string(), "2026-01-02");
    });
}

fn a_color_field_shows_a_value_that_is_no_color() {
    let values = ["teal", "", "#fff", "#12345", "#\u{e5}\u{e5}\u{e5}", "rgb(0, 106, 160)"];
    let (mut stage, _) = stage(values, |values, _, _| {
        let fields = values.iter().enumerate().flat_map(|(at, value)| {
            let field = |id: String| {
                ColorField::new(SharedString::from(id), format!("Color {at}")).value(Some((*value).into()))
            };
            [
                field(format!("plain-{at}")).into_any_element(),
                field(format!("alpha-{at}")).alpha().into_any_element(),
            ]
        });
        col().w(px(300.0)).children(fields)
    });
    stage.click("Color 0");
    stage.keys("alt-down");
}

fn a_submenu_opens_by_key() {
    let (mut stage, moved) = stage(None::<&'static str>, |_, _, cx| {
        let pick = |place: &'static str| {
            let view = cx.entity();
            MenuItem::action(place, move |_, _, cx| {
                view.update(cx, |view, _| view.state = Some(place))
            })
        };
        let items = [
            pick("Rename").into(),
            MenuItem::sub("Move to", [pick("Harbor").into(), pick("Juniper").into()]),
        ];
        Menu::new("more", items).trigger(|menu, _, _| Button::new("more", "More").on_click(menu.toggles()))
    });
    stage.keys("tab down down right down enter");
    stage.update(|_, cx| assert_eq!(moved.read(cx).state, Some("Juniper")));
    assert!(!stage.has("Rename"), "the whole menu closes");
}

fn up_opens_a_menu_on_its_last_row() {
    let (mut stage, chosen) = stage(None::<&'static str>, |_, _, cx| {
        let items = ["First", "Second", "Last"].map(|name| {
            let view = cx.entity();
            MenuItem::action(name, move |_, _, cx| view.update(cx, |view, _| view.state = Some(name))).into()
        });
        Menu::new("more", items).trigger(|menu, _, _| Button::new("more", "More").on_click(menu.toggles()))
    });
    stage.keys("tab up enter");
    stage.update(|_, cx| assert_eq!(chosen.read(cx).state, Some("Last")));
    stage.keys("down enter");
    stage.update(|_, cx| assert_eq!(chosen.read(cx).state, Some("First")));
}

/// A select's options, its value and every change told.
struct Choosing {
    options: Vec<&'static str>,
    value: Option<SharedString>,
    told: Vec<SharedString>,
}

fn choosing(
    options: &[&'static str],
    value: Option<&'static str>,
) -> (sokkel_gpui_testkit::Stage, gpui::Entity<Held<Choosing>>) {
    let state = Choosing {
        options: options.to_vec(),
        value: value.map(Into::into),
        told: Vec::new(),
    };
    stage(state, |state, _, cx| {
        Select::new(
            "person",
            "Person",
            state.options.iter().map(|name| SelectOption::from(*name)),
        )
        .value(state.value.clone())
        .on_change(cx.listener(|this, value: &SharedString, _, cx| {
            this.state.told.push(value.clone());
            this.state.value = Some(value.clone());
            cx.notify();
        }))
    })
}

fn a_select_lives_through_options_taken_away() {
    let (mut stage, view) = choosing(&["Ada", "Grace", "Linus", "Margaret"], None);
    stage.keys("tab down end");
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state.options.truncate(2);
            cx.notify();
        })
    });
    stage.keys("down g enter");
    stage.update(|_, cx| assert_eq!(view.read(cx).state.told, ["Grace"]));
}

fn a_long_list_draws_those_in_view() {
    let names: Vec<&'static str> = (0..3000).map(|at| &*format!("Station {at}").leak()).collect();
    let (mut stage, view) = choosing(&names, None);
    let stations = |stage: &mut sokkel_gpui_testkit::Stage| {
        let names = stage.names();
        names.iter().filter(|(name, _)| name.starts_with("Station ")).count()
    };
    stage.keys("tab down");
    assert!((5..100).contains(&stations(&mut stage)));
    stage.keys("end");
    stage.settle();
    assert!(stage.has("Station 2999"), "the end is in view");
    stage.keys("enter");
    stage.update(|_, cx| assert_eq!(view.read(cx).state.told, ["Station 2999"]));
}

fn a_closed_select_gathers_the_letters_typed() {
    let (mut stage, view) = choosing(&["Ada", "Ginny", "Grace", "Rolf"], None);
    stage.keys("tab");
    stage.type_text("gr");
    stage.update(|_, cx| assert_eq!(view.read(cx).state.value.as_deref(), Some("Grace")));
}

fn an_option_picked_again_is_no_change() {
    let (mut stage, view) = choosing(&["Ada", "Grace"], Some("Grace"));
    stage.keys("tab down enter");
    assert!(!stage.has("Ada"), "the list closes");
    stage.update(|_, cx| assert!(view.read(cx).state.told.is_empty()));
}

fn a_busy_select_keeps_the_focus() {
    let (mut stage, view) = stage(false, |busy, _, _| {
        use sokkel_gpui::Fielded as _;
        col()
            .child(SelectField::new("person", "Person", ["Ada", "Grace"]).busy(*busy))
            .child(Button::new("after", "After"))
    });
    stage.keys("tab");
    let before = stage.update(|window, cx| window.focused(cx));
    assert!(before.is_some());
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state = true;
            cx.notify();
        })
    });
    stage.keys("down");
    assert!(!stage.has("Ada"), "it takes no choice");
    stage.keys("tab shift-tab");
    let after = stage.update(|window, cx| window.focused(cx));
    assert_eq!(after, before, "it stands in the tab order");
}

fn a_dialog_opens_on_its_confirm() {
    let (mut stage, view) = stage(0, |_, _, cx| {
        let confirm = DialogConfirm::new("Delete", cx.listener(|this, _, _, _| this.state += 1));
        ConfirmDialog::new("ask", "Delete the run?", confirm).focus_confirm()
    });
    stage.keys("enter");
    stage.update(|_, cx| assert_eq!(view.read(cx).state, 1));
}

fn a_closing_dialog_leaves_the_focus_the_app_moved() {
    #[derive(Default)]
    struct Page {
        asking: bool,
        moves: bool,
    }
    let (mut stage, view) = stage(Page::default(), |page, window, cx| {
        let row = focus("row", window, cx).handle;
        let close = cx.listener({
            let row = row.clone();
            move |this, _: &gpui::ClickEvent, window, cx| {
                this.state.asking = false;
                if this.state.moves {
                    window.focus(&row, cx);
                }
                cx.notify();
            }
        });
        col()
            .child(Button::new("open", "Open").on_click(cx.listener(|this, _, _, cx| {
                this.state.asking = true;
                cx.notify();
            })))
            .child(gpui::div().id("row").track_focus(&row.tab_stop(true)).child("A row"))
            .when(page.asking, |p| {
                p.child(ConfirmDialog::new("ask", "Go on?", DialogConfirm::new("Go on", close)))
            })
    });
    stage.keys("tab");
    let opener = stage.update(|window, cx| window.focused(cx));
    stage.keys("enter");
    stage.click("Go on");
    assert_eq!(
        stage.update(|window, cx| window.focused(cx)),
        opener,
        "back where it was"
    );
    stage.update(|_, cx| view.update(cx, |view, _| view.state.moves = true));
    stage.keys("enter");
    stage.click("Go on");
    let now = stage.update(|window, cx| window.focused(cx));
    assert!(now.is_some() && now != opener, "where the app sent it");
}

fn a_title_with_a_line_break_is_one_line() {
    let (mut stage, _) = stage((), |_, window, cx| {
        let t = tokens(window, cx);
        let words: SharedString = "Nightly\nexport".into();
        let wide = text_width(&words, sokkel_gpui::TextRole::Body, &t, window);
        gpui::div().w(wide).child(tracked(words, 0.1))
    });
    stage.settle();
}

fn escape_hides_a_tooltip() {
    let (mut stage, _) = stage((), |_, _, _| {
        Button::new("save", "Save")
            .tooltip(Tooltip::new("Saves it").drawn(|_, _| gpui::div().relative().child(sokkel_gpui::probe("the tip"))))
    });
    stage.keys("tab");
    assert!(stage.has("the tip"));
    stage.keys("escape");
    assert!(!stage.has("the tip"));
    stage.keys("shift-tab tab");
}

fn a_tap_shows_a_tooltip() {
    let (mut stage, _) = stage((), |_, window, cx| {
        let tip = Tooltip::new("Why")
            .tap()
            .drawn(|_, _| gpui::div().child(probe("the tip")));
        let shut = gpui::div().w(px(80.0)).h(px(24.0)).child(probe("Shut"));
        col()
            .gap(px(80.0))
            .pt(px(80.0))
            .child(tip.on("shut", false, shut, window, cx))
            .child(Button::new("after", "After"))
    });
    stage.tap("Shut");
    assert!(stage.has("the tip"));
    stage.tap("Shut");
    assert!(!stage.has("the tip"), "the next tap hides it");
    stage.tap("Shut");
    stage.tap("After");
    assert!(!stage.has("the tip"), "wherever it is");
    stage.tap("Shut");
    stage.advance(std::time::Duration::from_secs(5));
    assert!(!stage.has("the tip"), "and so does the time");
}

/// A text area that keeps what it sent, and whether it is busy.
fn sending(key: SubmitKey) -> (Stage, Entity<Held<(bool, Vec<SharedString>)>>) {
    use sokkel_gpui::Fielded as _;
    let (mut stage, view) = stage((false, Vec::new()), move |(busy, _), window, cx| {
        let area = window.use_keyed_state("area", cx, TextareaState::new);
        let emptied = area.clone();
        let view = cx.entity();
        TextField::area(&area, "Note")
            .busy(*busy)
            .on_submit(key, move |text, window, cx| {
                let text = text.clone();
                view.update(cx, |view, _| view.state.1.push(text));
                emptied.update(cx, |area, cx| area.set_value("", window, cx));
            })
    });
    stage.activate();
    stage.click("Note");
    (stage, view)
}

fn sent(stage: &mut Stage, view: &Entity<Held<(bool, Vec<SharedString>)>>) -> Vec<SharedString> {
    stage.update(|_, cx| view.read(cx).state.1.clone())
}

fn enter_sends_an_area() {
    let (mut stage, view) = sending(SubmitKey::Enter);
    stage.type_text("Two");
    stage.keys("shift-enter");
    stage.type_text("lines");
    assert!(sent(&mut stage, &view).is_empty());
    stage.keys("enter");
    assert_eq!(sent(&mut stage, &view), ["Two\nlines"]);
    stage.type_text("One");
    stage.keys(if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    });
    assert_eq!(
        sent(&mut stage, &view),
        ["Two\nlines", "One"],
        "and the first left nothing"
    );
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state.0 = true;
            cx.notify();
        })
    });
    stage.settle();
    stage.keys("enter");
    assert_eq!(sent(&mut stage, &view).len(), 2, "a busy field sends nothing");
}

fn mod_enter_sends_an_area() {
    let (mut stage, view) = sending(SubmitKey::ModEnter);
    stage.type_text("Two");
    stage.keys("enter");
    stage.type_text("lines");
    assert!(sent(&mut stage, &view).is_empty());
    stage.keys(if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    });
    assert_eq!(sent(&mut stage, &view), ["Two\nlines"]);
}

fn embeds_are_gathered() {
    let text = "---\ntitle: \"![[not this]]\"\n---\n![[Quay 1]]\n\nSee ![[a link]] here.\n\n```\n![[code]]\n```\n\n\
                > ![[Rota#Week 32|the week]]\n\n- ![[Quay 1]]\n\n![[plan.png]]\n";
    let found = markdown_embeds(text);
    let found: Vec<_> = found.iter().map(|one| (&*one.note, one.heading.as_deref())).collect();
    assert_eq!(found, [("Quay 1", None), ("Rota", Some("Week 32"))]);
}

fn a_shut_text_field_is_no_tab_stop() {
    use sokkel_gpui::Fielded as _;
    let (mut stage, view) = stage(0, |_, window, cx| {
        let line = window.use_keyed_state("line", cx, |window, cx| {
            InputState::new(window, cx).default_value("Bergen")
        });
        let area = window.use_keyed_state("area", cx, |window, cx| {
            TextareaState::new(window, cx).default_value("Two\nlines")
        });
        col()
            .child(TextField::new(&line, "Place").disabled(true))
            .child(TextField::area(&area, "Note").disabled(true))
            .child(Button::new("after", "After").on_click(cx.listener(|this, _, _, _| this.state += 1)))
    });
    assert!(stage.has("Place") && stage.has("Note"));
    stage.keys("tab enter");
    stage.update(|_, cx| assert_eq!(view.read(cx).state, 1));
}

fn a_select_opens_as_the_app_says() {
    let (mut stage, view) = stage((true, Vec::new()), |(open, _), _, cx| {
        Select::new("person", "Person", ["Ada", "Grace"])
            .open(*open)
            .on_open_change(cx.listener(|this, open: &bool, _, _| this.state.1.push(*open)))
    });
    assert!(stage.has("Grace"));
    stage.keys("escape");
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.state.1, [false]);
            cx.notify();
        })
    });
    stage.settle();
    assert!(stage.has("Grace"), "the app has not shut it");
    stage.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.state.0 = false;
            cx.notify();
        })
    });
    stage.settle();
    assert!(!stage.has("Grace"));
}

fn a_popover_keeps_the_focus_of_what_goes_away() {
    let (mut stage, _) = stage(false, |gone, _, cx| {
        let (gone, go) = (
            *gone,
            cx.listener(|this, _, _, cx| {
                this.state = true;
                cx.notify();
            }),
        );
        Popover::new("more")
            .trigger(|list, _, _| Button::new("more", "More").on_click(list.toggles()))
            .content(move |_, _, _, _| {
                col()
                    .child(Button::new("stay", "Stay"))
                    .when(!gone, |c| c.child(Button::new("go", "Go").on_click(go)))
            })
    });
    stage.keys("tab");
    let before = stage.update(|window, cx| window.focused(cx));
    stage.keys("enter tab tab enter");
    stage.settle();
    assert!(stage.has("Stay") && !stage.has("Go"));
    stage.keys("escape");
    stage.settle();
    assert!(!stage.has("Stay"), "it still hears the keys");
    let left = stage.update(|window, cx| window.focused(cx));
    assert_eq!(left, before, "the focus is where it was");
}

fn a_dialog_keeps_the_focus_of_what_goes_away() {
    let (mut stage, view) = stage((true, 0), |(more, _), _, cx| {
        Dialog::new("people", "People")
            .on_close(cx.listener(|this, _, _, _| this.state.1 += 1))
            .when(*more, |dialog| {
                dialog.child(Button::new("go", "Go").on_click(cx.listener(|this, _, _, cx| {
                    this.state.0 = false;
                    cx.notify();
                })))
            })
    });
    stage.click("Go");
    stage.settle();
    assert!(!stage.has("Go"));
    stage.keys("escape");
    stage.update(|_, cx| assert_eq!(view.read(cx).state.1, 1));
}

fn joined_letters_are_not_tracked() {
    let arabic = "\u{645}\u{631}\u{62d}\u{628}\u{627}";
    let lines = [
        ("joined", arabic, 0.5),
        ("joined plain", arabic, 0.0),
        ("marked", "cafe\u{301}", 0.5),
        ("whole", "caf\u{e9}", 0.5),
    ];
    let (mut stage, _) = stage(lines, |lines, _, _| {
        col().items_start().children(
            lines
                .iter()
                .map(|(name, words, em)| gpui::div().relative().child(tracked(*words, *em)).child(probe(*name))),
        )
    });
    let mut wide = |name| stage.find(name).size.width;
    assert_eq!(wide("joined"), wide("joined plain"));
    assert!((wide("marked") - wide("whole")).abs() < px(1.0));
}

fn a_pressed_select_lies_over_its_trigger() {
    let (mut stage, _) = stage(px(0.0), |down, _, _| {
        div().pt(*down).child(
            Select::new("person", "Person", ["Ada", "Grace", "Linus", "Margaret"]).value(SharedString::from("Linus")),
        )
    });
    let place = |stage: &mut sokkel_gpui_testkit::Stage| {
        let trigger = stage.find("Person");
        (trigger, stage.find("Linus"))
    };
    // at the window's top there is no room over it
    stage.click("Person");
    let (trigger, row) = place(&mut stage);
    assert!(row.top() > trigger.bottom());
    stage.keys("escape");
    let (mut stage, _) = crate::stage((), |_, _, _| {
        div().pt(px(150.0)).child(
            Select::new("person", "Person", ["Ada", "Grace", "Linus", "Margaret"]).value(SharedString::from("Linus")),
        )
    });
    stage.click("Person");
    let (trigger, row) = place(&mut stage);
    assert!(
        (row.center().y - trigger.center().y).abs() <= px(1.0),
        "{row:?} on {trigger:?}"
    );
    stage.keys("escape");
    // the keyboard opens it under
    stage.keys("enter");
    let (trigger, row) = place(&mut stage);
    assert!(row.top() > trigger.bottom());
}

fn a_button_with_an_address_is_followed() {
    let (mut stage, view) = stage(Vec::<String>::new(), |_, _, _| {
        Button::new("docs", "Read more").href(SharedString::from("/docs/pipelines"))
    });
    stage.update(|_, cx| {
        let view = view.clone();
        sokkel_gpui::set_link_opener(cx, move |href, _, cx| {
            view.update(cx, |view, _| view.state.push(href.to_owned()))
        });
    });
    stage.click("Read more");
    stage.keys("tab enter");
    stage.update(|_, cx| assert_eq!(view.read(cx).state, ["/docs/pipelines"; 2]));
}
