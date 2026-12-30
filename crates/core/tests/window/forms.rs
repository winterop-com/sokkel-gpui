use std::time::Duration;

use gpui::{App, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    ApiParamHint, ApiPlayground, ApiPlaygroundState, ApiRequest, ApiSent, Button, ComponentSection, DateTimeField, Day,
    DayTime, Fielded, InputState, Issue, NumberField, PeriodPicker, PromptDialog, PropertyRow, QuickAdd, RepeatField,
    RepeatFrequency, RepeatRule, RepeatedGroup, SavedView, SavedViews, SelectField, SelectOption, SettingRow, SignIn,
    SignInIdentifier, SignInServer, SignInState, SignInValues, TimeRange, TimeRangePicker, TreeNode, TreeSelect, Typed,
    Unfoldable, col, now, periods::PeriodType, probe, set_now, set_today, today,
};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a time that does not read holds Apply", unread_time),
    ("a repeat's number is cleared and typed anew", retyped),
    ("a day both months show takes a press in each", second_month),
    ("Other keeps the period chosen", other_period),
    ("a row removed leaves the focus to the next", gone_row),
    ("a tree select forgets its search", forgotten_search),
    ("a tree select opens with a branch unfolded", unfolded_branch),
    ("a component is turned off by its tick", component_off),
    ("a server typed is told once typing pauses", server_asked),
    ("an email to sign in with is checked as one", email_checked),
    (
        "Enter on a button of the sign-in form presses only that",
        sign_in_buttons,
    ),
    ("a view's name is saved from its field, not from Cancel", view_unsaved),
    ("a bare field's mark says its issue", bare_mark),
    ("a clock held stands still", held_clock),
    ("a name of two lines is a handle too", broken_name),
    ("a quick add empties for the next one", quick_adds),
    ("what two unfoldables hold keeps apart", apart),
    ("a form's issue puts the focus on its field", sent_to),
    ("a parameter's name is completed", named_param),
    ("a bare field has a width of its own", bare_width),
    ("a prompt for a secret tells what was typed", secret_asked),
    ("a long hint wraps below its label", long_hint),
    ("a moment is typed to the second", typed_seconds),
];

fn apart() {
    let mut play = Play::new((500.0, 400.0), (), |_, _, _| {
        let one = |id: &'static str, name: &'static str, inside: &'static str| {
            let more = Unfoldable::new("more", inside).child(div().child(probe(format!("What {inside} holds"))));
            Unfoldable::new(id, name).default_open(true).child(more)
        };
        col()
            .child(one("harbor", "Harbor", "Harbor's more"))
            .child(one("juniper", "Juniper", "Juniper's more"))
            .into_any_element()
    });
    play.stage.click("Harbor's more");
    assert!(play.stage.has("What Harbor's more holds"));
    assert!(!play.stage.has("What Juniper's more holds"));
}

fn bare_width() {
    let mut play = Play::new((700.0, 300.0), (), |_, _, _| {
        let days = NumberField::new("days", "Days").bare().value(30.0);
        div()
            .w_full()
            .child(SettingRow::new("keep", "Keep runs").control(days))
            .into_any_element()
    });
    let width = play.stage.find("Days").size.width;
    assert!(width > px(150.0), "{width}");
}

fn secret_asked() {
    let mut play = Play::new((700.0, 500.0), 0, |_, _, cx| {
        let tell = put(cx, |held: &mut usize, typed: &SharedString| *held = typed.len());
        PromptDialog::new("prompt", "Sign in", "Token")
            .secret()
            .on_submit(tell)
            .into_any_element()
    });
    assert!(play.stage.has("Sign in dialog"));
    play.stage.type_text("larkspur");
    play.stage.keys("enter");
    assert_eq!(play.held(), 8);
}

fn long_hint() {
    // a note has always wrapped, so the control below a hint of the same words is at the same height
    let words = "in English, Norwegian or Filipino, and never longer than one line of the printed label";
    let top = |held: bool| {
        let mut play = Play::new((348.0, 300.0), (held, words), |(hint, words), _, _| {
            let field = NumberField::new("days", "Days").value(30.0);
            match hint {
                true => field.hint(*words).into_any_element(),
                false => field.note(*words).into_any_element(),
            }
        });
        play.stage.find("Days").top()
    };
    assert_eq!(top(true), top(false));
}

fn typed_seconds() {
    let mut play = Play::new(
        (500.0, 200.0),
        Some(SharedString::from("2026-11-18T09:15:42")),
        |held, _, cx| {
            let tell = put(cx, |held: &mut Option<SharedString>, moment: &Option<SharedString>| {
                held.clone_from(moment)
            });
            DateTimeField::new("began", "Began")
                .seconds()
                .value(held.clone())
                .on_change(tell)
                .into_any_element()
        },
    );
    play.stage.click("Began");
    play.stage.keys("cmd-a");
    play.stage.type_text("2026-11-18 10:20:07");
    play.stage.keys("enter");
    assert_eq!(play.held(), Some("2026-11-18T10:20:07".into()));
}

fn sent_to() {
    let mut play = Play::new((500.0, 400.0), None, |_, window, cx| {
        let handle = |name: &'static str, window: &mut Window, cx: &mut App| {
            let kept = window.use_keyed_state(name, cx, |_, cx| cx.focus_handle());
            kept.read(cx).clone()
        };
        let (period, place) = (handle("period-focus", window, cx), handle("place-focus", window, cx));
        let (to_period, to_place) = (period.clone(), place.clone());
        let tell = put(cx, |held: &mut Option<SharedString>, id: &SharedString| {
            *held = Some(id.clone())
        });
        col()
            .child(Button::new("a", "Go to the period").on_click(move |_, window, cx| window.focus(&to_period, cx)))
            .child(Button::new("b", "Go to the place").on_click(move |_, window, cx| window.focus(&to_place, cx)))
            .child(PeriodPicker::new("period", "Period", PeriodType::Monthly).focus(period))
            .child(
                SelectField::new(
                    "place",
                    "Place",
                    [SelectOption::new("harbor", "Harbor"), "juniper".into()],
                )
                .focus(place)
                .on_change(tell),
            )
            .into_any_element()
    });
    play.stage.activate();
    play.stage.click("Go to the place");
    play.stage.keys("j");
    assert_eq!(play.held(), Some("juniper".into()));
    play.stage.click("Go to the period");
    play.stage.keys("down");
    assert!(play.stage.has("Other period"), "{:?}", play.stage.names());
}

fn named_param() {
    let mut play = Play::new((700.0, 700.0), 0, |_, window, cx| {
        let state = window.use_keyed_state("state", cx, |window, cx| {
            ApiPlaygroundState::new(&ApiRequest::get("/forms"), window, cx)
        });
        let sent = put(cx, |sent: &mut usize, _: &ApiSent| *sent += 1);
        ApiPlayground::new(&state, "https://records.example.org/api", |_, _, _| {
            Task::ready(Err("Down.".into()))
        })
        .param_hints(|_| vec![ApiParamHint::new("count"), ApiParamHint::new("page")])
        .on_sent(sent)
        .into_any_element()
    });
    play.stage.activate();
    play.stage.click("Add a parameter");
    play.stage.type_text("co");
    play.stage.keys("down");
    play.stage.keys("enter");
    assert!(play.stage.has("Remove count"), "{:?}", play.stage.names());
    assert_eq!(play.held(), 0, "the key that takes a name does not send");
    play.stage.keys("enter");
    assert_eq!(play.held(), 1);
}

fn quick_adds() {
    let mut play = Play::new((500.0, 300.0), Vec::<String>::new(), |held, window, cx| {
        let typed = window.use_keyed_state("typed", cx, InputState::new);
        let twice = held.len() > 2;
        QuickAdd::new(&typed)
            .placeholder("Add a task")
            .check(|task| (task == "no").then_some("Not that one."))
            .refused(twice.then(|| "Two are enough.".into()))
            .on_add(put(cx, |held: &mut Vec<String>, task: &SharedString| {
                held.push(task.to_string())
            }))
            .into_any_element()
    });
    play.stage.click("Add a task");
    play.stage.type_text(" one ");
    play.stage.keys("enter");
    play.stage.keys("enter");
    play.stage.type_text("two");
    play.stage.click("Add");
    assert_eq!(play.held(), ["one", "two"], "trimmed, and nothing for an empty field");
    play.stage.type_text("no");
    play.stage.keys("enter");
    assert!(play.stage.has("Not that one."));
    play.stage.keys("escape");
    assert!(!play.stage.has("Not that one."));
    play.stage.type_text("three");
    play.stage.keys("enter");
    assert_eq!(play.held(), ["one", "two", "three"]);
    assert!(play.stage.has("Two are enough."));
    play.stage.type_text("s");
    play.stage.keys("enter");
    assert_eq!(play.held().last().unwrap(), "threes", "what is refused stays typed");
}

fn server_asked() {
    let mut play = Play::new((1000.0, 700.0), Vec::<String>::new(), |_, window, cx| {
        let state = window.use_keyed_state("state", cx, SignInState::new);
        div()
            .absolute()
            .inset_0()
            .child(
                SignIn::new("door", "Harbor", &state)
                    .server(SignInServer::Typed)
                    .on_server(put(cx, |held: &mut Vec<String>, at: &SharedString| {
                        held.push(at.to_string())
                    })),
            )
            .into_any_element()
    });
    let pause = Duration::from_millis(500);
    play.stage.type_text("harbor");
    play.stage.advance(Duration::from_millis(100));
    play.stage.type_text(".example");
    assert!(play.held().is_empty(), "not while typing");
    play.stage.advance(pause);
    play.stage.advance(pause);
    assert_eq!(play.held(), ["harbor.example"]);
}

fn email_checked() {
    let mut play = Play::new((1000.0, 700.0), Vec::<String>::new(), |_, window, cx| {
        let state = window.use_keyed_state("state", cx, SignInState::new);
        let sent = put(cx, |held: &mut Vec<String>, values: &SignInValues| {
            held.push(values.user.to_string())
        });
        let door = SignIn::new("door", "Harbor", &state).identifier(SignInIdentifier::Email);
        div()
            .absolute()
            .inset_0()
            .child(door.on_submit(sent))
            .into_any_element()
    });
    assert!(play.stage.has("Email") && !play.stage.has("Username"));
    play.stage.type_text("ada");
    play.stage.click("Password");
    play.stage.type_text("tide");
    play.stage.keys("enter");
    assert!(play.held().is_empty(), "a name is no address");
    // the focus is back in the address, and typing on there mends it
    play.stage.keys("end");
    play.stage.type_text("@harbor.example ");
    play.stage.keys("enter");
    assert_eq!(play.held(), ["ada@harbor.example"], "without the space after it");
}

fn sign_in_buttons() {
    let mut play = Play::new((1000.0, 700.0), Vec::<&str>::new(), |_, window, cx| {
        let state = window.use_keyed_state("state", cx, SignInState::new);
        let sent = put(cx, |held: &mut Vec<&str>, _: &SignInValues| held.push("password"));
        let page = cx.entity();
        let other = Button::new("other", "Continue with Harbor").on_click(move |_, _, cx| {
            page.update(cx, |page, cx| {
                page.held.push("harbor");
                cx.notify();
            })
        });
        let door = SignIn::new("door", "Harbor", &state).alternatives([other]);
        div()
            .absolute()
            .inset_0()
            .child(door.on_submit(sent))
            .into_any_element()
    });
    play.stage.type_text("ada");
    play.stage.click("Password");
    play.stage.type_text("tide");
    play.stage.keys("tab enter");
    assert!(play.held().is_empty(), "Show password sends nothing");
    assert!(play.stage.has("Hide the password"));
    let mut pressed = Vec::new();
    for _ in 0..3 {
        play.stage.keys("tab enter");
        pressed = play.held();
        if pressed.last() == Some(&"harbor") {
            break;
        }
    }
    assert_eq!(pressed, ["password", "harbor"], "each button once");
}

fn view_unsaved() {
    let mut play = Play::new((600.0, 500.0), Vec::<String>::new(), |_, _, cx| {
        let save = cx.entity();
        let views = SavedViews::new("views", [SavedView::new("own", "Own runs", 1)], None, 2);
        views
            .on_save_new(move |_, name, _, cx| {
                save.update(cx, |page, cx| {
                    page.held.push(name.to_string());
                    cx.notify();
                })
            })
            .into_any_element()
    });
    let open = |play: &mut Play<Vec<String>>, name: &str| {
        play.stage.click("Views");
        play.stage.click("Save as new view");
        play.stage.type_text(name);
    };
    open(&mut play, "Harbor");
    play.stage.keys("tab enter");
    assert!(play.held().is_empty(), "Cancel saves nothing");
    open(&mut play, "Juniper");
    play.stage.keys("tab tab enter");
    assert_eq!(play.held(), ["Juniper"], "the button saves it once");
    open(&mut play, "Larkspur");
    play.stage.keys("enter");
    assert_eq!(play.held(), ["Juniper", "Larkspur"]);
}

fn broken_name() {
    let mut play = Play::new((500.0, 300.0), (), |_, _, _| {
        PropertyRow::new("load", "Load\nof all")
            .child(NumberField::new("load", "Load").bare().scrub().value(4.0))
            .into_any_element()
    });
    assert!(play.stage.has("Load"));
}

fn bare_mark() {
    let mut play = Play::new((500.0, 300.0), (), |_, _, _| {
        NumberField::new("load", "Load")
            .bare()
            .value(4.0)
            .issues([Issue::critical("One at the most.")])
            .into_any_element()
    });
    assert!(play.stage.has("One at the most."), "the mark goes by its issue");
}

fn held_clock() {
    let mut play = Play::new((400.0, 200.0), Vec::<i64>::new(), |_, _, _| div().into_any_element());
    let noon = (20_773 * 24 + 12) * 3_600_000;
    play.stage.update(|window, cx| {
        set_now(Some(noon), cx);
        assert_eq!((now(cx), today(cx)), (noon, day("2026-11-16")));
        set_today(Some(day("2026-11-20")), cx);
        assert_eq!((now(cx), today(cx)), (noon, day("2026-11-20")));
        set_now(None, cx);
        assert_ne!(now(cx), noon);
        window.refresh();
    });
}

fn day(text: &str) -> Day {
    Day::parse(text).expect("a day")
}

fn unread_time() {
    let span = TimeRange::Span {
        from: DayTime::new(day("2026-11-09"), "09:00"),
        to: DayTime::new(day("2026-11-12"), "17:30"),
    };
    let mut play = Play::new((900.0, 700.0), span.clone(), |held, _, cx| {
        TimeRangePicker::new("range")
            .value(held.clone())
            .times()
            .today(day("2026-11-16"))
            .default_open(true)
            .on_change(put(cx, |held: &mut TimeRange, range: &TimeRange| *held = range.clone()))
            .into_any_element()
    });
    play.stage.click("End time");
    play.stage.keys("end backspace backspace backspace backspace backspace");
    play.stage.click("Apply");
    assert_eq!(play.held(), span, "an emptied time");
    play.stage.type_text("25:00");
    play.stage.click("Apply");
    assert_eq!(play.held(), span, "a time past the day");
    play.stage.click("End time");
    play.stage.keys("end backspace backspace backspace backspace backspace");
    play.stage.type_text("18:15");
    play.stage.click("Apply");
    let TimeRange::Span { to, .. } = play.held() else {
        panic!("a span")
    };
    assert_eq!(to.time, "18:15");
}

fn retyped() {
    let rule = RepeatRule::new(RepeatFrequency::Daily).interval(12).count(10);
    let mut play = Play::new((600.0, 500.0), Some(rule), |held, _, cx| {
        RepeatField::new("repeat", day("2026-12-03"))
            .value(held.clone())
            .on_change(put(cx, |held: &mut Option<RepeatRule>, rule: &Option<RepeatRule>| {
                *held = rule.clone()
            }))
            .into_any_element()
    });
    play.stage.click("Every");
    play.stage.keys("end backspace backspace");
    play.stage.type_text("5");
    assert_eq!(play.held().expect("a rule").interval, 5);
    // out of bounds it stays typed, and the rule as it was
    play.stage.type_text("00");
    assert_eq!(play.held().expect("a rule").interval, 50);
    play.stage.keys("backspace backspace backspace");
    play.stage.type_text("7");
    assert_eq!(play.held().expect("a rule").interval, 7);
}

fn second_month() {
    let span = TimeRange::days(day("2026-10-05"), day("2026-10-06"));
    let mut play = Play::new((900.0, 700.0), span, |held, _, cx| {
        TimeRangePicker::new("range")
            .value(held.clone())
            .default_month(day("2026-10-01"))
            .today(day("2026-10-08"))
            .default_open(true)
            .on_change(put(cx, |held: &mut TimeRange, range: &TimeRange| *held = range.clone()))
            .into_any_element()
    });
    let name = play
        .stage
        .names()
        .into_iter()
        .filter(|(name, _)| name.contains("November 1, 2026"));
    let last = name
        .map(|(_, at)| at)
        .max_by(|a, b| a.left().partial_cmp(&b.left()).expect("numbers"))
        .expect("the day in both months");
    play.stage.press_at(last.center(), 1);
    play.stage.click("Apply");
    assert_eq!(play.held(), TimeRange::days(day("2026-10-05"), day("2026-11-01")));
}

fn other_period() {
    let mut play = Play::new((400.0, 700.0), Some(SharedString::from("2026W45")), |held, _, cx| {
        PeriodPicker::new("week", "Week", PeriodType::Weekly)
            .today(day("2026-11-16"))
            .value(held.clone())
            .default_open(true)
            .on_change(put(cx, |held: &mut Option<SharedString>, id: &Option<SharedString>| {
                *held = id.clone()
            }))
            .into_any_element()
    });
    // Other stands last
    play.stage.keys("end enter");
    assert_eq!(play.held().as_deref(), Some("2026W45"));
    play.stage.click("Period id");
    play.stage.type_text("w9");
    assert_eq!(play.held(), None);
    play.stage.keys("backspace backspace");
    play.stage.type_text("2026W10");
    assert_eq!(play.held().as_deref(), Some("2026W10"));
}

fn gone_row() {
    let rows = ["harbor", "juniper", "larkspur"].map(SharedString::from).to_vec();
    let mut play = Play::new((500.0, 600.0), rows, |held, _, cx| {
        let group = RepeatedGroup::new("stops", "Stops").on_remove(put(cx, |held: &mut Vec<SharedString>, at| {
            held.remove(*at);
        }));
        held.iter()
            .fold(group, |group, name| {
                group.row(name.clone(), Button::new(name.clone(), name.clone()))
            })
            .into_any_element()
    });
    play.stage.keys("tab enter enter");
    assert_eq!(play.held(), ["larkspur"]);
}

fn forgotten_search() {
    let mut play = Play::new((500.0, 600.0), Vec::<SharedString>::new(), |held, _, cx| {
        let nodes = vec![TreeNode::new("harbor", "Harbor"), TreeNode::new("juniper", "Juniper")];
        TreeSelect::new("place", "Place", nodes)
            .value(held.clone())
            .on_change(put(cx, |held: &mut Vec<SharedString>, ids: &[SharedString]| {
                *held = ids.to_vec()
            }))
            .into_any_element()
    });
    play.stage.click("Place");
    play.stage.type_text("jun");
    play.stage.click("Juniper");
    assert_eq!(play.held(), [SharedString::from("juniper")]);
    play.stage.click("Place");
    assert!(play.stage.has("Harbor"), "{:?}", play.stage.names());
}

fn unfolded_branch() {
    let mut play = Play::new((500.0, 600.0), (), |_, _, _| {
        let nodes = vec![TreeNode::new("harbor", "Harbor").children([TreeNode::new("pier", "North pier")])];
        TreeSelect::new("place", "Place", nodes)
            .default_expanded(["harbor"])
            .default_open(true)
            .into_any_element()
    });
    assert!(play.stage.has("North pier"), "{:?}", play.stage.names());
}

fn component_off() {
    let mut play = Play::new((400.0, 200.0), None, |_, _, cx| {
        ComponentSection::new("light", "Light")
            .default_enabled(true)
            .on_enabled_change(put(cx, |held: &mut Option<bool>, on: &bool| *held = Some(*on)))
            .into_any_element()
    });
    play.stage.keys("tab tab space");
    assert_eq!(play.held(), Some(false));
}
