//! The person's settings, in a dialog over the editor.

use gpui::{App, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, NumberField, Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, Typed, icons,
};
use tidevann_shared::{appearance_section, settings_dialog};

use crate::app::{Hand, SceneEditor};
use crate::js::number_to_string;
use crate::model::Prefs;

const TIME_SCALES: [f64; 4] = [0.25, 0.5, 1.0, 2.0];

/// One snap step: a number from `min` to `max`, kept only when it is one.
struct Step {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    min: f64,
    max: f64,
    step: f64,
    suffix: Option<&'static str>,
    of: fn(&mut Prefs) -> &mut f64,
}

impl Step {
    fn setting(self, prefs: &Prefs, hand: &Hand) -> Setting {
        let (min, max, of) = (self.min, self.max, self.of);
        let mut field = NumberField::new(self.id, self.title)
            .bare()
            .value(*of(&mut prefs.clone()))
            .min(min)
            .max(max)
            .step(self.step)
            .on_change(hand.hear(move |app, to: &Option<f64>, _, cx| {
                if let Some(to) = to.filter(|to| (min..=max).contains(to)) {
                    app.set_prefs(cx, |prefs| *of(prefs) = to);
                }
            }));
        if let Some(suffix) = self.suffix {
            field = field.suffix(suffix);
        }
        Setting::new(self.title, div().w(px(176.0)).child(field)).description(self.description)
    }
}

fn editing(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let grid = Switch::new("grid", "Ground grid")
        .checked(prefs.grid)
        .on_change(hand.hear(|app, on: &bool, _, cx| app.set_prefs(cx, |prefs| prefs.grid = *on)));
    let settings = [
        Setting::new("Ground grid", grid)
            .description("Draw the ground grid and the X and Z axes under the scene.")
            .keywords(["floor", "axes"]),
        Step {
            id: "snap-move",
            title: "Move snap",
            description: "The step a moved object snaps to while snapping is on.",
            min: 0.05,
            max: 10.0,
            step: 0.05,
            suffix: Some("m"),
            of: |prefs| &mut prefs.snap_move,
        }
        .setting(prefs, hand)
        .keywords(["grid", "step", "position"]),
        Step {
            id: "snap-rotate",
            title: "Rotate snap",
            description: "The step a turned object snaps to while snapping is on.",
            min: 1.0,
            max: 90.0,
            step: 1.0,
            suffix: Some("\u{b0}"),
            of: |prefs| &mut prefs.snap_rotate,
        }
        .setting(prefs, hand)
        .keywords(["angle", "degrees", "step"]),
        Step {
            id: "snap-scale",
            title: "Scale snap",
            description: "The step a scaled object snaps to while snapping is on.",
            min: 0.01,
            max: 1.0,
            step: 0.01,
            suffix: None,
            of: |prefs| &mut prefs.snap_scale,
        }
        .setting(prefs, hand)
        .keywords(["size", "step"]),
    ];
    SettingsSection::new("editing", "Editing", settings).icon(icons::MOVE_3D)
}

fn play(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let scales = TIME_SCALES.map(number_to_string);
    let scales = scales.map(|scale| Segment::new(scale.clone(), format!("{scale}\u{d7}")));
    let scale = Segmented::new("time-scale", "Time scale", scales)
        .value(Some(number_to_string(prefs.time_scale).into()))
        .on_change(hand.hear(|app, to: &SharedString, _, cx| {
            let scale = TIME_SCALES.into_iter().find(|scale| number_to_string(*scale) == *to);
            if let Some(scale) = scale {
                app.set_prefs(cx, |prefs| prefs.time_scale = scale);
            }
        }));
    let setting = Setting::new("Time scale", scale)
        .description("How fast time runs while the scene plays: a quarter, half, normal or double speed.")
        .keywords(["speed", "slow motion", "fast"]);
    SettingsSection::new("play", "Play", [setting]).icon(icons::PLAY)
}

fn data(hand: &Hand) -> SettingsSection {
    let reset = Button::new("reset", "Reset")
        .size(ControlSize::Sm)
        .outline()
        .on_click(hand.press(|app, _, _| app.frame.resetting = true));
    let setting = Setting::new("Reset demo data", reset)
        .description("Puts the scene, its scripts and these preferences back as they first were.");
    SettingsSection::new("data", "Data", [setting])
        .icon(icons::DATABASE)
        .no_reset()
}

pub fn draw(app: &SceneEditor, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let groups = [
        SettingsGroup::new(
            Some("Preferences".into()),
            [
                editing(&app.prefs, hand),
                play(&app.prefs, hand),
                appearance_section::<SceneEditor>(cx),
            ],
        ),
        SettingsGroup::new(Some("This demo".into()), [data(hand)]),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
