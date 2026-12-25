//! The export: its file's name and its size, then every frame painted and counted as it goes,
//! ending in a note that saves the file.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Context, Entity, Focusable as _, Task, Window, prelude::*, px};
use sokkel_gpui::files::save_file;
use sokkel_gpui::{
    DescriptionList, Dialog, DialogClose, DialogConfirm, DialogWidth, Fact, Fielded as _, InputState, LoadingBar,
    Segmented, TextExt as _, TextField, TextRole, Toast, ToastKind, col, tokens,
};
use tidevann_shared::Frame;

use crate::app::{Cut, Hand};
use crate::export::{Exporter, Progress, done, file_name, frames_of, named, stage, why_not};
use crate::model::{Edit, ExportSize, FPS, timecode};
use crate::settings::sizes;

/// The rest between two stretches of work, in which the window draws and a stop is heard.
const BREATH: Duration = Duration::from_millis(1);

/// What the dialog holds while it is open.
pub struct Export {
    file: Entity<InputState>,
    size: ExportSize,
    /// The work under way and how far it has come. Dropping it stops it.
    running: Option<(Progress, Task<()>)>,
}

impl Export {
    /// How far the work has come, while it runs.
    pub fn progress(&self) -> Option<Progress> {
        self.running.as_ref().map(|(progress, _)| *progress)
    }
}

/// What an export ended in: the file, or why there is none.
type Ended = Result<Vec<u8>, String>;

/// Paints and writes an edit off the main thread, telling `app` how far it has come.
async fn export(
    edit: Arc<Edit>,
    size: ExportSize,
    app: &gpui::WeakEntity<Cut>,
    cx: &mut gpui::AsyncWindowContext,
) -> Ended {
    let mut exporter = Exporter::new(edit, size);
    while !exporter.painted() {
        let painting = cx.background_spawn(async move {
            let told = exporter.paint_on();
            (exporter, told)
        });
        let (back, told) = painting.await;
        exporter = back;
        let told = told.map_err(|why| why.to_string())?;
        app.update(cx, |app, cx| {
            let export = app.editor.as_mut().and_then(|editor| editor.export.as_mut());
            if let Some((progress, _)) = export.and_then(|export| export.running.as_mut()) {
                *progress = told;
            }
            cx.notify();
        })
        .map_err(|why| why.to_string())?;
        cx.background_executor().timer(BREATH).await;
    }
    let file = cx.background_spawn(async move { exporter.finish() }).await;
    file.ok_or_else(|| "The movie is too large for one file.".to_owned())
}

impl Cut {
    pub fn ask_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let project = self.projects.get(&editor.id);
        let name = project.map_or(String::new(), |project| file_name(&project.name));
        let file = Frame::input(window, cx);
        file.update(cx, |input, cx| input.set_value(name, window, cx));
        if let Some(editor) = &mut self.editor {
            editor.export = Some(Export {
                file,
                size: self.prefs.export_size,
                running: None,
            });
        }
        cx.notify();
    }

    pub fn start_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else { return };
        let edit = editor.history.edit().clone();
        let Some(asked) = &mut editor.export else { return };
        let file = asked.file.read(cx).value();
        if asked.running.is_some() || why_not(&edit, &file).is_some() {
            return;
        }
        let (size, file) = (asked.size, named(&file));
        let began = cx.background_executor().now();
        let task = cx.spawn_in(window, async move |app, cx| {
            let ended = export(edit.clone(), size, &app, cx).await;
            app.update_in(cx, |app, window, cx| {
                let took = cx.background_executor().now().duration_since(began).as_secs_f64();
                let note = match ended {
                    Ok(bytes) => {
                        if let Some(editor) = &mut app.editor {
                            editor.export = None;
                        }
                        let says = done(frames_of(&edit), size, bytes.len(), took);
                        let name = file.clone();
                        let keep = Hand::new(cx).press(move |_, window, cx| save(&name, &bytes, window, cx));
                        Toast::new(format!("{file} exported"))
                            .kind(ToastKind::Success)
                            .description(says)
                            .action("Download", keep)
                    }
                    Err(why) => {
                        let editor = app.editor.as_mut();
                        if let Some(export) = editor.and_then(|editor| editor.export.as_mut()) {
                            export.running = None;
                        }
                        Toast::new("The export failed").kind(ToastKind::Error).description(why)
                    }
                };
                note.show(window, cx);
                cx.notify();
            })
            .ok();
        });
        asked.running = Some((Progress::default(), task));
        cx.notify();
    }

    /// Closes the dialog, and stops an export still under way.
    fn close_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let export = self.editor.as_mut().and_then(|editor| editor.export.take());
        if export.is_some_and(|export| export.running.is_some()) {
            Toast::new("Export stopped").show(window, cx);
        }
    }
}

/// Saves the movie where the person says, and tells them once it is there.
fn save(name: &str, bytes: &[u8], window: &mut Window, cx: &mut Context<Cut>) {
    let saved = save_file(name, bytes.to_vec(), cx);
    cx.spawn_in(window, async move |_, cx| {
        let note = match saved.await {
            Ok(Some(path)) => {
                let name = path.file_name().unwrap_or(Path::new("").as_os_str());
                Toast::new(format!("{} saved", name.to_string_lossy()))
            }
            Ok(None) => return,
            Err(why) => Toast::new("The movie was not saved")
                .kind(ToastKind::Error)
                .description(why.to_string()),
        };
        cx.update(|window, cx| note.show(window, cx)).ok();
    })
    .detach();
}

pub fn draw(app: &Cut, hand: &Hand, window: &Window, cx: &App) -> Option<Dialog> {
    let editor = app.editor.as_ref()?;
    let asked = editor.export.as_ref()?;
    let edit = editor.edit();
    let typed = asked.file.read(cx).value();
    let running = asked.progress();
    let total = frames_of(edit);
    let (w, h) = asked.size.pixels();
    let t = tokens(window, cx);

    let confirm = DialogConfirm::new("Export", hand.press(Cut::start_export))
        .reason(why_not(edit, &typed).map(Into::into))
        .busy(running.is_some())
        .busy_label("Exporting");
    let size = Segmented::new("resolution", "Resolution", sizes())
        .value(gpui::SharedString::from(asked.size.key()))
        .disabled(running.is_some())
        .on_change(hand.hear(|app, to: &gpui::SharedString, _, _| {
            let export = app.editor.as_mut().and_then(|editor| editor.export.as_mut());
            if let (Some(export), Some(size)) = (export, ExportSize::of(to)) {
                export.size = size;
            }
        }));
    let facts = [
        Fact::new("Length", timecode(edit.length())).numeric(),
        Fact::new("Frames", format!("{total} at {FPS} a second")).numeric(),
        Fact::new("Size", format!("{w} by {h}")).numeric(),
    ];
    let progress = running.map(|at| {
        let says = gpui::div()
            .text_role(&t, TextRole::Xs)
            .text_color(t.color("muted-foreground"))
            .child(stage(at, total));
        col()
            .gap(px(8.0))
            .child(LoadingBar::new("progress").value(at.share as f32).label("Export"))
            .child(says)
    });
    Some(
        Dialog::new("export", "Export")
            .description("Drawn frame by frame and written as a QuickTime movie, each frame a JPEG.")
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .initial_focus(asked.file.focus_handle(cx))
            .busy_release(Duration::ZERO)
            .confirm(confirm)
            .on_close(hand.hear(|app, _: &DialogClose, window, cx| app.close_export(window, cx)))
            .child(
                col()
                    .gap(px(24.0))
                    .child(
                        TextField::new(&asked.file, "File name")
                            .mono()
                            .disabled(running.is_some()),
                    )
                    .child(size)
                    .child(DescriptionList::new(facts).small())
                    .children(progress),
            ),
    )
}
