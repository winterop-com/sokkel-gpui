use std::time::Duration;

use gpui::{SharedString, div, prelude::*};
use sokkel_gpui::{
    Button, ComponentSection, Day, DayTime, Fielded, InputState, Issue, NumberField, PeriodPicker, PropertyRow,
    QuickAdd, RepeatField, RepeatFrequency, RepeatRule, RepeatedGroup, SignIn, SignInServer, SignInState, TimeRange,
    TimeRangePicker, TreeNode, TreeSelect, Typed, now, periods::PeriodType, set_now, set_today, today,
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
    ("a bare field's mark says its issue", bare_mark),
    ("a clock held stands still", held_clock),
    ("a name of two lines is a handle too", broken_name),
    ("a quick add empties for the next one", quick_adds),
];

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
