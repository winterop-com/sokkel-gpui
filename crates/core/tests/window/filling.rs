//! What is filled in step by step, dropped, sent up and agreed to.

use gpui::{Point, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, CodeField, CronField, DialogConfirm, DropZone, DroppedFiles, Fielded, FileLimits, FilterPerson, MenuItem,
    PeopleFilter, Scheme, SchemeToggle, SecretReveal, SplitButton, Step, StepIndicator, TypedConfirmDialog, Upload,
    UploadState, UploadTray, WizardDialog, Zone, col,
};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a split button's halves are two presses", split_halves),
    ("a split button that is shut says why on both", split_shut),
    ("a scheme's switch turns it and says the next", scheme_turned),
    ("people are chosen by their pictures", people_chosen),
    ("a deletion waits for the code to be typed", typed_out),
    ("a deletion at work is not agreed to twice", typed_busy),
    ("a secret shown once is copied", secret_copied),
    ("a secret warns in the app's own words", secret_warned),
    ("a code takes its shape where the caret is", code_shaped),
    ("a schedule is said in words as it is typed", schedule_typed),
    ("a schedule read only shows no presets", schedule_kept),
    ("a step done is gone back to", step_back),
    ("a wizard goes on, back and to its end", wizard_walked),
    ("a wizard's step not ready stays", wizard_held),
    ("uploads are canceled, tried again and cleared", uploads_pressed),
    ("files dropped are taken or turned down", files_dropped),
    ("a note stands after a field's hint", field_noted),
];

fn split_halves() {
    let mut play = Play::new((500.0, 400.0), Vec::<&str>::new(), |_, _, cx| {
        let way = MenuItem::action(
            "Run with options",
            put(cx, |held: &mut Vec<&str>, _| held.push("options")),
        );
        SplitButton::new("run", "Run now", [way.into()])
            .on_click(put(cx, |held: &mut Vec<&str>, _| held.push("run")))
            .into_any_element()
    });
    play.stage.click("Run now");
    assert!(!play.stage.has("Run with options"));
    play.stage.click("More ways");
    play.stage.click("Run with options");
    assert_eq!(play.held(), ["run", "options"]);
    play.stage.keys("shift-tab enter");
    assert_eq!(play.held(), ["run", "options", "run"]);
}

fn split_shut() {
    let mut play = Play::new((500.0, 400.0), false, |_, _, cx| {
        SplitButton::new(
            "run",
            "Run now",
            [MenuItem::action("Run with options", |_, _, _| {}).into()],
        )
        .reason(SharedString::from("The job is paused"))
        .on_click(put(cx, |held: &mut bool, _| *held = true))
        .into_any_element()
    });
    play.stage.click("Run now");
    play.stage.click("More ways");
    assert!(!play.held());
    assert!(!play.stage.has("Run with options"), "{:?}", play.stage.names());
}

fn scheme_turned() {
    let mut play = Play::new((400.0, 200.0), Vec::<Scheme>::new(), |_, _, cx| {
        SchemeToggle::new("scheme")
            .on_change(put(cx, |held: &mut Vec<Scheme>, scheme: &Scheme| held.push(*scheme)))
            .into_any_element()
    });
    play.stage.click("Switch to dark");
    play.stage.click("Switch to light");
    assert_eq!(play.held(), [Scheme::Dark, Scheme::Light]);
}

fn people_chosen() {
    let mut play = Play::new((500.0, 200.0), Vec::<SharedString>::new(), |held, _, cx| {
        let people = ["Astrid Berg", "Gustav Lind"].map(FilterPerson::new);
        PeopleFilter::new("people", people)
            .selected(held.clone())
            .on_select(put(cx, |held: &mut Vec<SharedString>, names: &[SharedString]| {
                *held = names.to_vec()
            }))
            .into_any_element()
    });
    play.stage.click("Show Gustav Lind's items");
    play.stage.keys("shift-tab space");
    assert_eq!(play.held(), ["Gustav Lind", "Astrid Berg"]);
    play.stage.click("Stop showing only Gustav Lind's items");
    assert_eq!(play.held(), ["Astrid Berg"]);
}

fn typed_out() {
    let mut play = Play::new((600.0, 500.0), 0, |_, _, cx| {
        let done = put(cx, |held: &mut i32, _: &()| *held += 1);
        TypedConfirmDialog::new(
            "remove",
            "Remove harbor?",
            "harbor",
            "Remove project",
            move |window, cx| done(&(), window, cx),
        )
        .into_any_element()
    });
    play.stage.type_text("harb");
    play.stage.keys("enter");
    play.stage.click("Remove project");
    assert_eq!(play.held(), 0);
    play.stage.click("Type harbor to confirm.");
    play.stage.keys("end");
    play.stage.type_text("or");
    play.stage.keys("enter");
    assert_eq!(play.held(), 1);
    play.stage.click("Remove project");
    assert_eq!(play.held(), 2);
}

fn typed_busy() {
    let mut play = Play::new((600.0, 500.0), (0, false), |held, _, cx| {
        let done = put(cx, |held: &mut (i32, bool), _: &()| held.0 += 1);
        TypedConfirmDialog::new(
            "remove",
            "Remove harbor?",
            "harbor",
            "Remove project",
            move |window, cx| done(&(), window, cx),
        )
        .busy(held.1)
        .into_any_element()
    });
    play.stage.type_text("harbor");
    play.set(|held| held.1 = true);
    play.stage.keys("enter");
    play.stage.click("Remove project");
    assert_eq!(play.held().0, 0);
}

fn secret_copied() {
    let mut play = Play::new((500.0, 300.0), (), |_, _, _| {
        SecretReveal::new("token", "tv_example_7Qm2")
            .label("Token")
            .autofocus()
            .into_any_element()
    });
    play.stage.keys("tab enter");
    let copied = play
        .stage
        .update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("tv_example_7Qm2"));
    assert!(play.stage.has("Copied"), "{:?}", play.stage.names());
}

fn secret_warned() {
    // a longer warning makes the part higher, so the place below it shows whose words it has
    let below = |own: bool| {
        let mut play = Play::new((300.0, 400.0), own, |own, _, _| {
            let secret = SecretReveal::new("token", "tv_example_7Qm2");
            let secret = match own {
                true => secret.warning("Use it one time. ".repeat(20)),
                false => secret,
            };
            col()
                .w_full()
                .child(secret)
                .child(Button::new("after", "After").on_click(|_, _, _| {}))
                .into_any_element()
        });
        play.stage.find("After").top()
    };
    assert!(below(true) > below(false) + px(60.0));
}

fn code_shaped() {
    let mut play = Play::new((500.0, 300.0), SharedString::default(), |held, _, cx| {
        CodeField::new("code", "Code")
            .value(held.clone())
            .on_change(put(cx, |held: &mut SharedString, code: &SharedString| {
                *held = code.clone()
            }))
            .into_any_element()
    });
    play.stage.click("Code");
    play.stage.type_text("Nightly Export");
    assert_eq!(play.held(), "nightly-export");
    // between two letters, where what is typed goes on from
    play.stage.keys("home right right right");
    play.stage.type_text(" X");
    assert_eq!(play.held(), "nig-xhtly-export");
}

fn schedule_typed() {
    let mut play = Play::new((500.0, 500.0), SharedString::from("0 2 * *"), |held, _, cx| {
        CronField::new("schedule", "Schedule")
            .value(held.clone())
            .from(1_793_928_600_000)
            .zone(Zone::utc())
            .count(2)
            .preset("Every hour", "0 * * * *")
            .on_change(put(cx, |held: &mut SharedString, cron: &SharedString| {
                *held = cron.clone()
            }))
            .into_any_element()
    });
    play.stage.click("Schedule");
    play.stage.keys("end");
    play.stage.type_text(" 1-5");
    assert_eq!(play.held(), "0 2 * * 1-5");
    assert_eq!(
        play.stage.heard().last().map(String::as_str),
        Some("At 02:00 on weekdays")
    );
    play.stage.click("Every hour");
    assert_eq!(play.held(), "0 * * * *");
}

fn schedule_kept() {
    let mut play = Play::new((500.0, 500.0), (), |_, _, _| {
        CronField::new("schedule", "Schedule")
            .value("0 2 * * 1-5")
            .preset("Every hour", "0 * * * *")
            .read_only(true)
            .into_any_element()
    });
    assert!(!play.stage.has("Every hour"));
}

fn steps() -> [Step; 3] {
    ["Name", "Schedule", "Review"].map(Step::new)
}

fn step_back() {
    let mut play = Play::new((700.0, 200.0), 2, |held, _, cx| {
        StepIndicator::new("steps", steps(), *held)
            .on_step(put(cx, |held: &mut usize, step: &usize| *held = *step))
            .into_any_element()
    });
    play.stage.click("Name");
    assert_eq!(play.held(), 0);
    // one still to come is not a button
    assert!(!play.stage.has("Review"));
}

fn wizard_walked() {
    let mut play = Play::new((700.0, 500.0), (0, 0), |held, _, cx| {
        let done = put(cx, |held: &mut (usize, i32), _: &()| held.1 += 1);
        let finish = DialogConfirm::new("Create job", move |_, window, cx| done(&(), window, cx));
        WizardDialog::new("wizard", "New job", steps(), finish)
            .current(held.0)
            .on_current_change(put(cx, |held: &mut (usize, i32), step: &usize| held.0 = *step))
            .into_any_element()
    });
    assert!(!play.stage.has("Back"));
    play.stage.click("Next");
    play.stage.click("Next");
    assert_eq!(play.held(), (2, 0));
    play.stage.click("Back");
    assert_eq!(play.held(), (1, 0));
    play.stage.click("Next");
    play.stage.click("Create job");
    assert_eq!(play.held(), (2, 1));
}

fn wizard_held() {
    let mut play = Play::new((700.0, 500.0), (0, SharedString::default()), |held, _, cx| {
        type Held = (usize, SharedString);
        WizardDialog::new(
            "wizard",
            "New job",
            steps(),
            DialogConfirm::new("Create job", |_, _, _| {}),
        )
        .current(held.0)
        .reason(held.1.is_empty().then(|| "Give it a name".into()))
        .on_current_change(put(cx, |held: &mut Held, step: &usize| held.0 = *step))
        .child(
            CodeField::new("name", "Job")
                .value(held.1.clone())
                .on_change(put(cx, |held: &mut Held, name: &SharedString| held.1 = name.clone())),
        )
        .into_any_element()
    });
    play.stage.click("Next");
    assert_eq!(play.held().0, 0);
    play.stage.click("Job");
    play.stage.type_text("nightly");
    play.stage.click("Next");
    assert_eq!(play.held().0, 1);
}

fn uploads_pressed() {
    type Told = (bool, Vec<String>);
    let mut play = Play::new((500.0, 700.0), (true, Vec::new()), |held: &Told, _, cx| {
        let going = if held.0 {
            UploadState::Uploading(0.4)
        } else {
            UploadState::Done
        };
        let uploads = [
            Upload::new("1", "orders.csv", 4_810_000, going),
            Upload::new("2", "visit.mov", 812_000, UploadState::Failed("Too large".into())),
        ];
        UploadTray::new("tray", uploads)
            .on_cancel(put(cx, |held: &mut Told, id: &SharedString| {
                held.1.push(format!("cancel {id}"))
            }))
            .on_retry(put(cx, |held: &mut Told, id: &SharedString| {
                held.1.push(format!("retry {id}"))
            }))
            .on_clear({
                let clear = put(cx, |held: &mut Told, _: &()| held.1.push("clear".into()));
                move |window, cx| clear(&(), window, cx)
            })
            .into_any_element()
    });
    play.stage.click("Cancel the upload orders.csv");
    assert!(!play.stage.has("Close"), "one is still on its way");
    let retry = play
        .stage
        .names()
        .into_iter()
        .find(|(name, _)| name.starts_with("Retry"))
        .map(|(name, _)| name);
    play.stage.click(&retry.expect("a failed upload can be tried again"));
    play.stage.click("Fold the uploads");
    assert!(!play.stage.has("Cancel the upload orders.csv"));
    play.stage.click("Unfold the uploads");
    play.set(|held| held.0 = false);
    assert_eq!(play.stage.heard(), ["1 done, 1 failed"]);
    play.stage.click("Close");
    assert_eq!(play.held().1, ["cancel 1", "retry 2", "clear"]);
}

fn files_dropped() {
    let mut play = Play::new((500.0, 400.0), (0, 0), |_, _, cx| {
        DropZone::new("zone")
            .limits(FileLimits {
                accept: vec![SharedString::from(".toml")],
                ..FileLimits::default()
            })
            .on_files(put(cx, |held: &mut (usize, usize), files: &DroppedFiles| {
                *held = (files.taken.len(), files.refused.len())
            }))
            .child(div().size(px(300.0)))
            .into_any_element()
    });
    let here = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs");
    let at = Point::new(px(120.0), px(120.0));
    play.stage.hold_files(&[here, source], at);
    play.stage.drop_files();
    assert_eq!(play.held(), (1, 1));
    // the last thing that the person did in this window was to type
    play.set(|held| *held = (0, 0));
    play.stage.keys("a");
    play.stage.hold_files(&[here, source], at);
    play.stage.drop_files();
    assert_eq!(play.held(), (1, 1), "also after a key");
}

fn field_noted() {
    let mut play = Play::new((500.0, 300.0), false, |_, _, cx| {
        let press = put(cx, |held: &mut bool, _: &gpui::ClickEvent| *held = true);
        let press = std::rc::Rc::new(press);
        CodeField::new("name", "Name")
            .hint("As it is on the label")
            .note_ui(move |_, _| {
                let press = press.clone();
                sokkel_gpui::Button::new("who", "Set by the server")
                    .on_click(move |event, window, cx| press(event, window, cx))
                    .into_any_element()
            })
            .into_any_element()
    });
    let name = play.stage.find("Name");
    let note = play.stage.find("Set by the server");
    assert!(note.bottom() <= name.top() + px(1.0), "a note stands over the field");
    play.stage.click("Set by the server");
    assert!(play.held());
}
