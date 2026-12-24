//! The reports people saved, and one composed from panels, its preview drawn live and its figures
//! kept as a CSV file.

use std::rc::Rc;

use gpui::{AnyElement, Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    AsideWidth, Button, ControlField, ControlSize, Empty, Fielded, IconButton, InputState, PageHeader, Section, Split,
    TextField, Toast, ToastKind, col, icons, now,
};
use sokkel_gpui_charts::DashboardGrid;
use tidevann_shared::Frame;

use super::{Chosen, saved_list};
use crate::app::{Analytics, Hand, ME};
use crate::csv::{ReportContext, file_name, report_csv};
use crate::days::{counted, day_of, short_day};
use crate::dialogs::Asked;
use crate::model::{PanelId, Report};
use crate::order;
use crate::panels;
use crate::parts::view_bar;
use crate::reads::Reads;

/// A report as it is composed: of the one saved under this id, or a new one.
pub struct ReportDraft {
    of: Option<String>,
    name: Entity<InputState>,
    panels: Vec<PanelId>,
    /// It has something to lose, which holds the person as they go elsewhere.
    pub unsaved: bool,
}

impl ReportDraft {
    fn new(of: Option<&Report>, window: &mut Window, cx: &mut Context<Analytics>) -> Self {
        let name = Frame::input(window, cx);
        name.update(cx, |input, cx| {
            input.set_value(of.map_or("", |of| &of.name).to_owned(), window, cx);
        });
        Self {
            of: of.map(|of| of.id.clone()),
            name,
            panels: of.map_or_else(|| vec![PanelId::Kpis, PanelId::Revenue], |of| of.panels.clone()),
            unsaved: false,
        }
    }
}

pub fn draw(
    app: &mut Analytics,
    reads: &Rc<Reads>,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Analytics>,
) -> Vec<AnyElement> {
    let chosen = Chosen::of(app.second(), app.reports.rows());
    let new = hand.go("reports/new");
    let header = PageHeader::new("header", "Reports")
        .description("Panels put together, read over any range and segment, and kept as a file.")
        .action(
            Button::new("new", "New")
                .icon(icons::PLUS)
                .on_click(move |_, window, cx| new(window, cx)),
        );
    let rows = app.reports.rows().iter();
    let rows = rows.map(|one| (one.id.clone(), one.name.clone(), counted(one.panels.len(), "panel")));
    let open = chosen.saved().map(|one| one.id.as_str());
    let list = saved_list("reports", "Report", "Panels", "No report saved yet.", rows, open, hand);
    let beside = |page: AnyElement| Split::new("reports", page, list).at_start().width(AsideWidth::Sm);
    let head = [header.into_any_element(), view_bar(reads, hand).into_any_element()];
    if let Chosen::Missing(id) = &chosen {
        app.report = None;
        let missing = Empty::new("missing", "No such report")
            .description(format!("No saved report has the id {id}. It may have been deleted."));
        let page = beside(missing.into_any_element()).into_any_element();
        return head.into_iter().chain([page]).collect();
    }
    let saved = chosen.saved();
    let kept = app
        .report
        .take()
        .filter(|draft| draft.of.as_ref() == saved.map(|one| &one.id));
    let mut draft = kept.unwrap_or_else(|| ReportDraft::new(saved, window, cx));
    let composer = composer(&mut draft, saved, reads, hand, cx).into_any_element();
    let preview = if draft.panels.is_empty() {
        Empty::new("nothing", "Nothing to preview")
            .description("Add a panel and its figures show here as the report will read.")
            .into_any_element()
    } else {
        let feed = app.feed();
        let mut grid = DashboardGrid::new("preview");
        for panel in &draft.panels {
            for (span, drawn) in panels::report(*panel, reads, &feed, hand, window, cx) {
                grid = grid.panel(span, drawn);
            }
        }
        grid.into_any_element()
    };
    app.report = Some(draft);
    let page = beside(composer).into_any_element();
    head.into_iter().chain([page, preview]).collect()
}

/// A report's name and its panels in their order.
fn composer(
    draft: &mut ReportDraft,
    saved: Option<&Report>,
    reads: &Reads,
    hand: &Hand,
    cx: &Context<Analytics>,
) -> Section {
    let name = draft.name.read(cx).value().trim().to_owned();
    let changed = saved.is_none_or(|one| one.name != name || one.panels != draft.panels);
    draft.unsaved = if saved.is_none() { !name.is_empty() } else { changed };
    let why = if name.is_empty() {
        Some("A report needs a name.")
    } else if draft.panels.is_empty() {
        Some("A report needs a panel.")
    } else {
        (!changed).then_some("Nothing has changed since it was saved.")
    };
    let (title, says) = match saved {
        None => ("New report".to_owned(), "Not saved yet.".to_owned()),
        Some(one) => {
            let day = short_day(day_of(one.updated, &reads.world.zone));
            (one.name.clone(), format!("Saved by {}, {day}.", one.by.name()))
        }
    };
    let section = Section::new("composer", title).description(says);
    let section = match saved {
        Some(one) => {
            let id = one.id.clone();
            let delete = IconButton::new("delete", icons::TRASH_2, "Delete report")
                .size(ControlSize::Sm)
                .on_click(hand.press(move |app, _, _| app.asked = Some(Asked::DeleteReport(id.clone()))));
            section.action(delete)
        }
        None => section,
    };
    let no_panel = draft
        .panels
        .is_empty()
        .then(|| SharedString::from("Add a panel first."));
    let export = Button::new("export", "Export CSV")
        .outline()
        .size(ControlSize::Sm)
        .icon(icons::DOWNLOAD)
        .reason(no_panel)
        .on_click(hand.press(Analytics::export_report));
    let keep = Button::new("save", "Save")
        .size(ControlSize::Sm)
        .icon(icons::SAVE)
        .reason(why.map(SharedString::from))
        .on_click(hand.press(Analytics::save_report));

    let moves = hand.clone();
    let panels = order::list(
        "Panel",
        None,
        draft.panels.iter().map(|panel| (panel.name(), String::new())),
        "No panels yet. Add the first below.",
        move |change, window, cx| {
            let act = moves.act(move |app, _, _| {
                if let Some(draft) = &mut app.report {
                    draft.panels = change.apply(&draft.panels);
                }
            });
            act(window, cx);
        },
    );
    let left = PanelId::ALL.into_iter().filter(|panel| !draft.panels.contains(panel));
    let add = order::add(
        "Add panel",
        left.map(|panel| (panel, panel.name())),
        |app, panel| {
            if let Some(draft) = &mut app.report {
                draft.panels.push(panel);
            }
        },
        hand,
    );
    let panels = col().w_full().gap(px(8.0)).child(panels).child(add);
    let says = format!("Read over {}, as the bar above says.", reads.view.range.said());
    let form = col()
        .gap(px(16.0))
        .child(TextField::new(&draft.name, "Name").placeholder("Monthly board report"))
        .child(ControlField::new("panels", "Panels", panels).description(says));
    section.action(export).action(keep).child(form)
}

impl Analytics {
    fn save_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.report else { return };
        let (of, at) = (draft.of.clone(), now(cx));
        let fields = |id: String| Report {
            id,
            name: draft.name.read(cx).value().trim().to_owned(),
            panels: draft.panels.clone(),
            by: ME,
            updated: at,
        };
        let kept = match &of {
            Some(id) => {
                let row = fields(id.clone());
                self.reports.upsert(row)
            }
            None => self.reports.create(fields),
        };
        let Ok(kept) = kept else { return };
        if of.is_none() {
            self.leave(&format!("reports/{}", kept.id));
        }
        Toast::new(format!("{} saved", kept.name))
            .kind(ToastKind::Success)
            .description(counted(kept.panels.len(), "panel"))
            .show(window, cx);
    }

    /// Keeps the report's figures as a CSV file where the person says.
    fn export_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(reads), Some(draft)) = (self.reads(), &self.report) else {
            return;
        };
        let name = draft.name.read(cx).value().trim().to_owned();
        let name = if name.is_empty() { "Report".to_owned() } else { name };
        let figures = reads.figures();
        let context = ReportContext {
            figures: &figures,
            segment: reads.view.segment,
            span: &reads.span,
            previous: &reads.previous,
            compare: reads.view.compare,
            range: reads.view.range,
            currency: reads.money.0,
        };
        let text = report_csv(&name, &draft.panels, &context);
        let file = file_name(&name, reads.world.now, &reads.world.zone);
        let what = counted(draft.panels.len(), "panel");
        self.save(file, text.into_bytes(), what, window, cx);
    }
}
