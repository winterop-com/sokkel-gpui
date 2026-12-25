//! What a person does with the expressions, pressed and typed in a window.

use std::time::Duration;

use dhis2::data::metadata::de;
use dhis2::data::program::ordered;
use dhis2::{Kept, Workbench};
use gpui::{ClipboardItem, Entity, point, px};
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, saved, stage};

const ALL: &str = if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" };
const PASTE: &str = if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" };
const PALETTE: &str = if cfg!(target_os = "macos") { "cmd-k" } else { "ctrl-k" };

struct Home {
    stage: Stage,
    app: Entity<Workbench>,
}

impl Home {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Workbench>((1440.0, 1500.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Workbench) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn go(&mut self, path: &str) {
        put(&mut self.stage, &self.app, |app| app.go(path));
        self.stage.settle();
    }

    fn path(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn foot(&mut self) -> String {
        let app = self.app.clone();
        let foot = self.stage.update(|_, cx| app.read(cx).foot(cx));
        foot.expect("the page says how it stands")
    }

    /// Presses the one of that name drawn last, as in a dialog over a page with the same words.
    fn press_last(&mut self, name: &str) {
        let names = self.stage.names();
        let at = names.iter().rev().find(|(one, _)| one == name);
        let at = at.unwrap_or_else(|| panic!("no part named `{name}` among {names:?}"));
        self.stage.press_at(at.1.center(), 1);
    }

    /// Pastes over what a field or an editor holds.
    fn retype(&mut self, name: &str, text: &str) {
        self.stage.click(name);
        self.stage.keys(ALL);
        let item = ClipboardItem::new_string(text.to_owned());
        self.stage.update(|_, cx| cx.write_to_clipboard(item));
        self.stage.keys(PASTE);
        self.stage.settle();
    }

    /// Opens a select and takes one of its choices.
    fn choose(&mut self, field: &str, choice: &str) {
        self.stage.click(field);
        self.press_last(choice);
    }

    fn save(&mut self) {
        self.stage.click("Save");
        saved(&mut self.stage);
    }

    fn run_as(&mut self, version: &'static str) {
        let app = self.app.clone();
        self.stage
            .update(|_, cx| app.update(cx, |app, cx| app.run_as(version, cx)));
    }

    fn order(&mut self) -> Vec<(String, f64)> {
        self.read(|app| {
            let rules = ordered(app.program_rules.rows()).into_iter();
            rules.map(|rule| (rule.name, rule.priority)).collect()
        })
    }
}

fn an_indicator_is_edited_tried_and_saved() {
    let mut home = Home::at("indicators/HfLcB4WfnnX");
    assert_eq!(home.foot(), "Norway, Oct 2026: 89.9%");
    assert!(!home.stage.has("Save"));

    home.retype("Numerator", &format!("#{{{}}} * 2", de().vaccinated.id));
    assert_eq!(home.foot(), "Norway, Oct 2026: 179.9%", "unsaved edits are tried");
    home.stage.click("Discard");
    assert_eq!(home.foot(), "Norway, Oct 2026: 89.9%");
    assert!(!home.stage.has("Save"));

    home.retype("Name", "Doses given");
    home.choose("Type", "Number (\u{d7}1)");
    assert_eq!(home.foot(), "Norway, Oct 2026: 0.9");
    home.save();
    assert!(!home.stage.has("Save"), "nothing is left to save");
    let name = home.read(|app| app.indicators.get("HfLcB4WfnnX").map(|one| one.name.clone()));
    assert_eq!(name.as_deref(), Some("Doses given"));
}

fn a_broken_expression_is_said_and_never_breaks() {
    let mut home = Home::at("indicators/HfLcB4WfnnX");
    let deep = "(".repeat(3_000);
    for broken in ["#{", "if(1,", "nosuch(1)", "\u{1f600}\n\"", deep.as_str()] {
        home.retype("Numerator", broken);
        assert_eq!(home.foot(), "The expressions do not run as written", "{broken:.20}");
    }
}

fn an_item_is_put_in_by_its_name() {
    let mut home = Home::at("indicators/HfLcB4WfnnX");
    home.stage.click("Numerator");
    home.stage.keys(ALL);
    home.stage.type_text("#{Refer");
    home.stage.advance(Duration::from_millis(500));
    home.stage.keys("enter");
    home.save();
    let written = home.read(|app| app.indicators.get("HfLcB4WfnnX").map(|one| one.numerator.clone()));
    let written = written.expect("the indicator");
    assert!(written.starts_with(&format!("#{{{}", de().referrals.id)), "{written}");
}

fn a_unit_under_it_is_gone_into() {
    let mut home = Home::at("indicators/HfLcB4WfnnX");
    home.stage.click("Vestland");
    assert!(home.foot().starts_with("Vestland, Oct 2026: 92.6%"));
    assert!(home.stage.has("Bergen"));
}

fn an_indicator_is_made_and_deleted() {
    let mut home = Home::at("indicators");
    home.stage.click("New");
    saved(&mut home.stage);
    let made = home.read(|app| {
        app.indicators
            .rows()
            .iter()
            .find(|one| one.code == "IND_NEW_010")
            .cloned()
    });
    let made = made.expect("an indicator is made");
    assert_eq!(home.path(), format!("indicators/{}", made.id));

    home.stage.click("Delete");
    home.press_last("Delete");
    saved(&mut home.stage);
    assert_eq!(home.path(), "indicators");
    assert_eq!(home.read(|app| app.indicators.rows().len()), 9);
    home.go(&format!("indicators/{}", made.id));
    assert!(!home.stage.has("Delete"), "a uid that is gone opens nothing");
}

fn a_search_and_a_filter_keep_rows_out() {
    let mut home = Home::at("indicators");
    home.stage.click("Type");
    home.press_last("Per thousand");
    home.stage.keys("escape");
    assert!(home.stage.has("Referrals per 1,000 visits"));
    assert!(!home.stage.has("Visits per day"));
    home.press_last("Search");
    home.stage.type_text("water");
    home.stage.settle();
    assert!(!home.stage.has("Referrals per 1,000 visits"));
    home.go("validation-rules");
    home.go("indicators");
    assert!(home.stage.has("Visits per day"), "a page left forgets its search");
}

fn a_rule_is_run_and_lists_its_violations() {
    let mut home = Home::at("validation-rules/wkoeUEMtnuV");
    assert_eq!(home.foot(), "Not run yet");
    home.stage.click("Run");
    assert_eq!(home.foot(), "5 violations of 142 pairs tried");
    home.choose("Operator", "Greater than or equal to (>=)");
    assert_eq!(
        home.foot(),
        "5 violations of 142 pairs tried",
        "a run stands until the next"
    );
    home.choose("To", "Nov 2025");
    home.stage.click("Run");
    assert!(home.foot().ends_with("of 13 pairs tried"), "{}", home.foot());
    home.retype("Left side", "nosuch(1)");
    home.stage.click("Run");
    assert!(home.foot().ends_with("of 13 pairs tried"), "it does not run");
    // the toasts over the bar go first
    home.stage.advance(Duration::from_secs(20));
    home.save();
    let left = home.read(|app| app.validation_rules.get("wkoeUEMtnuV").map(|one| one.left.clone()));
    assert_eq!(left.as_deref(), Some("nosuch(1)"));
}

fn a_validation_rule_is_made_and_deleted() {
    let mut home = Home::at("validation-rules");
    home.stage.click("New");
    saved(&mut home.stage);
    let id = home.read(|app| {
        let mut rules = app.validation_rules.rows().iter();
        rules.find(|one| one.code == "VR_NEW_005").map(|one| one.id.clone())
    });
    assert_eq!(home.path(), format!("validation-rules/{}", id.expect("a rule is made")));
    home.stage.click("Delete");
    home.press_last("Delete");
    saved(&mut home.stage);
    assert_eq!(home.path(), "validation-rules");
    assert_eq!(home.read(|app| app.validation_rules.rows().len()), 4);
}

fn the_form_reacts_as_it_is_filled() {
    let mut home = Home::at("program-rules");
    assert_eq!(home.foot(), "3 rules acting on the form");
    assert!(home.stage.has("Reason not treated"));
    home.stage.click("Yes");
    assert!(!home.stage.has("Reason not treated"));
    home.press_last("Water source");
    home.press_last("Well");
    assert!(!home.stage.has("Follow-up date"), "the risk is low now");
    // the form's own, over the fields'
    home.stage.click("Clear");
    assert_eq!(
        home.foot(),
        "3 rules acting on the form",
        "two fields hidden and a score of 1"
    );
}

fn a_program_rule_is_edited_and_saved() {
    let mut home = Home::at("program-rules/fSPJ5u2fwTG");
    home.retype("Message", "Boil it first.");
    assert!(home.stage.has("Boil it first."), "the form follows the edit");
    home.go("program-rules/Zk0b7lnXBWS");
    assert!(!home.stage.has("Save"));
    home.go("program-rules/fSPJ5u2fwTG");
    assert!(home.stage.has("Save"), "the edit was kept");
    home.stage.click("Discard");
    assert!(!home.stage.has("Boil it first."));

    home.stage.click("Add");
    home.retype("Condition", "nosuch()");
    assert!(home.foot().ends_with(", 1 rule that cannot run"), "{}", home.foot());
    home.save();
    assert!(!home.stage.has("Save"));
    let rule = home.read(|app| app.program_rules.get("fSPJ5u2fwTG").cloned());
    let rule = rule.expect("the rule");
    assert_eq!((rule.condition.as_str(), rule.actions.len()), ("nosuch()", 2));
}

fn dragging_a_rule_numbers_them_again() {
    let mut home = Home::at("program-rules");
    let (from, to) = (
        home.stage.find("Samples short of target"),
        home.stage.find("Risk score"),
    );
    home.stage
        .drag(from.center(), point(to.center().x, to.origin.y + px(2.0)));
    saved(&mut home.stage);
    let order = home.order();
    let names: Vec<&str> = order.iter().map(|(name, _)| name.as_str()).take(3).collect();
    assert_eq!(
        names,
        ["Reason only when untreated", "Samples short of target", "Risk score"]
    );
    let priorities: Vec<f64> = order.iter().map(|(_, priority)| *priority).collect();
    assert_eq!(priorities, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
}

fn a_program_without_rules_says_so() {
    let mut home = Home::at("program-rules");
    home.stage.click("New");
    saved(&mut home.stage);
    assert_eq!(home.order().last(), Some(&("New rule 8".to_owned(), 8.0)));
    for _ in 0..8 {
        home.stage.click("Delete");
        home.press_last("Delete");
        saved(&mut home.stage);
    }
    assert!(home.order().is_empty());
    assert!(!home.stage.has("Delete"));
    home.stage.click("New");
    saved(&mut home.stage);
    assert_eq!(home.order(), [("New rule 1".to_owned(), 1.0)]);
}

fn an_older_server_knows_less() {
    let mut home = Home::at("indicators");
    home.stage.click("Server: tidevann-metadata 2.44, Connected");
    home.stage.click("What this version knows");
    assert_eq!(home.path(), "functions");
    home.go("indicators/HfLcB4WfnnX");
    home.retype("Numerator", &format!("removeZeros(#{{{}}})", de().vaccinated.id));
    assert_eq!(home.foot(), "Norway, Oct 2026: 89.9%");
    home.run_as("2.41");
    assert_eq!(home.foot(), "The expressions do not run as written");
    home.go("settings/server");
    home.press_last("2.44");
    assert_eq!(home.read(|app| app.version), "2.44");
}

fn a_unit_is_found_in_the_hierarchy() {
    let mut home = Home::at("org-units");
    home.stage.click("Bergen");
    assert!(home.path().starts_with("org-units/"));
    assert!(home.stage.has("Copy the request"));
    home.stage.click("Norway");
    assert_eq!(home.path(), "org-units");
    home.press_last("Search");
    home.stage.type_text("Voss");
    home.stage.settle();
    assert!(!home.stage.has("Lofoten"));
}

fn a_data_element_names_its_readers() {
    let mut home = Home::at("data-elements");
    home.stage.click("Outpatient visits");
    assert_eq!(home.path(), format!("data-elements/{}", de().visits.id));
    home.press_last("Referrals per 1,000 visits");
    assert_eq!(home.path(), "indicators/pupQ0kW2Yu5");
    home.go(&format!("data-elements/{}", de().visits.id));
    home.stage.click("Close");
    assert_eq!(home.path(), "data-elements");
}

fn the_palette_finds_and_switches() {
    let mut home = Home::at("indicators");
    home.stage.keys(PALETTE);
    home.stage.type_text("Run as 2.42");
    home.stage.settle();
    home.stage.keys("enter");
    assert_eq!(home.read(|app| app.version), "2.42");
    home.stage.keys(PALETTE);
    home.stage.type_text("Lofoten");
    home.stage.advance(Duration::from_millis(500));
    home.stage.keys("enter");
    assert!(home.path().starts_with("org-units/"), "{}", home.path());
}

fn a_reset_puts_the_demo_back() {
    let mut home = Home::at("indicators");
    let fresh = home.read(|app| app.kept());
    home.run_as("2.41");
    home.stage.click("New");
    saved(&mut home.stage);
    let kept = home.read(|app| app.kept());
    assert_ne!(kept, fresh);
    let text = serde_json::to_string(&kept).expect("it is written");
    let back: Kept = serde_json::from_str(&text).expect("it is read");
    assert_eq!(back, kept);
    let mut other = Home::at("indicators");
    let app = other.app.clone();
    other
        .stage
        .update(|window, cx| app.update(cx, |app, cx| app.restore(back, window, cx)));
    assert_eq!(
        other.read(|app| (app.version, app.indicators.rows().len())),
        ("2.41", 10)
    );

    home.go("settings/demo");
    home.press_last("Reset");
    home.press_last("Reset");
    home.stage.settle();
    assert_eq!(home.read(|app| app.kept()), fresh);
}

fn main() {
    run(&[
        (
            "an indicator is edited, tried and saved",
            an_indicator_is_edited_tried_and_saved,
        ),
        (
            "a broken expression is said and never breaks",
            a_broken_expression_is_said_and_never_breaks,
        ),
        ("an item is put in by its name", an_item_is_put_in_by_its_name),
        ("a unit under it is gone into", a_unit_under_it_is_gone_into),
        ("an indicator is made and deleted", an_indicator_is_made_and_deleted),
        (
            "a search and a filter keep rows out",
            a_search_and_a_filter_keep_rows_out,
        ),
        (
            "a rule is run and lists its violations",
            a_rule_is_run_and_lists_its_violations,
        ),
        (
            "a validation rule is made and deleted",
            a_validation_rule_is_made_and_deleted,
        ),
        ("the form reacts as it is filled", the_form_reacts_as_it_is_filled),
        ("a program rule is edited and saved", a_program_rule_is_edited_and_saved),
        ("dragging a rule numbers them again", dragging_a_rule_numbers_them_again),
        ("a program without rules says so", a_program_without_rules_says_so),
        ("an older server knows less", an_older_server_knows_less),
        ("a unit is found in the hierarchy", a_unit_is_found_in_the_hierarchy),
        ("a data element names its readers", a_data_element_names_its_readers),
        ("the palette finds and switches", the_palette_finds_and_switches),
        ("a reset puts the demo back", a_reset_puts_the_demo_back),
    ]);
}
