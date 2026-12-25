//! Every zone on every camera: what it watches for, how loud it is, and what it raised; each edited
//! on its camera.

use std::collections::{HashMap, HashSet};

use gpui::{AnyElement, prelude::*, px};
use sokkel_gpui::{Cell, Chip, Column, PageHeader, RowAction, StackPlace, Table, icons};
use tidevann_shared::Demo as _;

use crate::app::{Cameras, Hand};
use crate::data::{Tone, ZoneKind, ZoneRow};
use crate::sim::world::{Label, name_of};

impl Cameras {
    /// Opens a zone on its camera's page, chosen so its corners can be moved.
    fn edit_zone(&mut self, zone: &ZoneRow) {
        self.go(&format!("cameras/{}", zone.camera));
        self.on_camera.chosen = Some(zone.id.clone().into());
    }
}

fn columns(raised: HashMap<String, usize>) -> [Column<ZoneRow>; 6] {
    let camera = |zone: &ZoneRow| name_of(&zone.camera).to_owned();
    let kind = |zone: &ZoneRow| match zone.kind {
        ZoneKind::Region => "Region",
        ZoneKind::Line => "Line",
    };
    let labels = |zone: &ZoneRow| match zone.labels.is_empty() {
        true => "Nothing".to_owned(),
        false => zone
            .labels
            .iter()
            .map(|label| Label::words(*label))
            .collect::<Vec<_>>()
            .join(", "),
    };
    let raised = move |zone: &ZoneRow| raised.get(&zone.id).copied().unwrap_or(0);
    let sorted = raised.clone();
    [
        Column::new("name", "Zone", |zone: &ZoneRow| zone.name.clone())
            .share(px(144.0), 1.0)
            .sort(|zone| zone.name.clone()),
        Column::new("camera", "Camera", camera)
            .share(px(144.0), 1.0)
            .sort(camera),
        Column::new("kind", "Kind", kind).width(px(96.0)).sort(kind),
        Column::drawn("tone", "Does", |zone: &ZoneRow, _, _| {
            let word = match zone.tone {
                Tone::Primary => "Counts",
                Tone::Warning => "Warns",
                Tone::Critical => "Alerts",
            };
            Cell::element(Chip::new("tone", word).tone(zone.tone.chip()))
        })
        .width(px(112.0))
        .sort(|zone| zone.tone.key()),
        Column::new("labels", "Watches for", labels)
            .share(px(160.0), 1.2)
            .stack(StackPlace::Secondary),
        Column::new("alerts", "Alerts", move |zone: &ZoneRow| raised(zone).to_string())
            .width(px(96.0))
            .end()
            .sort(move |zone| sorted(zone) as f64),
    ]
}

pub fn draw(app: &Cameras, hand: &Hand) -> [AnyElement; 2] {
    let zones = app.watch.zones.rows();
    let on: HashSet<_> = zones.iter().map(|zone| &zone.camera).collect();
    let mut raised = HashMap::new();
    for alert in app.watch.alerts.rows() {
        *raised.entry(alert.zone.clone()).or_default() += 1;
    }
    let header = PageHeader::new("header", "Zones").count(format!("{} on {} cameras", zones.len(), on.len()));
    let acts = hand.clone();
    let table = Table::new(
        "zones",
        "Zones",
        zones.to_vec(),
        |zone| zone.id.clone().into(),
        columns(raised),
    )
    .named(|zone| zone.name.clone())
    .fill()
    .on_open(hand.hear(|app, zone: &ZoneRow, _, _| app.edit_zone(zone)))
    .actions(move |zone| {
        let (of, id) = (zone.clone(), zone.id.clone());
        let edit = acts.act(move |app, _, _| app.edit_zone(&of));
        let remove = acts.act(move |app, _, _| {
            app.watch.zones.remove(&id).ok();
        });
        vec![
            RowAction::new("Edit on its camera", edit).icon(icons::PENCIL).inline(),
            RowAction::new("Remove", remove).icon(icons::TRASH_2),
        ]
    })
    .empty("No zones. Draw one on a camera’s page.");
    [header.into_any_element(), table.into_any_element()]
}
