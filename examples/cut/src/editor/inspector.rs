//! The inspector beside the preview: the chosen clip's name, words, in and out points, start,
//! length and volume, each change one step of undo; with none chosen, a summary of the edit.

use gpui::{Context, Entity, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ControlSize, DescriptionList, Fact, Fielded as _, IconButton, InputEvent, InputState, InspectorSection,
    NumberField, PanelSection, PropertyGroup, PropertyRow, SliderField, TextField, TextareaState, Typed as _, col,
    icons, scroll_area,
};

use crate::app::{Cut, Hand};
use crate::model::{Clip, Edit, FPS, FRAME, TrackKind, length_text, parse_time, round, timecode};

/// The two fields that hold what is typed, those of the clip chosen.
pub struct Fields {
    name: Entity<InputState>,
    text: Entity<TextareaState>,
}

impl Fields {
    pub fn new(window: &mut Window, cx: &mut Context<Cut>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let text = cx.new(|cx| TextareaState::new(window, cx));
        cx.subscribe(&name, |app, name, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let typed = name.read(cx).value();
                app.type_in("name", typed, |clip| &mut clip.name, cx);
            }
        })
        .detach();
        cx.subscribe(&text, |app, text, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let typed = text.read(cx).value();
                app.type_in("text", typed, |clip| &mut clip.text, cx);
            }
        })
        .detach();
        Self { name, text }
    }

    /// Shows what the clip says, as it is chosen or a change of it is undone.
    fn follow(&self, clip: &Clip, window: &mut Window, cx: &mut Context<Cut>) {
        let (name, text) = (
            clip.name.clone().unwrap_or_default(),
            clip.text.clone().unwrap_or_default(),
        );
        self.name.update(cx, |input, cx| {
            if input.value() != name {
                input.set_value(name, window, cx);
            }
        });
        self.text.update(cx, |input, cx| {
            if input.value() != text {
                input.set_value(text, window, cx);
            }
        });
    }
}

type Of = fn(&mut Clip) -> &mut Option<SharedString>;

impl Cut {
    fn type_in(&mut self, field: &str, typed: SharedString, of: Of, cx: &mut Context<Self>) {
        let editor = self.editor.as_ref();
        let clip = editor.and_then(|editor| chosen(editor.edit(), &editor.selected).0.cloned());
        let Some(mut clip) = clip else { return };
        // a field hears itself being filled too
        if of(&mut clip).clone().unwrap_or_default() != typed {
            self.patch(&clip.id, field, cx, |clip| *of(clip) = Some(typed));
        }
    }
}

/// The clip chosen where it is one alone, and how many are.
fn chosen<'a>(edit: &'a Edit, selected: &[SharedString]) -> (Option<&'a Clip>, usize) {
    let mut chosen = edit.clips.iter().filter(|clip| selected.contains(&clip.id));
    let first = chosen.next();
    match chosen.count() {
        0 => (first, usize::from(first.is_some())),
        more => (None, more + 1),
    }
}

/// The buttons in the pane's head while a clip is chosen.
pub fn tools(app: &Cut, hand: &Hand) -> Vec<IconButton> {
    let Some(editor) = app.editor.as_ref().filter(|editor| !editor.selected.is_empty()) else {
        return Vec::new();
    };
    vec![
        super::tool("clip-split", icons::SCISSORS, "Split")
            .disabled(!editor.cuts())
            .on_click(hand.press(|app, _, cx| app.split(cx))),
        super::tool("clip-delete", icons::TRASH_2, "Delete").on_click(hand.press(|app, _, cx| app.remove(false, cx))),
    ]
}

/// A time of the clip, in a row whose label scrubs it a frame a step: its label, its value, the
/// least and the most it may be, and what a new one does to the clip.
struct TimeField {
    label: &'static str,
    value: f64,
    min: f64,
    max: Option<f64>,
    put: fn(&mut Clip, f64),
}

impl TimeField {
    fn row(self, clip: &Clip, locked: bool, hand: &Hand) -> PropertyRow {
        let Self {
            label,
            value,
            min,
            max,
            put,
        } = self;
        let id = clip.id.clone();
        let change = hand.hear(move |app, to: &Option<f64>, _, cx| {
            let fits = |to: &f64| *to >= min - 1e-6 && max.is_none_or(|max| *to <= max + 1e-6);
            if let Some(to) = to.filter(fits) {
                app.patch(&id, label, cx, |clip| put(clip, to));
            }
        });
        let field = NumberField::new(SharedString::from(format!("{} {label}", clip.id)), label)
            .step(FRAME)
            .scrub()
            .format(timecode, parse_time)
            .bare()
            .mono()
            .size(ControlSize::Sm)
            .value(value)
            .min(min)
            .max(max)
            .disabled(locked)
            .on_change(change);
        PropertyRow::new(SharedString::from(label), label).child(field)
    }
}

fn clip_fields(app: &Cut, edit: &Edit, clip: &Clip, hand: &Hand) -> Vec<InspectorSection> {
    let Some(editor) = &app.editor else { return Vec::new() };
    let source = clip.source();
    let locked = edit.is_locked(&clip.track);
    let mut about = InspectorSection::new("Clip").child(
        TextField::new(&editor.fields.name, "Name")
            .placeholder(source.map_or("Title", |source| source.name))
            .disabled(locked),
    );
    if clip.text.is_some() {
        about = about.child(
            TextField::area(&editor.fields.text, "Text")
                .rows(2)
                .max_rows(5)
                .disabled(locked)
                .help("Written over the picture for the title's time."),
        );
    }

    let out = clip.in_point + clip.duration;
    let mut times = vec![TimeField {
        label: "Start",
        value: clip.start,
        min: 0.0,
        max: None,
        put: |clip, to| clip.start = to,
    }];
    if let Some(source) = source {
        times.extend([
            TimeField {
                label: "In point",
                value: clip.in_point,
                min: 0.0,
                max: Some(out - FRAME),
                put: |clip, to| (clip.in_point, clip.duration) = (to, clip.in_point + clip.duration - to),
            },
            TimeField {
                label: "Out point",
                value: out,
                min: clip.in_point + FRAME,
                max: Some(source.duration),
                put: |clip, to| clip.duration = to - clip.in_point,
            },
        ]);
    }
    times.push(TimeField {
        label: "Duration",
        value: clip.duration,
        min: FRAME,
        max: source.map(|source| source.duration - clip.in_point),
        put: |clip, to| clip.duration = to,
    });
    let times = times.into_iter().map(|field| field.row(clip, locked, hand));
    let timing = InspectorSection::new("Timing").child(PropertyGroup::new().children(times));

    let sound = source.filter(|source| source.kind == TrackKind::Audio).map(|_| {
        let id = clip.id.clone();
        let volume = SliderField::new("volume", "Volume")
            .value(round(clip.volume.unwrap_or(1.0) * 100.0))
            .max(100.0)
            .unit("%")
            .inline()
            .editable()
            .size(ControlSize::Sm)
            .disabled(locked)
            .on_change(hand.hear(move |app, to: &f64, _, cx| {
                app.patch(&id, "volume", cx, |clip| clip.volume = Some(to / 100.0));
            }));
        let row = PropertyRow::new("Volume", "Volume").child(volume);
        InspectorSection::new("Sound").child(PropertyGroup::new().child(row))
    });

    let track = edit.track(&clip.track).map_or(&clip.track, |track| &track.name);
    let mut facts = vec![
        Fact::new("Track", track.clone()),
        Fact::new("Ends at", timecode(clip.end())),
    ];
    if let Some(source) = source {
        facts.extend([
            Fact::new("Source", source.name),
            Fact::new("Source length", length_text(source.duration)),
            Fact::new("Recorded at", source.place),
        ]);
    }
    let facts = InspectorSection::new("About").child(DescriptionList::new(facts));
    [about, timing].into_iter().chain(sound).chain([facts]).collect()
}

pub fn draw(
    app: &mut Cut,
    edit: &Edit,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Cut>,
) -> impl IntoElement + use<> {
    let selected = app.editor.as_ref().map(|editor| editor.selected.clone());
    let selected = selected.unwrap_or_default();
    let (clip, many) = chosen(edit, &selected);
    let (title, sections): (SharedString, Vec<_>) = match clip {
        Some(clip) => {
            if let Some(editor) = &app.editor {
                editor.fields.follow(clip, window, cx);
            }
            (clip.title(), clip_fields(app, edit, clip, hand))
        }
        None => {
            let facts = [
                Fact::new("Length", timecode(edit.length())),
                Fact::new("Clips", edit.clips.len().to_string()),
                Fact::new("Frame rate", format!("{FPS} frames a second")),
            ];
            let summary = InspectorSection::new("Summary").child(DescriptionList::new(facts));
            ("Edit".into(), vec![summary])
        }
    };
    let section = if many > 1 {
        let chosen = edit.clips.iter().filter(|clip| selected.contains(&clip.id));
        let facts = chosen.map(|clip| {
            let runs = format!("{} for {}", timecode(clip.start), length_text(clip.duration));
            Fact::new(clip.title(), runs)
        });
        PanelSection::new(format!("{many} clips")).child(DescriptionList::new(facts.collect::<Vec<_>>()))
    } else {
        PanelSection::new(title).child(col().gap(px(24.0)).children(sections))
    };
    scroll_area("inspector", window, cx, |area| area.child(section.last(true))).flex_1()
}
