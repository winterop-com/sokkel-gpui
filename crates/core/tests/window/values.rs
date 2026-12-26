use gpui::{SharedString, point, prelude::*, px};
use sokkel_gpui::{
    Button, Catalog, ChoiceList, ChoiceOption, Fielded, InlineEdit, MoneyChoiceField, NumberField, OneTimeCodeField,
    Rating, Slider, TagsField, Typed, col, locale,
};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a shut tags field keeps its tags", shut_tags),
    ("a tag taken away leaves the focus in its field", gone_tag),
    ("a shut number offers no way past its bounds", shut_number),
    ("a number has the marks of the locale if asked", localized_number),
    ("an inline number has the marks of the locale", inline_number),
    ("a press on the thumb changes nothing", thumb),
    ("the option chosen is not chosen again", chosen_again),
    ("a rating past its stars is still reached", rating),
    ("a sum set by the app opens Other", other_sum),
    ("a code typed whole is told once", whole_code),
    ("a code being checked stands", checked_code),
    ("one place of a code is typed over", code_place),
];

fn words(tags: &[&'static str]) -> Vec<SharedString> {
    tags.iter().copied().map(SharedString::from).collect()
}

fn shut_tags() {
    let mut play = Play::new((400.0, 200.0), words(&["harbor", "juniper"]), |held, _, cx| {
        TagsField::new("tags", "Tags")
            .value(held.clone())
            .disabled(true)
            .on_change(put(cx, |held: &mut Vec<SharedString>, tags: &[SharedString]| {
                *held = tags.to_vec()
            }))
            .into_any_element()
    });
    play.stage.keys("tab backspace tab backspace");
    assert_eq!(play.held(), words(&["harbor", "juniper"]));
}

fn gone_tag() {
    let mut play = Play::new((400.0, 200.0), words(&["harbor", "juniper"]), |held, _, cx| {
        col()
            .child(Button::new("first", "First").on_click(|_, _, _| {}))
            .child(
                TagsField::new("tags", "Tags")
                    .value(held.clone())
                    .on_change(put(cx, |held: &mut Vec<SharedString>, tags: &[SharedString]| {
                        *held = tags.to_vec()
                    })),
            )
            .into_any_element()
    });
    play.stage.keys("tab tab");
    play.set(|held| {
        held.remove(0);
    });
    play.stage.type_text("larkspur");
    play.stage.keys("enter");
    assert_eq!(play.held(), words(&["juniper", "larkspur"]));
}

fn shut_number() {
    let mut play = Play::new((400.0, 200.0), Some(9.0), |held, _, cx| {
        NumberField::new("count", "Count")
            .max(3.0)
            .value(*held)
            .disabled(true)
            .on_change(put(cx, |held: &mut Option<f64>, value| *held = *value))
            .into_any_element()
    });
    let mark = play
        .stage
        .names()
        .into_iter()
        .map(|(name, _)| name)
        .find(|name| name != "Count");
    play.stage.click(&mark.expect("the mark"));
    let names = play.stage.names();
    assert!(!names.iter().any(|(name, _)| name == "Use 3"), "{names:?}");
    assert_eq!(play.held(), Some(9.0));
}

fn localized_number() {
    let mut play = Play::new((400.0, 300.0), [Some(1250.5); 2], |held, _, cx| {
        // the fields come after the catalog, as in an app
        if locale(cx) != "nb-NO" {
            return col().into_any_element();
        }
        let field = |at: usize, name: &'static str| {
            NumberField::new(name, name)
                .value(held[at])
                .on_change(put(cx, move |held: &mut [Option<f64>; 2], value| held[at] = *value))
        };
        col()
            .gap(px(16.0))
            .child(field(0, "Depth").localized())
            .child(field(1, "Plain"))
            .into_any_element()
    });
    let messages = [("numberField.unreadable", "Skriv et tall")];
    play.stage
        .update(|_, cx| Catalog::new(messages).locale("nb-NO").install(cx));
    let shown = |play: &mut Play<[Option<f64>; 2]>, name: &str| {
        play.stage.click(name);
        play.stage.keys("cmd-a cmd-c");
        play.stage
            .update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
    };
    assert_eq!(shown(&mut play, "Depth").as_deref(), Some("1\u{a0}250,5"));
    play.stage.type_text("2,5");
    assert_eq!(play.held(), [Some(2.5), Some(1250.5)]);

    // the default is plain digits with a point in each locale
    assert_eq!(shown(&mut play, "Plain").as_deref(), Some("1250.5"));
    play.stage.type_text("2,5");
    assert_eq!(play.held(), [Some(2.5), None]);
}

fn thumb() {
    let mut play = Play::new((240.0, 120.0), 0.0, |held, _, cx| {
        Slider::new("level", "Level")
            .value(*held)
            .on_change(put(cx, |held: &mut f64, value| *held = *value))
            .into_any_element()
    });
    let slider = play.stage.find("Level");
    let y = slider.center().y;
    play.stage.press_at(point(slider.left() + px(7.0), y), 1);
    assert_eq!(play.held(), 0.0);
    play.set(|held| *held = 100.0);
    play.stage.press_at(point(slider.right() - px(4.0), y), 1);
    assert_eq!(play.held(), 100.0);
    play.stage.press_at(slider.center(), 1);
    assert_eq!(play.held(), 50.0);
}

fn chosen_again() {
    let mut play = Play::new((400.0, 200.0), (SharedString::from("day"), 0), |held, _, cx| {
        let options = [
            ChoiceOption::new("day", "Every day"),
            ChoiceOption::new("week", "Every week"),
        ];
        ChoiceList::new("often", "How often", options)
            .value(held.0.clone())
            .on_change(put(cx, |held: &mut (SharedString, usize), value: &SharedString| {
                *held = (value.clone(), held.1 + 1);
            }))
            .into_any_element()
    });
    play.stage.click("Every day");
    assert_eq!(play.held().1, 0);
    play.stage.click("Every week");
    assert_eq!(play.held(), ("week".into(), 1));
}

fn rating() {
    let mut play = Play::new((400.0, 200.0), 6, |held, _, cx| {
        Rating::new("stars", "Service")
            .value(*held as f64)
            .on_change(put(cx, |held: &mut usize, stars| *held = *stars))
            .into_any_element()
    });
    play.stage.keys("tab right");
    assert_eq!(play.held(), 2);
}

fn other_sum() {
    let mut play = Play::new((400.0, 240.0), Some(5000), |held, _, cx| {
        col()
            .child(
                MoneyChoiceField::new("gift", "Gift", "USD", [5000, 10_000])
                    .value(*held)
                    .on_change(put(cx, |held: &mut Option<i64>, sum| *held = *sum)),
            )
            .into_any_element()
    });
    let fields = |play: &mut Play<Option<i64>>| play.stage.names().len();
    let shut = fields(&mut play);
    play.set(|held| *held = Some(7700));
    let open = fields(&mut play);
    assert!(open > shut, "a sum that is not offered opens Other");
    play.set(|held| *held = None);
    assert_eq!(fields(&mut play), shut, "none closes it");
}

fn whole_code() {
    let mut play = Play::new((400.0, 200.0), words(&[""]), |held, _, cx| {
        OneTimeCodeField::new("code", "Code")
            .length(4)
            .autofocus()
            .value(held[0].clone())
            .on_change(put(cx, |held: &mut Vec<SharedString>, code: &SharedString| {
                held[0] = code.clone()
            }))
            .on_complete(put(cx, |held: &mut Vec<SharedString>, code: &SharedString| {
                held.push(code.clone())
            }))
            .into_any_element()
    });
    play.stage.type_text("123");
    assert_eq!(play.held(), words(&["123"]));
    play.stage.type_text("4");
    assert_eq!(play.held(), words(&["1234", "1234"]));
    let paste = |play: &mut Play<Vec<SharedString>>, code: &str| {
        let item = gpui::ClipboardItem::new_string(code.to_owned());
        play.stage.update(|_, cx| cx.write_to_clipboard(item));
        play.stage.keys("cmd-v");
    };
    paste(&mut play, "56 78");
    assert_eq!(play.held()[0], "5678", "a paste into a full field is a new code");
    paste(&mut play, "none");
    assert_eq!(play.held()[0], "5678", "one it does not take leaves the code");
}

fn code_place() {
    let mut play = Play::new((400.0, 200.0), words(&["123"]), |held, _, cx| {
        OneTimeCodeField::new("code", "Code")
            .length(4)
            .autofocus()
            .value(held[0].clone())
            .on_change(put(cx, |held: &mut Vec<SharedString>, code: &SharedString| {
                held[0] = code.clone()
            }))
            .on_complete(put(cx, |held: &mut Vec<SharedString>, code: &SharedString| {
                held.push(code.clone())
            }))
            .into_any_element()
    });
    let mut goes = |keys: &'static str, code: &str| {
        play.stage.keys(keys);
        assert_eq!(play.held()[0], code, "after {keys}");
    };
    // over the 2, and on to the 3 as it is typed
    goes("left left 9", "193");
    goes("8", "198");
    goes("7", "1987");
    // in a whole code, still told once
    goes("home 4", "4987");
    goes("delete", "487");
    goes("backspace", "87");
    goes("end 5", "875");
    goes("cmd-a 6", "6");
    assert_eq!(play.held(), words(&["6", "1987"]));
}

fn checked_code() {
    let mut play = Play::new((400.0, 200.0), words(&["1234"]), |held, _, cx| {
        OneTimeCodeField::new("code", "Code")
            .length(4)
            .autofocus()
            .busy(true)
            .value(held[0].clone())
            .on_change(put(cx, |held: &mut Vec<SharedString>, code: &SharedString| {
                held[0] = code.clone()
            }))
            .into_any_element()
    });
    play.stage.keys("backspace");
    assert_eq!(play.held(), words(&["1234"]));
}

fn inline_number() {
    let mut play = Play::new((320.0, 160.0), Some(1250.5), |held: &Option<f64>, _, cx| {
        InlineEdit::number("depth", "Depth", *held)
            .on_save(put(cx, |held: &mut Option<f64>, value| *held = *value))
            .into_any_element()
    });
    let messages = [("edit.save", "Lagre")];
    play.stage
        .update(|_, cx| Catalog::new(messages).locale("nb-NO").install(cx));
    // the editor starts at 1250,5
    play.stage.keys("tab enter end");
    play.stage.type_text("7");
    play.stage.keys("enter");
    assert_eq!(play.held(), Some(1250.57));
    play.stage.keys("enter cmd-a");
    play.stage.type_text("2,5");
    play.stage.keys("enter");
    assert_eq!(play.held(), Some(2.5));
}
