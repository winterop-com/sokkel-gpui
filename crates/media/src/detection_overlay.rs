//! Detection overlay (sokkel-design `parts/detection-overlay`): the detections in a video at the
//! current moment, drawn on top of the picture.

use std::rc::Rc;

use gpui::{
    App, ElementId, Hsla, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Role, SharedString, StrokeOptions, Window,
    canvas, div, point, prelude::*, px, relative,
};
use sokkel_gpui::detections::{DetectionBox, DetectionTiming, detection_at, detection_trail};
use sokkel_gpui::numbers::format_percent;
use sokkel_gpui::{
    Detection, Outline, PaintExt, TextExt, TextRole, Tokens, Weight, dot, focus, locale, probe, ring, row, tokens, word,
};

use crate::video_follow::name_of;

/// The look of the box of a detection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetectionLook {
    /// The full outline.
    #[default]
    Box,
    /// Only the corners, which cover less of the content.
    Brackets,
    /// A dot at the center, for many detections.
    Marker,
}

type Select = Rc<dyn Fn(&Option<SharedString>, &mut Window, &mut App)>;
pub(crate) type Percent = Rc<dyn Fn(f32) -> String>;

/// A confidence as the app writes it, or as a whole percent in its language.
pub(crate) fn sureness(sure: f32, format: Option<&Percent>, cx: &App) -> String {
    match format {
        Some(format) => format(sure),
        None => format_percent(f64::from(sure), locale(cx)),
    }
}

/// The detections at one moment, on top of the `relative()` area of the picture, such as
/// [`crate::VideoPicture::layer`].
#[derive(IntoElement)]
pub struct DetectionOverlay {
    id: ElementId,
    detections: Vec<Detection>,
    time: f64,
    timing: DetectionTiming,
    trail: f64,
    look: DetectionLook,
    ids: bool,
    format: Option<Percent>,
    selected: Option<SharedString>,
    select: Option<Select>,
}

impl DetectionOverlay {
    /// An overlay. `time` is the moment to draw, in seconds of the video.
    pub fn new(id: impl Into<ElementId>, detections: &[Detection], time: f64) -> Self {
        Self {
            id: id.into(),
            detections: detections.to_vec(),
            time,
            timing: DetectionTiming::default(),
            trail: 0.0,
            look: DetectionLook::default(),
            ids: false,
            format: None,
            selected: None,
            select: None,
        }
    }

    /// The number of seconds to add to the time before the samples are read.
    pub fn offset(mut self, offset: f64) -> Self {
        self.time += offset;
        self
    }

    /// The time that a box stays after its last sample, and the longest gap across which it moves
    /// smoothly.
    pub fn timing(mut self, timing: DetectionTiming) -> Self {
        self.timing = timing;
        self
    }

    /// The length of the path behind each detection, in seconds.
    pub fn trail(mut self, seconds: f64) -> Self {
        self.trail = seconds;
        self
    }

    pub fn look(mut self, look: DetectionLook) -> Self {
        self.look = look;
        self
    }

    /// Also shows the id of the detection in each tag.
    pub fn ids(mut self) -> Self {
        self.ids = true;
        self
    }

    /// Writes a confidence, in place of a full percentage.
    pub fn format(mut self, write: impl Fn(f32) -> String + 'static) -> Self {
        self.format = Some(Rc::new(write));
        self
    }

    /// The selected detection. The others are less visible.
    pub fn selected(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.selected = id.into();
        self
    }

    /// Makes each mark a button. A press selects it, and a press on the selected one clears the
    /// selection.
    pub fn on_select(mut self, select: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    fn tag(&self, detection: &Detection, at: &DetectionBox, cx: &App) -> String {
        let id = self.ids.then(|| detection.id.clone());
        let sure = at.confidence.filter(|sure| sure.is_finite());
        let sure = sure.map(|sure| sureness(sure, self.format.as_ref(), cx));
        let parts = [detection.label.clone(), id, sure];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
    }
}

impl RenderOnce for DetectionOverlay {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shown: Vec<_> = self
            .detections
            .iter()
            .filter_map(|detection| Some((detection, detection_at(detection, self.time, self.timing)?)))
            .collect();
        let steps_back = |id: &str| self.selected.as_ref().is_some_and(|selected| selected != id);
        let trails: Vec<(Vec<(f32, f32)>, Hsla)> = shown
            .iter()
            .map(|(detection, _)| {
                let strength = if steps_back(&detection.id) { 0.25 } else { 0.6 };
                let path = detection_trail(detection, self.time, self.trail, self.timing);
                (path, detection.color(&t).opacity(strength))
            })
            .filter(|(path, _)| path.len() > 1)
            .collect();
        let marks: Vec<_> = shown
            .iter()
            .map(|(detection, at)| self.mark(detection, at, steps_back(&detection.id), &t, window, cx))
            .collect();
        div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(word(cx, "detectionOverlay.detections"))
            .absolute()
            .inset_0()
            .child(trail_canvas(trails))
            .children(marks)
    }
}

impl DetectionOverlay {
    fn mark(
        &self,
        detection: &Detection,
        at: &DetectionBox,
        steps_back: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let color = detection.color(t);
        let selected = self.selected.as_ref().is_some_and(|selected| *selected == detection.id);
        let radius = t.radius("mini");
        let width = px(if selected { 3.0 } else { 2.0 });
        let id = ElementId::from((self.id.clone(), detection.id.clone()));
        let own = focus(id.clone(), window, cx);
        let label = detection
            .label
            .clone()
            .unwrap_or_else(|| word(cx, "detectionOverlay.detection").into());
        let name: SharedString = name_of(Some(&label), &detection.id).into();
        let share = |value: f32| relative(if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 });
        let wash = selected.then(|| color.opacity(0.15));

        let shape = match self.look {
            DetectionLook::Box => div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .border(width)
                .border_color(color)
                .when_some(wash, |b, wash| b.bg(wash))
                .into_any_element(),
            DetectionLook::Brackets => div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .when_some(wash, |b, wash| b.bg(wash))
                .children(brackets(color, width, radius))
                .into_any_element(),
            DetectionLook::Marker => {
                let side = px(if selected { 14.0 } else { 10.0 });
                centered()
                    .items_center()
                    .h_0()
                    .child(
                        dot(side, color)
                            .relative()
                            .border_2()
                            .border_color(t.color("terminal"))
                            .when(selected, |mark| {
                                let halo = Outline {
                                    color: color.opacity(0.5),
                                    width: px(2.0),
                                    offset: px(0.0),
                                };
                                mark.child(ring(halo, side / 2.0, px(2.0)))
                            }),
                    )
                    .into_any_element()
            }
        };
        let words = self.tag(detection, at, cx);
        let tag = (!words.is_empty()).then(|| {
            let tag = row()
                .flex_none()
                .gap(px(4.0))
                .px(px(4.0))
                .rounded(radius)
                .paint(t.paint("detection-overlay.base.rest.tag"))
                .text_role(t, TextRole::TwoXs)
                .weight(t, Weight::Medium)
                .tabular()
                .whitespace_nowrap()
                .child(dot(px(6.0), color))
                .child(words);
            match self.look {
                DetectionLook::Marker => centered().child(tag.mt(px(10.0))),
                _ if at.y < 0.06 => div().absolute().top(px(4.0)).left(px(4.0)).child(tag),
                _ => div().absolute().bottom(relative(1.0)).left_0().child(tag.mb(px(2.0))),
            }
        });
        let outline = t.paint("detection-overlay.base.focus.mark").outline;
        let press = self.select.clone().map(|select| {
            let id = (!selected).then(|| SharedString::from(detection.id.clone()));
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                select(&id, window, cx);
            }
        });
        div()
            .id(id)
            .absolute()
            .left(share(at.x))
            .top(share(at.y))
            .w(share(at.w))
            .h(share(at.h))
            .when(steps_back, |m| m.opacity(0.45))
            .child(shape)
            .children(tag)
            .when_some(press, |m, press| {
                m.role(Role::Button)
                    .aria_label(name.clone())
                    .aria_toggled(selected.into())
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .cursor_pointer()
                    .on_click(press)
                    .when(own.visible, |m| {
                        m.children(outline.map(|outline| ring(outline, radius, px(0.0))))
                    })
                    .child(probe(name))
            })
    }
}

/// A point at the middle of the box around it, its child centered across it.
fn centered() -> gpui::Div {
    row()
        .absolute()
        .left(relative(0.5))
        .top(relative(0.5))
        .w_0()
        .justify_center()
        .items_start()
}

/// The four corners of a box, each an L along its two edges, no longer than half of them.
fn brackets(color: Hsla, width: Pixels, radius: Pixels) -> [gpui::Div; 4] {
    let corner = || {
        div()
            .absolute()
            .size(px(12.0))
            .max_w(relative(0.5))
            .max_h(relative(0.5))
            .border_color(color)
    };
    [
        corner()
            .top_0()
            .left_0()
            .rounded_tl(radius)
            .border_t(width)
            .border_l(width),
        corner()
            .top_0()
            .right_0()
            .rounded_tr(radius)
            .border_t(width)
            .border_r(width),
        corner()
            .bottom_0()
            .left_0()
            .rounded_bl(radius)
            .border_b(width)
            .border_l(width),
        corner()
            .bottom_0()
            .right_0()
            .rounded_br(radius)
            .border_b(width)
            .border_r(width),
    ]
}

/// Lines through points given in shares of the box, 2 wide with round ends and joins.
fn trail_canvas(trails: Vec<(Vec<(f32, f32)>, Hsla)>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (path, color) in trails {
                let mut line = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: 2.0,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                }));
                for (nth, (x, y)) in path.into_iter().enumerate() {
                    let at = bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
                    if nth == 0 {
                        line.move_to(at);
                    } else {
                        line.line_to(at);
                    }
                }
                if let Ok(line) = line.build() {
                    window.paint_path(line, color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}
