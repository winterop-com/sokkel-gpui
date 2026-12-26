//! File field (sokkel-ui `FileField`). It is a button with the files beside it, as for a message, or a drop zone in a
//! form.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, ExternalPaths, ImageSource, Pixels, Role, SharedString, Stateful,
    Window, div, prelude::*, px,
};

use crate::files::{accepts, pick_files};
use crate::numbers::file_size;
use crate::{
    AttachmentFile, AttachmentList, BroughtFile, Button, Chip, ChipTone, ControlSize, Field, Fielded, IconButton,
    TextExt, TextRole, Tokens, Weight, col, icons, phrase, row, tokens,
};

/// Why a file is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRefusal {
    Type,
    /// The file is larger than the maximum size.
    Size,
    /// There are more files than the maximum number.
    Count,
}

/// The limits of a field for its files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileLimits {
    /// Endings (`.csv`), types (`application/pdf`) and families (`image/*`). If it is empty, every file is accepted.
    pub accept: Vec<SharedString>,
    /// The maximum size in bytes.
    pub max_size: Option<u64>,
    pub max_files: Option<usize>,
}

impl FileLimits {
    /// The accepted files, when the app has `held` files already, and the refused files, each with the reason.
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

    /// Its types in one phrase: the app's own, or their names in a row.
    fn kinds(&self, own: Option<&str>, cx: &App) -> String {
        own.map_or_else(|| self.types(cx).join(", "), str::to_owned)
    }

    /// The limits as one line: "CSV, up to 10 MB each, at most 3 files" with a dot between.
    fn said(&self, kinds: Option<&str>, cx: &App) -> String {
        let types = self.kinds(kinds, cx);
        let many = self.max_files != Some(1);
        let size = self.max_size.map(|most| {
            let args = [("each", many.to_string().into()), ("limit", file_size(most, cx).into())];
            phrase(cx, "fileField.sizeLimit", &args).to_string()
        });
        let count = self.max_files;
        let count = count.map(|most| phrase(cx, "fileField.countLimit", &[("limit", most.into())]).to_string());
        let parts: Vec<String> = [(!types.is_empty()).then_some(types), size, count]
            .into_iter()
            .flatten()
            .collect();
        let line = parts.join(" \u{b7} ");
        let mut letters = line.chars();
        letters
            .next()
            .map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
    }

    fn words(&self, why: FileRefusal, file: &BroughtFile, kinds: Option<&str>, cx: &App) -> SharedString {
        match why {
            FileRefusal::Type => {
                let types = self.kinds(kinds, cx);
                phrase(cx, "fileField.type", &[("types", types.into())])
            }
            FileRefusal::Size => {
                let most = file_size(self.max_size.unwrap_or(0), cx);
                let args = [("size", file_size(file.size, cx).into()), ("limit", most.into())];
                phrase(cx, "fileField.size", &args)
            }
            FileRefusal::Count => {
                let most = self.max_files.unwrap_or(0);
                phrase(cx, "fileField.count", &[("limit", most.into())])
            }
        }
    }
}

/// A file in the field. The app keeps it.
#[derive(Clone)]
pub struct HeldFile {
    id: SharedString,
    name: SharedString,
    size: u64,
    image: Option<ImageSource>,
}

impl HeldFile {
    /// `size` is in bytes.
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

    /// A small picture in the chip of the file.
    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }
}

type Add = Rc<dyn Fn(&Vec<BroughtFile>, &mut Window, &mut App)>;
type Remove = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// A button that opens the file picker, with the files as chips after it, or a [`FileField::zone`]. The field also
/// accepts files from a drop. If it refuses a file, it shows this below until the user dismisses it or adds the next
/// files.
#[derive(IntoElement)]
pub struct FileField {
    id: ElementId,
    label: SharedString,
    description: Option<SharedString>,
    kinds: Option<SharedString>,
    files: Vec<HeldFile>,
    limits: FileLimits,
    disabled: bool,
    zone: bool,
    error: Option<SharedString>,
    add: Option<Add>,
    remove: Option<Remove>,
}

impl FileField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            kinds: None,
            files: Vec::new(),
            limits: FileLimits::default(),
            disabled: false,
            zone: false,
            error: None,
            add: None,
            remove: None,
        }
    }

    pub fn files(mut self, files: impl IntoIterator<Item = HeldFile>) -> Self {
        self.files = files.into_iter().collect();
        self
    }

    /// Text between the label of a zone and the zone: what the field asks for.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// The accepted types in words, such as "CSV or YAML". The default is their names in a row.
    pub fn kinds(mut self, words: impl Into<SharedString>) -> Self {
        self.kinds = Some(words.into());
        self
    }

    /// The limits of the field. If the maximum is one file, a new file replaces the old one.
    pub fn limits(mut self, limits: FileLimits) -> Self {
        self.limits = limits;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Makes it a field of a form. Its label is above a zone where the user drops files, the zone shows the limits, and
    /// a list below it shows the files.
    pub fn zone(mut self) -> Self {
        self.zone = true;
        self
    }

    /// A problem with all of the files together, such as no chosen file. The mark of a zone shows it.
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// Called with the picked or dropped files that are within the limits.
    pub fn on_add(mut self, add: impl Fn(&Vec<BroughtFile>, &mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }

    /// Called with the id of a file. Without it, there are no remove buttons.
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
        let limits = self.limits.said(self.kinds.as_deref(), cx);
        let many = self.limits.max_files != Some(1);
        let take: Add = {
            let (refused, limits, kinds, add) = (refused.clone(), self.limits, self.kinds, self.add);
            let held = if many { self.files.len() } else { 0 };
            Rc::new(move |files, window, cx| {
                let (taken, others) = limits.check(files.clone(), held);
                let said = others.into_iter().map(|(file, why)| {
                    let words = limits.words(why, &file, kinds.as_deref(), cx);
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
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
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
        let shown = if self.zone {
            let zone = Zone {
                label: self.label,
                description: self.description,
                files: self.files,
                error: self.error,
                limits,
                many,
                remove: self.remove.filter(|_| takes),
            };
            zone.draw(pick, takes.then_some(take), window, cx)
        } else {
            let files = Beside {
                label: self.label,
                files: self.files,
                remove: self.remove.filter(|_| takes),
            };
            files.draw(pick, takes.then_some(take), &t, cx)
        };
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
            .gap(px(if self.zone { 8.0 } else { 6.0 }))
            .child(shown)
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

/// Takes the files dropped on an element, and rings it while some are over it.
fn drops(el: Stateful<Div>, take: Option<Add>, room: Pixels, t: &Tokens) -> Stateful<Div> {
    let Some(take) = take else { return el };
    let (over, primary) = (t.color_at("primary", 0.05), t.color("primary"));
    el.drag_over::<ExternalPaths>(move |el, _, _, _| el.bg(over))
        .can_drop(|dragged, _, _| dragged.is::<ExternalPaths>())
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            let files = paths.paths().iter().map(|path| BroughtFile::read(path)).collect();
            take(&files, window, cx);
        })
        .child(
            div()
                .absolute()
                .inset(-room)
                .rounded(t.radius("control"))
                .border_2()
                .border_dashed()
                .border_color(primary)
                .invisible()
                .drag_over::<ExternalPaths>(|el, _, _, _| el.visible()),
        )
}

/// The small form: a button and the files as chips after it.
struct Beside {
    label: SharedString,
    files: Vec<HeldFile>,
    remove: Option<Remove>,
}

impl Beside {
    fn draw(
        self,
        pick: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        take: Option<Add>,
        t: &Tokens,
        cx: &App,
    ) -> AnyElement {
        let chips = self.files.into_iter().map(|file| {
            let named = phrase(cx, "attachmentList.remove", &[("name", (&file.name).into())]);
            let mut chip = Chip::new(ElementId::Name(format!("file-{}", file.id).into()), file.name.clone())
                .tone(ChipTone::Outline)
                .title(format!("{} \u{b7} {}", file.name, file_size(file.size, cx)));
            chip = match file.image {
                Some(image) => chip.picture(image),
                None => chip.icon(icons::FILE_TEXT),
            };
            if let Some(remove) = self.remove.clone() {
                let id = file.id;
                chip = chip
                    .remove_label(named)
                    .on_remove(move |_, window, cx| remove(&id, window, cx));
            }
            div().max_w(px(240.0)).child(chip)
        });
        let line = row()
            .id("files")
            .relative()
            .min_w_0()
            .flex_wrap()
            .gap(px(6.0))
            .rounded(t.radius("control"))
            .child(
                Button::new("attach", self.label)
                    .ghost()
                    .size(ControlSize::Sm)
                    .icon(icons::PAPERCLIP)
                    .disabled(take.is_none())
                    .on_click(pick),
            )
            .children(chips);
        drops(line, take, px(4.0), t).into_any_element()
    }
}

/// The large form: a labeled zone and the files listed under it.
struct Zone {
    label: SharedString,
    description: Option<SharedString>,
    files: Vec<HeldFile>,
    error: Option<SharedString>,
    limits: String,
    many: bool,
    remove: Option<Remove>,
}

impl Zone {
    fn draw(
        self,
        pick: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        take: Option<Add>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = tokens(window, cx);
        let takes = take.is_some();
        let mut field = Field::new("zone", self.label).error(self.error);
        field.description = self.description;
        let args = [("many", self.many.to_string().into())];
        let (drop, choose) = (
            phrase(cx, "fileField.drop", &args),
            phrase(cx, "fileField.choose", &args),
        );
        let pick = Rc::new(pick);
        let pressed = pick.clone();
        let hover = t.color("hover");
        let quiet = t.color("muted-foreground");
        let words = col()
            .flex_1()
            .min_w(px(128.0))
            // nothing is dropped on a phone
            .when(!t.phone, |el| {
                el.child(div().text_role(&t, TextRole::Sm).weight(&t, Weight::Medium).child(drop))
            })
            .when(!self.limits.is_empty(), |el| {
                el.child(div().text_role(&t, TextRole::Help).text_color(quiet).child(self.limits))
            });
        let zone = row()
            .id("zone")
            .relative()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_x(px(12.0))
            .gap_y(px(8.0))
            .py(px(12.0))
            .pl(px(12.0))
            .pr(field.end_pad(px(12.0)))
            .rounded(t.radius("control"))
            .border_1()
            .border_dashed()
            .border_color(t.color("border-strong"))
            .bg(t.color("field"))
            .map(|el| match takes {
                true => el
                    .cursor_pointer()
                    .hover(|el| el.bg(hover))
                    .on_click(move |event, window, cx| pick(event, window, cx)),
                false => el.opacity(t.number("disabled-opacity")).cursor_not_allowed(),
            })
            .child(icons::CLOUD_UPLOAD.size(px(20.0)).ink(quiet))
            .child(words)
            .child(
                Button::new("choose", choose)
                    .outline()
                    .size(ControlSize::Sm)
                    .disabled(!takes)
                    .on_click(move |event, window, cx| {
                        // the zone around it opens the picker too
                        cx.stop_propagation();
                        pressed(event, window, cx);
                    }),
            );
        let zone = div().relative().w_full().child(drops(zone, take, px(1.0), &t));
        let list = (!self.files.is_empty()).then(|| {
            let files = self.files.into_iter().map(|file| {
                let listed = AttachmentFile::new(file.id, file.name).detail(file_size(file.size, cx));
                match file.image {
                    Some(image) => listed.image(image),
                    None => listed,
                }
            });
            let list = AttachmentList::new("held", files);
            match self.remove {
                Some(remove) => list.on_remove(move |id, window, cx| remove(id, window, cx)),
                None => list,
            }
        });
        col()
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .child(field.frame(zone, None, window, cx))
            .children(list)
            .into_any_element()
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

    #[gpui::test]
    fn the_limits_are_said_in_one_line(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let limits = FileLimits {
                accept: vec![".csv".into(), ".json".into()],
                max_size: Some(400_000),
                max_files: Some(10),
            };
            assert_eq!(
                limits.said(None, cx),
                "CSV, JSON \u{b7} up to 400 KB each \u{b7} at most 10 files"
            );
            let one = FileLimits {
                max_files: Some(1),
                ..FileLimits::default()
            };
            assert_eq!(
                (one.said(None, cx), FileLimits::default().said(None, cx)),
                ("One file".into(), String::new())
            );
            assert_eq!(limits.kinds(Some("CSV or JSON"), cx), "CSV or JSON");
        });
    }

    #[gpui::test]
    fn a_size_has_the_decimal_mark_of_the_app(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let messages = [("fileField.sizeLimit", "opptil {limit}")];
            crate::Catalog::new(messages).locale("nb-NO").install(cx);
            let limits = FileLimits {
                max_size: Some(3_100_000),
                ..FileLimits::default()
            };
            assert_eq!(limits.said(None, cx), "Opptil 3,1 MB");
        });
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
