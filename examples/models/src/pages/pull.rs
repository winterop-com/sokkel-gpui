//! The button that pulls one variant of a model, through every state the pull passes.

use sokkel_gpui::{ControlSize, DownloadButton, DownloadState as Kept, Toast, ToastKind};

use super::downloads::going_button;
use crate::app::{Hand, Models};
use crate::data::catalog::{CatalogEntry, Variant, model_id};
use crate::data::format::bytes;
use crate::data::model::{Download, DownloadState};

/// The pull of an entry's variant now: under way, waiting or paused, else the last that failed.
fn pull_of<'a>(app: &'a Models, entry: &str, quant: &str) -> Option<&'a Download> {
    let failed = |pull: &&Download| pull.entry == entry && pull.quant == quant && pull.state == DownloadState::Failed;
    let engine = &app.engine;
    engine
        .active_pull(entry, quant)
        .or_else(|| engine.downloads.rows().iter().find(failed))
}

/// The variant a row offers to pull at once: four-bit if there is one, else the first.
pub fn usual_variant(entry: &CatalogEntry) -> &Variant {
    let usual = |variant: &&Variant| variant.quant == "Q4_K_M" || variant.quant == "4bit";
    entry.variants.iter().find(usual).unwrap_or(&entry.variants[0])
}

pub fn pull_button(
    app: &Models,
    entry: &'static CatalogEntry,
    variant: &'static Variant,
    hand: &Hand,
) -> DownloadButton {
    if let Some(kept) = app.engine.model(&model_id(&entry.name, &variant.quant)) {
        let open = hand.go(format!("library/{}", kept.id));
        return DownloadButton::new("pull", Kept::Kept)
            .size(ControlSize::Sm)
            .kept_detail(Some(format!("In the library, {}", bytes(kept.size)).into()))
            .words("", "In library")
            .on_open(move |_, window, cx| open(window, cx));
    }
    let pull = pull_of(app, &entry.id, &variant.quant);
    if let Some(pull) = pull.filter(|pull| pull.state.going()) {
        return going_button("pull", pull, hand);
    }
    let failed = pull.map(|pull| pull.id.clone());
    let problem = pull.and_then(|pull| pull.error.clone()).map(Into::into);
    let word = match failed {
        Some(_) => "Try again".to_owned(),
        None => format!("Pull {}", variant.quant),
    };
    DownloadButton::new("pull", Kept::Idle)
        .size(ControlSize::Sm)
        .error(problem)
        .words(word, "")
        .on_download(hand.press(move |app, window, cx| {
            let asked = app.run(window, cx, |engine| match &failed {
                Some(id) => {
                    engine.retry_pull(id);
                    Ok(())
                }
                None => engine.pull(entry, variant),
            });
            if let Err(problem) = asked {
                Toast::new(format!("Could not pull {}", entry.name))
                    .kind(ToastKind::Error)
                    .description(problem)
                    .show(window, cx);
            }
        }))
}
