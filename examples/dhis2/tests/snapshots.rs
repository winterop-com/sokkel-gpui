//! The app's pictures, at 2026-11-18 09:00 UTC.

use std::time::Duration;

use dhis2::Workbench;
use gpui::ClipboardItem;
use tidevann_shared::shots::{Act, NOW, Shot, Stage, shot, take};

const MAC: bool = cfg!(target_os = "macos");

/// Pastes over what the field of that name drawn first holds.
fn retype(stage: &mut Stage, name: &str, text: &str) {
    stage.click(name);
    stage.keys(if MAC { "cmd-a" } else { "ctrl-a" });
    let item = ClipboardItem::new_string(text.to_owned());
    stage.update(|_, cx| cx.write_to_clipboard(item));
    stage.keys(if MAC { "cmd-v" } else { "ctrl-v" });
    stage.settle();
}

fn ask(stage: &mut Stage, words: &str) {
    stage.activate();
    stage.keys(if MAC { "cmd-k" } else { "ctrl-k" });
    stage.type_text(words);
    stage.advance(Duration::from_millis(500));
}

/// Has the server run its oldest version, as the palette does.
fn on_the_oldest(stage: &mut Stage) {
    ask(stage, "Run as 2.41");
    stage.keys("enter");
    stage.advance(Duration::from_millis(500));
}

fn shots() -> Vec<Shot<Workbench>> {
    let oldest: Act<Workbench> = |stage, _| on_the_oldest(stage);
    let findings: Act<Workbench> = |stage, _| {
        stage.activate();
        retype(stage, "Numerator", "#{HUck6sTd5p0} / 0\n  + nosuch(#{HUck6sTd5p1})");
        retype(stage, "Name", "Vaccination coverage, tried");
    };
    let offered: Act<Workbench> = |stage, _| {
        stage.activate();
        retype(stage, "Numerator", "");
        stage.type_text("#{Water");
        stage.advance(Duration::from_millis(500));
    };
    let run: Act<Workbench> = |stage, _| stage.click("Run");
    let edited: Act<Workbench> = |stage, _| {
        stage.activate();
        retype(stage, "Condition", "#{water source} == 'river' && nosuch()");
        stage.click("Add");
    };
    let menu: Act<Workbench> = |stage, _| {
        stage.click("Server: tidevann-metadata 2.44, Connected");
        stage.click("Server version");
        stage.advance(Duration::from_millis(500));
    };
    let unknown: Act<Workbench> = |stage, _| {
        on_the_oldest(stage);
        stage.click("On 2.41");
        let names = stage.names();
        let choice = names
            .iter()
            .rev()
            .find(|(name, _)| name == "unknown")
            .expect("a choice");
        stage.press_at(choice.1.center(), 1);
        stage.keys("escape");
        stage.settle();
    };
    vec![
        shot("indicators", "indicators"),
        shot("indicators_oldest", "indicators").dark().act(oldest),
        shot("indicators_phone", "indicators").phone(),
        shot("indicator", "indicators/YDsbJBDpZCz").tall(1100.0),
        shot("indicator_findings", "indicators/HfLcB4WfnnX")
            .tall(1000.0)
            .dark()
            .act(findings),
        shot("indicator_offered", "indicators/u9ViyYYzx0t").act(offered),
        shot("indicator_phone", "indicators/HfLcB4WfnnX").phone(),
        shot("indicator_delete", "indicators/HfLcB4WfnnX").act(|stage, _| stage.click("Delete")),
        shot("validation_rules", "validation-rules"),
        shot("validation_rule", "validation-rules/wkoeUEMtnuV")
            .tall(1100.0)
            .act(run),
        shot("program_rules", "program-rules/VeI3lQlcv8r").tall(1000.0),
        shot("program_rules_edited", "program-rules/fSPJ5u2fwTG")
            .tall(1100.0)
            .dark()
            .act(edited),
        shot("program_rules_phone", "program-rules").phone(),
        shot("data_elements", "data-elements"),
        shot("data_element", "data-elements/oO6UZNMCwl6").dark(),
        shot("org_units", "org-units").tall(1000.0),
        shot("org_unit", "org-units").dark().act(|stage, _| {
            stage.click("Bergen toggle");
            stage.click("Bergen");
        }),
        shot("functions_unknown", "functions").act(unknown),
        shot("server_menu", "functions").act(menu),
        shot("palette", "indicators").act(|stage, _| ask(stage, "vacc")),
        shot("settings", "settings/server"),
    ]
}

fn main() {
    take(NOW, shots());
}
