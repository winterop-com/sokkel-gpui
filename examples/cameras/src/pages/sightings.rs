//! What every recording camera's finder saw in the last half hour, the newest first, with the tags
//! people put on it.

use std::collections::HashSet;

use gpui::{AnyElement, Context, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, DescriptionList, Empty, Fact, PageHeader, Segment, Segmented, TagsField, Toolbar, col, icons,
    row, tokens,
};
use sokkel_gpui_media::{DetectionGallery, Sighting, TileMin};

use crate::app::{Cameras, Hand};
use crate::data::{MarkRow, TAG_SUGGESTIONS};
use crate::finder::Passage;
use crate::format::Clock;
use crate::sim::world::{CAMERAS, CameraSpec, Label, View, js_round};
use crate::watch::KEPT;

/// The most tiles shown.
const MOST: usize = 120;

const ALL: &str = "all";

#[derive(Default)]
pub struct Sightings {
    /// What is shown; everything without.
    pub label: Option<Label>,
    picked: Option<SharedString>,
}

impl Sightings {
    pub fn new(label: Option<Label>) -> Self {
        Self { label, picked: None }
    }
}

/// One passage the finder saw, on one camera.
struct Seen<'a> {
    camera: &'static CameraSpec,
    view: View,
    passage: &'a Passage,
}

impl Seen<'_> {
    fn id(&self) -> SharedString {
        format!("{}/{}", self.camera.id, self.passage.id).into()
    }

    /// What the alerts and the tags know it by.
    fn detection(&self) -> String {
        format!("{}/{}", self.camera.id, self.passage.detection)
    }
}

pub fn draw(app: &mut Cameras, hand: &Hand, window: &mut Window, cx: &mut Context<Cameras>) -> Vec<AnyElement> {
    let clock = Clock::read(cx);
    let to = clock.minute();
    let mut stretches = Vec::new();
    for camera in &CAMERAS {
        let since = app.watch.cameras.get(camera.id).and_then(|row| row.recording_since);
        if let Some(since) = since {
            let view = app.watch.view_of(camera.id);
            let from = since.max(to - KEPT).min(to);
            stretches.push((camera, view, app.finder.recorded(camera, view, from, to)));
        }
    }
    let seen = stretches.iter().flat_map(|(camera, view, stretch)| {
        let (camera, view) = (*camera, *view);
        let passages = stretch.passages.iter();
        passages.map(move |passage| Seen { camera, view, passage })
    });
    let mut seen: Vec<_> = seen.collect();
    seen.sort_by(|a, b| b.passage.start.total_cmp(&a.passage.start));

    let label = app.sightings.label;
    let listed: Vec<_> = seen
        .iter()
        .filter(|one| label.is_none_or(|label| one.passage.label == label))
        .collect();
    let header = PageHeader::new("header", "Sightings").count(format!("{} in the last half hour", listed.len()));
    let labels = Label::ALL.map(|label| {
        let count = seen.iter().filter(|one| one.passage.label == label).count();
        Segment::new(label.key(), format!("{}s", label.words())).count(count)
    });
    let all = Segment::new(ALL, "All").count(seen.len());
    let labels = Segmented::new("labels", "What was seen", [all].into_iter().chain(labels))
        .value(SharedString::from(label.map_or(ALL, Label::key)))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            app.sightings.label = Label::ALL.into_iter().find(|label| *to == label.key());
        }));

    let picked = app.sightings.picked.clone();
    let open = seen.iter().find(|one| Some(one.id()) == picked);
    let open = open.map(|one| card(app, one, &clock, hand, window, cx));
    let found = match listed.is_empty() {
        true => Empty::new("nothing", "Nothing seen")
            .description("No recording camera saw anything of this kind in the last half hour.")
            .into_any_element(),
        false => {
            let alerts = app.watch.alerts.rows().iter();
            let alerted: HashSet<_> = alerts
                .map(|alert| format!("{}/{}", alert.camera, alert.detection))
                .collect();
            let tiles = listed.iter().take(MOST).map(|one| {
                let (camera, passage) = (one.camera, one.passage);
                let still = app.feeds.still(camera, one.view, passage.middle);
                let tile = Sighting::new(one.id(), clock.time(passage.start), still)
                    .label(passage.label.key())
                    .place(camera.name)
                    .alert(alerted.contains(&one.detection()));
                match passage.found {
                    Some(found) => tile.found(found),
                    None => tile,
                }
            });
            DetectionGallery::new("seen", tiles.collect::<Vec<_>>())
                .selected(picked)
                .min(TileMin::Sm)
                .on_select(hand.hear(|app, id: &SharedString, _, _| {
                    let picked = &mut app.sightings.picked;
                    *picked = Some(id.clone()).filter(|id| picked.as_ref() != Some(id));
                }))
                .into_any_element()
        }
    };
    let bar = Toolbar::new("filters", []).child(labels);
    let mut page = vec![header.into_any_element(), bar.into_any_element()];
    page.extend(open);
    page.push(found);
    page
}

/// The sighting picked: when and where it was, and its tags.
fn card(app: &Cameras, one: &Seen, clock: &Clock, hand: &Hand, window: &Window, cx: &Context<Cameras>) -> AnyElement {
    let t = tokens(window, cx);
    let (camera, passage) = (one.camera, one.passage);
    let start = passage.start;
    let facts = DescriptionList::new([
        Fact::new("Seen", passage.label.words()),
        Fact::new("Camera", camera.name),
        Fact::new("When", format!("{}, {}", clock.time(start), clock.ago(start))),
        Fact::new("For", format!("{} seconds", js_round(passage.end - start))).numeric(),
        Fact::new("Detection", passage.detection.clone()).code(),
    ])
    .small();
    let id = one.detection();
    let tags = app
        .watch
        .marks
        .get(&id)
        .map(|mark| mark.tags.clone())
        .unwrap_or_default();
    let tags = TagsField::new(SharedString::from(format!("tags-{id}")), "Tags")
        .value(tags)
        .suggestions(TAG_SUGGESTIONS)
        .max(6)
        .normalize(|text| text.trim().to_lowercase())
        .on_change(hand.hear(move |app, tags: &[SharedString], _, _| {
            let mark = MarkRow {
                id: id.clone(),
                tags: tags.to_vec(),
            };
            app.watch.marks.upsert(mark).ok();
        }));
    let review = Button::new("review", "Review")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::HISTORY)
        .on_click(hand.press(move |app, _, _| app.review_at(camera.id, start)));
    let close = Button::new("close", "Close")
        .size(ControlSize::Sm)
        .ghost()
        .on_click(hand.press(|app, _, _| app.sightings.picked = None));
    let half = || col().flex_1().min_w(px(256.0));
    row()
        .w_full()
        .items_start()
        .flex_wrap()
        .gap(px(12.0))
        .p(px(12.0))
        .rounded(t.radius("surface"))
        .border_1()
        .border_color(t.color("border-strong"))
        .bg(t.color("card"))
        .child(half().child(facts))
        .child(
            half()
                .gap(px(8.0))
                .child(tags)
                .child(row().gap(px(8.0)).child(review).child(close)),
        )
        .into_any_element()
}
