//! File field (sokkel-ui `FileField`), in the small form a message being written takes: a button and
//! the files beside it.

use std::rc::Rc;

use gpui::{App, ElementId, ExternalPaths, ImageSource, Role, SharedString, Window, div, prelude::*, px};

use crate::files::{accepts, format_size, pick_files};
use crate::{
    BroughtFile, Button, Chip, ChipTone, ControlSize, IconButton, TextExt, TextRole, Weight, col, icons, phrase, row,
    tokens,
};

/// Why a file is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRefusal {
    Type,
    /// Larger than the most a file may be.
    Size,
    /// Past the most files at once.
    Count,
}

/// What a field holds the files brought to it to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileLimits {
    /// Endings (`.csv`), types (`application/pdf`) and families (`image/*`); every file with none.
    pub accept: Vec<SharedString>,
    /// In bytes.
    pub max_size: Option<u64>,
    pub max_files: Option<usize>,
}

impl FileLimits {
    /// The files taken where `held` are held already, and the rest, each with why.
    pub fn check(&self, files: Vec<BroughtFile>, held: usize) -> (Vec<BroughtFile>, Vec<(BroughtFile, FileRefusal)>) {
        let (mut taken, mut refused) = (Vec::new(), Vec::new());
        for file in files {
            let why = if !accepts(&file.name, &self.accept) {
                Some(FileRefusal::Type)
            } else if self.max_size.is_some_and(|most| file.size > most) {
                Some(FileRefusal::Size)
            } else if self.max_files.is_some_and(|most| held + taken.len() >= most) {
                Some(FileRefusal::Count)
            } else {
                None
            };
            match why {
                Some(why) => refused.push((file, why)),
                None => taken.push(file),
            }
        }
        (taken, refused)
    }

    /// The types it takes as a reader names them: "CSV", "YAML", "image files".
    fn types(&self, cx: &App) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for taken in &self.accept {
            let taken = taken.trim();
            let name = match (taken.strip_prefix('.'), taken.strip_suffix("/*"), taken.split_once('/')) {
                (Some(ending), ..) => ending.to_uppercase(),
                (_, Some(family), _) => phrase(cx, "fileField.family", &[("family", family.into())]).to_string(),
                (.., Some((_, kind))) => kind.strip_prefix("x-").unwrap_or(kind).to_uppercase(),
                _ => taken.to_uppercase(),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    fn words(&self, why: FileRefusal, file: &BroughtFile, cx: &App) -> SharedString {
        match why {
            FileRefusal::Type => {
                let types = self.types(cx).join(", ");
                phrase(cx, "fileField.type", &[("types", types.into())])
            }
            FileRefusal::Size => {
                let most = format_size(self.max_size.unwrap_or(0));
                let args = [("size", format_size(file.size).into()), ("limit", most.into())];
                phrase(cx, "fileField.size", &args)
            }
            FileRefusal::Count => {
                let most = self.max_files.unwrap_or(0);
                phrase(cx, "fileField.count", &[("limit", most.into())])
            }
        }
    }
}

/// A file the field holds, as the app keeps it.
#[derive(Clone)]
pub struct HeldFile {
    id: SharedString,
    name: SharedString,
    size: u64,
    image: Option<ImageSource>,
}

impl HeldFile {
    /// `size` in bytes.
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, size: u64) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            size,
            image: None,
        }
    }

    pub fn id(&self) -> &SharedString {
        &self.id
    }

    /// Drawn small in the file's chip.
    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }
}

type Add = Rc<dyn Fn(&Vec<BroughtFile>, &mut Window, &mut App)>;

/// A button that opens the file picker with the files held as chips after it. It takes files dropped
/// on it too, and says a file it does not take under it until that is dismissed or the next come.
#[derive(IntoElement)]
pub struct FileField {
    id: ElementId,
    label: SharedString,
    files: Vec<HeldFile>,
    limits: FileLimits,
    disabled: bool,
    add: Option<Add>,
    remove: Option<Rc<dyn Fn(&SharedString, &mut Window, &mut App)>>,
}

impl FileField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            files: Vec::new(),
            limits: FileLimits::default(),
            disabled: false,
            add: None,
            remove: None,
        }
    }

    pub fn files(mut self, files: impl IntoIterator<Item = HeldFile>) -> Self {
        self.files = files.into_iter().collect();
        self
    }

    pub fn limits(mut self, limits: FileLimits) -> Self {
        self.limits = limits;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Hears the files picked or dropped that are within the limits.
    pub fn on_add(mut self, add: impl Fn(&Vec<BroughtFile>, &mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }

    /// Hears a file's id; no remove buttons without it.
    pub fn on_remove(mut self, remove: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }
}

impl RenderOnce for FileField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let refused = window.use_keyed_state((self.id.clone(), "refused"), cx, |_, _| {
            Vec::<(BroughtFile, SharedString)>::new()
        });
        let problem = window.use_keyed_state((self.id.clone(), "problem"), cx, |_, _| None::<SharedString>);
        let takes = !self.disabled;
        let take: Add = {
            let (refused, limits, held, add) = (refused.clone(), self.limits, self.files.len(), self.add);
            Rc::new(move |files, window, cx| {
                let (taken, others) = limits.check(files.clone(), held);
                let said = others.into_iter().map(|(file, why)| {
                    let words = limits.words(why, &file, cx);
                    (file, words)
                });
                let said = said.collect();
                refused.update(cx, |refused, cx| {
                    *refused = said;
                    cx.notify();
                });
                if let Some(add) = add.as_ref().filter(|_| !taken.is_empty()) {
                    add(&taken, window, cx);
                }
            })
        };
        let pick = {
            let (take, problem) = (take.clone(), problem.clone());
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                let (take, problem) = (take.clone(), problem.clone());
                pick_files(true, window, cx, move |brought, window, cx| {
                    let failed = brought.as_ref().err().cloned();
                    problem.update(cx, |problem, cx| {
                        *problem = failed;
                        cx.notify();
                    });
                    if let Ok(files) = brought {
                        take(&files, window, cx);
                    }
                });
            }
        };
        let chips = self.files.into_iter().map(|file| {
            let remove = self.remove.clone().filter(|_| takes);
            let named = phrase(cx, "attachmentList.remove", &[("name", (&file.name).into())]);
            let mut chip = Chip::new(ElementId::Name(format!("file-{}", file.id).into()), file.name.clone())
                .tone(ChipTone::Outline)
                .title(format!("{} \u{b7} {}", file.name, format_size(file.size)));
            chip = match file.image {
                Some(image) => chip.picture(image),
                None => chip.icon(icons::FILE_TEXT),
            };
            if let Some(remove) = remove {
                let id = file.id;
                chip = chip
                    .remove_label(named)
                    .on_remove(move |_, window, cx| remove(&id, window, cx));
            }
            div().max_w(px(240.0)).child(chip)
        });
        let over = t.color_at("primary", 0.05);
        let radius = t.radius("control");
        let line = row()
            .id("files")
            .group("file-field")
            .relative()
            .min_w_0()
            .flex_wrap()
            .gap(px(6.0))
            .rounded(radius)
            .child(
                Button::new("attach", self.label)
                    .ghost()
                    .size(ControlSize::Sm)
                    .icon(icons::PAPERCLIP)
                    .disabled(self.disabled)
                    .on_click(pick),
            )
            .children(chips)
            .when(takes, |el| {
                let primary = t.color("primary");
                el.drag_over::<ExternalPaths>(move |el, _, _, _| el.bg(over))
                    .can_drop(|dragged, _, _| dragged.is::<ExternalPaths>())
                    .on_drop(move |paths: &ExternalPaths, window, cx| {
                        let files = paths.paths().iter().map(|path| BroughtFile::read(path)).collect();
                        take(&files, window, cx);
                    })
                    .child(
                        div()
                            .absolute()
                            .inset(px(-4.0))
                            .rounded(radius)
                            .border_2()
                            .border_dashed()
                            .border_color(primary)
                            .invisible()
                            .group_drag_over::<ExternalPaths>("file-field", |el| el.visible()),
                    )
            });
        let critical = t.color("critical-ink");
        let refusals = refused.read(cx).clone().into_iter().enumerate();
        let refusals = refusals.map(|(at, (file, why))| {
            let refused = refused.clone();
            let dismiss = phrase(cx, "fileField.dismiss", &[("name", (&file.name).into())]);
            row()
                .min_w_0()
                .items_start()
                .gap(px(8.0))
                .text_role(&t, TextRole::Help)
                .child(
                    div()
                        .flex_none()
                        .pt(px(3.0))
                        .child(icons::CIRCLE_ALERT.size(px(14.0)).ink(critical)),
                )
                .child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .gap_x(px(4.0))
                        .child(div().weight(&t, Weight::Medium).child(file.name))
                        .child(div().text_color(critical).child(why)),
                )
                .child(
                    IconButton::new(("dismiss", at), icons::X, dismiss)
                        .size(ControlSize::Xs)
                        .on_click(move |_, _, cx| {
                            refused.update(cx, |refused, cx| {
                                refused.remove(at);
                                cx.notify();
                            })
                        }),
                )
        });
        let refusals: Vec<_> = refusals.collect();
        let problem = problem.read(cx).clone();
        col()
            .id(self.id)
            .role(Role::Group)
            .w_full()
            .min_w_0()
            .gap(px(6.0))
            .child(line)
            .children(problem.map(|problem| div().text_role(&t, TextRole::Help).text_color(critical).child(problem)))
            .when(!refusals.is_empty(), |el| {
                el.child(
                    col()
                        .id("refused")
                        .role(Role::Alert)
                        .min_w_0()
                        .gap(px(4.0))
                        .children(refusals),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &'static str, size: u64) -> BroughtFile {
        BroughtFile {
            name: name.into(),
            size,
            path: None,
            pasted: None,
        }
    }

    #[test]
    fn a_file_past_a_limit_is_told_why() {
        let limits = FileLimits {
            accept: vec![".csv".into()],
            max_size: Some(100),
            max_files: Some(3),
        };
        let files = vec![
            file("a.csv", 10),
            file("b.exe", 10),
            file("c.csv", 101),
            file("d.csv", 100),
            file("e.csv", 1),
        ];
        let (taken, refused) = limits.check(files, 1);
        let names: Vec<_> = taken.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["a.csv", "d.csv"]);
        let why: Vec<_> = refused.iter().map(|(file, why)| (file.name.as_str(), *why)).collect();
        assert_eq!(
            why,
            [
                ("b.exe", FileRefusal::Type),
                ("c.csv", FileRefusal::Size),
                ("e.csv", FileRefusal::Count)
            ]
        );
    }
}
