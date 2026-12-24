use gpui::{AnyView, App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{TextExt, TextRole, Tokens, icons, row, tokens};
use sokkel_gpui_media::{
    Camera, CameraControl, CameraFact, CameraMove, CameraPreset, CameraState, CameraWall, DetectionLook,
    DetectionOverlay, TileMin, VideoPicture,
};

use super::street;
use crate::{Story, still};

fn cameras(t: &Tokens) -> Vec<Camera> {
    vec![
        Camera::new("harbor-gate", "Harbor gate", CameraState::Recording)
            .frame(street::frame(t, 4.0))
            .detections(3)
            .alert(true),
        Camera::new("harbor-quay", "Harbor quay", CameraState::Live).frame(street::frame(t, 0.5)),
        Camera::new("juniper-yard", "Juniper yard", CameraState::Live)
            .frame(street::frame(t, 9.0))
            .detections(1),
        Camera::new("juniper-dock", "Juniper dock", CameraState::Connecting),
        Camera::new("larkspur-road", "Larkspur road", CameraState::Offline),
        Camera::new("larkspur-lot", "Larkspur lot", CameraState::Recording).frame(street::frame(t, 7.0)),
    ]
}

struct Wall {
    focused: Option<SharedString>,
}

impl Render for Wall {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let focus = cx.listener(|this, id: &Option<SharedString>, _, cx| {
            this.focused = id.clone();
            cx.notify();
        });
        let mut cameras = cameras(&t);
        if self.focused.as_deref() == Some("harbor-gate") {
            let overlay = DetectionOverlay::new("gate-seen", &street::seen(), 4.0).look(DetectionLook::Brackets);
            let picture = VideoPicture::new("gate", street::frame(&t, 4.0)).layer(overlay).fill();
            cameras[0] = Camera::new("harbor-gate", "Harbor gate", CameraState::Recording)
                .picture(picture)
                .detections(3)
                .alert(true);
        }
        crate::page().child(
            CameraWall::new("wall", cameras)
                .focused(self.focused.clone())
                .on_focus_change(focus),
        )
    }
}

fn wall(cx: &mut App, focused: Option<&'static str>) -> AnyView {
    cx.new(|_| Wall {
        focused: focused.map(Into::into),
    })
    .into()
}

fn health(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let cameras = vec![
        Camera::new("harbor-gate", "Harbor gate", CameraState::Recording)
            .frame(street::frame(&t, 4.0))
            .facts([
                CameraFact::new("Battery", "84%").icon(icons::BATTERY_MEDIUM),
                CameraFact::new("Signal", "\u{2212}58 dBm").icon(icons::WIFI),
                CameraFact::new("Behind live", "1.2 s"),
            ]),
        Camera::new("juniper-yard", "Juniper yard", CameraState::Asleep)
            .frame(street::frame(&t, 9.0))
            .facts([
                CameraFact::new("Battery", "31%").icon(icons::BATTERY_LOW),
                CameraFact::new("Last motion", "12 min ago"),
            ]),
        Camera::new("harbor-quay", "Harbor quay", CameraState::Live)
            .frame(street::frame(&t, 0.5))
            .facts([CameraFact::new("On power", "Mains").icon(icons::PLUG_ZAP)]),
    ];
    CameraWall::new("health", cameras)
        .min(TileMin::Md)
        .on_wake(|_, _, _| {})
}

fn controls(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let presets =
        || [("gate", "Gate"), ("quay", "Quay"), ("yard", "Yard east")].map(|(id, name)| CameraPreset::new(id, name));
    let whole = |id: &'static str| {
        CameraControl::new(id)
            .presets(presets())
            .preset(SharedString::from("gate"))
            .on_move(|_, _, _| {})
            .on_zoom(|_, _, _| {})
            .on_home(|_, _, _| {})
            .on_preset(|_, _, _| {})
    };
    row()
        .items_start()
        .gap(px(32.0))
        .child(whole("whole"))
        .child(whole("disabled").disabled(true))
        .child(CameraControl::new("pad").on_move(|_, _, _| {}))
}

/// The control beside what the camera was told.
struct Told {
    said: Vec<String>,
}

impl Render for Told {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let turned = cx.listener(|this, turn: &Option<CameraMove>, _, cx| {
            this.said.push(match turn {
                Some(turn) => format!("pan {}, tilt {}", turn.pan, turn.tilt),
                None => "stop".into(),
            });
            cx.notify();
        });
        let zoomed = cx.listener(|this, way: &i8, _, cx| {
            this.said.push(format!("zoom {way}"));
            cx.notify();
        });
        crate::page().child(
            row()
                .items_start()
                .gap(px(24.0))
                .child(CameraControl::new("told").on_move(turned).on_zoom(zoomed))
                .child(
                    div()
                        .text_role(&t, TextRole::Sm)
                        .children(self.said.iter().map(|said| div().child(said.clone()))),
                ),
        )
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Camera control", "states", (680.0, 230.0), |_, cx| still(cx, controls))
            .act("focus", |s| s.keys("tab"))
            .act("hover", |s| s.hover("Zoom in")),
        Story::new("Camera control", "held", (330.0, 170.0), |_, cx| {
            cx.new(|_| Told { said: Vec::new() }).into()
        })
        .light_only()
        .act("up_left", |s| {
            let at = s.find("Up and left").center();
            s.drag_and_hold(at, at);
        })
        .act("arrow", |s| s.keys("tab right"))
        .act("let_go", |s| s.click("Zoom in")),
        Story::new("Camera wall", "states", (760.0, 260.0), |_, cx| wall(cx, None))
            .act("hover", |s| s.hover("Show Harbor quay large"))
            .act("focus", |s| s.keys("tab tab")),
        Story::new("Camera wall", "one large", (760.0, 370.0), |_, cx| {
            wall(cx, Some("harbor-gate"))
        })
        .light_only(),
        Story::new("Camera wall", "health", (760.0, 200.0), |_, cx| still(cx, health)).light_only(),
        Story::new("Camera wall", "phone", (375.0, 420.0), |_, cx| {
            wall(cx, Some("harbor-gate"))
        })
        .phone()
        .light_only(),
    ]
}
