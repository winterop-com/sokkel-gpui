//! Beside a camera: its controls and what it is doing, and its zones.

use gpui::{AnyElement, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, Chip, ControlSize, DescriptionList, Fact, Fielded as _, PaneTab, PanelSection, PropertyGroup, PropertyRow,
    Segment, Segmented, SidePanel, TextField, col, icons, row,
};
use sokkel_gpui_media::{CameraControl, CameraMove, CameraPreset};

use super::quiet;
use crate::app::{Cameras, Hand};
use crate::data::{State, Tone, ZoneKind, ZoneRow};
use crate::format::Clock;
use crate::sim::world::{CameraSpec, HOME, Label};

pub fn draw(
    app: &mut Cameras,
    spec: &'static CameraSpec,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Cameras>,
) -> SidePanel {
    let turn = spec
        .turns
        .then(|| PanelSection::new("Turn").child(control(app, spec, hand)));
    let camera = PanelSection::new("Camera")
        .last(true)
        .child(facts(app, spec, &Clock::read(cx)));
    let zone = app.on_camera.chosen_on(&app.watch, spec.id).cloned();
    let title = zone.as_ref().map_or("Zones".to_owned(), |zone| zone.name.clone());
    let zones = match zone {
        Some(zone) => editor(app, &zone, hand, window, cx),
        None => zones(app, spec, hand, window, cx),
    };
    SidePanel::new(
        "camera-panel",
        [
            PaneTab::new("camera", "Camera")
                .icon(icons::VIDEO)
                .content(col().children(turn).child(camera)),
            PaneTab::new("zones", "Zones")
                .icon(icons::SPLINE)
                .content(PanelSection::new(title).last(true).child(zones)),
        ],
    )
}

fn control(app: &Cameras, spec: &'static CameraSpec, hand: &Hand) -> CameraControl {
    let id = spec.id;
    let row = app.watch.cameras.get(id);
    let at = row.and_then(|row| row.preset.clone()).map(SharedString::from);
    CameraControl::new(format!("{id}-control"))
        .presets(
            spec.presets
                .iter()
                .map(|preset| CameraPreset::new(preset.id, preset.name)),
        )
        .preset(at)
        .disabled(!row.is_some_and(|row| row.state.sends()))
        .on_move(hand.hear(move |app, to: &Option<CameraMove>, _, cx| app.pan(id, *to, cx)))
        .on_zoom(hand.hear(move |app, to: &i8, _, cx| app.zoom(id, *to, cx)))
        .on_home(hand.press(move |app, _, _| app.watch.send(id, HOME, None)))
        .on_preset(hand.hear(move |app, to: &SharedString, _, _| {
            if let Some(preset) = spec.presets.iter().find(|preset| *to == preset.id) {
                app.watch.send(id, preset.view, Some(preset.id));
            }
        }))
}

fn facts(app: &Cameras, spec: &CameraSpec, clock: &Clock) -> DescriptionList {
    let row = app.watch.cameras.get(spec.id);
    let since = row.and_then(|row| row.recording_since);
    let raised = app.watch.alerts.rows().iter().filter(|alert| alert.camera == spec.id);
    let followed = app.on_camera.followed.as_ref().filter(|(on, _)| *on == spec.id);
    let zoom = app.watch.view_of(spec.id).zoom;
    DescriptionList::new([
        Fact::new("State", row.map_or("", |row| State::word(row.state))),
        Fact::new("Zoom", format!("{zoom:.1}\u{d7}")).numeric(),
        Fact::new(
            "Recording",
            since.map_or("Not recording".to_owned(), |since| {
                format!("Since {}", clock.time(since))
            }),
        ),
        Fact::new("Alerts", raised.count().to_string()).numeric(),
        Fact::new(
            "Following",
            followed.map_or("Nothing; press a box to follow it".into(), |(_, thing)| thing.clone()),
        ),
    ])
    .small()
}

/// The camera's zones, and the ways to draw another.
fn zones(app: &Cameras, spec: &'static CameraSpec, hand: &Hand, window: &Window, cx: &Context<Cameras>) -> AnyElement {
    if app.on_camera.drawing.is_some_and(|(on, _)| on == spec.id) {
        let help = "Press the picture for each corner, then Enter or a double press to finish. Escape gives up.";
        let stop = Button::new("give-up", "Give up")
            .size(ControlSize::Sm)
            .outline()
            .on_click(hand.press(|app, _, _| app.on_camera.drawing = None));
        return col()
            .gap(px(12.0))
            .child(quiet(help, window, cx))
            .child(div().flex().child(stop))
            .into_any_element();
    }
    let sends = app.watch.state_of(spec.id).is_some_and(State::sends);
    let draw = |id: &'static str, label: &'static str, icon, kind: ZoneKind| {
        let on = spec.id;
        Button::new(id, label)
            .size(ControlSize::Sm)
            .outline()
            .icon(icon)
            .disabled(!sends)
            .on_click(hand.press(move |app, _, _| app.on_camera.drawing = Some((on, kind))))
    };
    let own = app.watch.zones_on(spec.id).map(|zone| {
        let id = SharedString::from(zone.id.clone());
        let icon = match zone.tone {
            Tone::Primary => icons::CIRCLE_OFF,
            Tone::Warning | Tone::Critical => icons::CIRCLE,
        };
        Button::new(id.clone(), zone.name.clone())
            .size(ControlSize::Sm)
            .ghost()
            .full()
            .leading()
            .icon(icon)
            .on_click(hand.press(move |app, _, _| app.on_camera.chosen = Some(id.clone())))
    });
    let own: Vec<_> = own.collect();
    let none = own.is_empty().then(|| quiet("No zones on this camera.", window, cx));
    col()
        .gap(px(12.0))
        .child(
            row()
                .flex_wrap()
                .gap(px(8.0))
                .child(draw("draw-zone", "Draw a zone", icons::PENCIL, ZoneKind::Region))
                .child(draw("draw-line", "Draw a line", icons::MOVE, ZoneKind::Line)),
        )
        .children(none)
        .child(col().gap(px(8.0)).children(own))
        .into_any_element()
}

/// The chosen zone's name, how loud it is and what it watches for, and the way to remove it.
fn editor(
    app: &mut Cameras,
    zone: &ZoneRow,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Cameras>,
) -> AnyElement {
    let id = SharedString::from(zone.id.clone());
    if app.on_camera.named.as_ref() != Some(&id) {
        // unset meanwhile, so the words put in the field rename no zone
        app.on_camera.named = None;
        let name = zone.name.clone();
        app.on_camera
            .name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        app.on_camera.named = Some(id.clone());
    }
    let toned = id.clone();
    let change = hand.hear(move |app, to: &SharedString, _, _| {
        if let Some(tone) = Tone::ALL.into_iter().find(|tone| *to == tone.key()) {
            app.watch.zones.update(&toned, |zone| zone.tone = tone).ok();
        }
    });
    let tones = [
        (Tone::Primary, "Count"),
        (Tone::Warning, "Warn"),
        (Tone::Critical, "Alert"),
    ];
    let tones = tones.map(|(tone, word)| Segment::new(tone.key(), word));
    let tone = Segmented::new("zone-tone", "Tone", tones)
        .fill()
        .value(SharedString::from(zone.tone.key()))
        .on_change(change);
    let labels = Label::ALL.map(|label| {
        let id = id.clone();
        let flip = hand.press(move |app, _, _| {
            let flip = |zone: &mut ZoneRow| match zone.labels.iter().position(|one| *one == label) {
                Some(nth) => {
                    zone.labels.remove(nth);
                }
                None => zone.labels.push(label),
            };
            app.watch.zones.update(&id, flip).ok();
        });
        Chip::new(label.key(), label.words())
            .selected(zone.labels.contains(&label))
            .on_click(flip)
    });
    let name = TextField::new(&app.on_camera.name, "Name")
        .hide_label()
        .size(ControlSize::Sm);
    let done = Button::new("done", "Done")
        .size(ControlSize::Sm)
        .outline()
        .on_click(hand.press(|app, _, _| app.on_camera.chosen = None));
    let remove = Button::new("remove", "Remove")
        .size(ControlSize::Sm)
        .ghost()
        .icon(icons::TRASH_2)
        .on_click(hand.press(move |app, _, _| {
            app.on_camera.chosen = None;
            app.watch.zones.remove(&id).ok();
        }));
    col()
        .gap(px(12.0))
        .child(
            PropertyGroup::new()
                .child(PropertyRow::new("zone-name", "Name").child(name))
                .child(PropertyRow::new("zone-tones", "Tone").child(tone))
                .child(
                    PropertyRow::new("zone-labels", "Watches for")
                        .child(row().flex_wrap().gap(px(8.0)).children(labels)),
                ),
        )
        .child(row().gap(px(8.0)).child(done).child(remove))
        .into_any_element()
}
